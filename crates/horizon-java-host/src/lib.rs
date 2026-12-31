//! The Java mod host: small Fabric client mods (MiniHUD's info lines, ItemScroller...) run as their own Java
//! code, with real Fabric Loader and real Mixin, over a facade game whose classes have vanilla's names and are
//! backed by Horizon. Expensive mods get Rust ports instead; this is for the long tail of small ones.
//!
//! Opt-in and free when unused: [`discover`] looks for `<game>/javamods/*.jar` once; without them, or without
//! the generated `<game>/javahost/` (`java-host/build.sh <game>`) or a JDK 21, nothing starts. [`start`] boots
//! the JVM and Fabric on a thread of its own (about two seconds); the game thread then [`Booting::poll`]s, and
//! calls the hooks of the returned [`Host`] at the moments vanilla runs the matching code. Data crosses in three
//! shared buffers ([`wire`]), so a tick is one JNI call and a frame one more.
//!
//! The JVM: the JDK's own `jvm` library through the invocation API (`JNI_CreateJavaVM`); on iOS it would be the
//! one Amethyst ships. One JVM per process; it lives until the process ends.

pub mod wire;

use jni::objects::{GlobalRef, JByteBuffer, JClass, JObject, JStaticMethodID, JString, JValue};
use jni::signature::{Primitive, ReturnType};
use jni::sys::jvalue;
use jni::{JNIEnv, JavaVM};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

/// Where the host's files are for one game folder.
#[derive(Clone, Debug)]
pub struct HostConfig {
    pub game_dir: PathBuf,
    /// The Fabric mods (`fabric.modsFolder`).
    pub mods_dir: PathBuf,
    /// `java-host/build.sh`'s output: provider.jar, facade.jar, classpath.txt.
    pub host_dir: PathBuf,
    pub jdk: PathBuf,
    pub classpath: Vec<PathBuf>,
    /// Horizon's item registry (id, max stack) sent to the JVM before Fabric runs mod initializers, so configs
    /// loaded during startup can resolve items (Litematica's toolItem = minecraft:stick, ...).
    pub initial_items: Vec<(String, i32)>,
}

/// The game folder's host, if the player opted in: None when `javamods/` has no jars (then nothing else is
/// looked at), Some(Err) when it has but something else is missing.
///
/// If `javahost/` is missing or older than the mods (or than `java-host/build.sh`), the build script is run
/// once automatically when one can be found (beside the executable, in the game folder, or in this checkout).
/// Set `HORIZON_JAVA_HOST_NO_BUILD=1` to require a manually built `javahost/`, and `HORIZON_JAVA_HOST_BUILD`
/// to point at the script explicitly.
pub fn discover(game_dir: &Path) -> Option<Result<HostConfig, String>> {
    let mods_dir = game_dir.join("javamods");
    if !has_mods(&mods_dir) {
        return None;
    }
    Some((|| {
        let host_dir = game_dir.join("javahost");
        let script = find_build_script(game_dir);
        let stale = host_needs_build(&host_dir, &mods_dir, script.as_deref());
        if stale {
            let build_allowed = !matches!(
                std::env::var("HORIZON_JAVA_HOST_NO_BUILD").ok().as_deref(),
                Some("1" | "true" | "TRUE" | "yes" | "YES")
            );
            let build_hint = script.as_ref().map_or_else(
                || format!("java-host/build.sh {}", game_dir.display()),
                |s| format!("{} {}", s.display(), game_dir.display()),
            );
            if !build_allowed {
                return Err(format!(
                    "{} has mods but {} is not built: run {}",
                    mods_dir.display(),
                    host_dir.display(),
                    build_hint
                ));
            }
            let Some(script_path) = script.as_deref() else {
                return Err(format!(
                    "{} has mods but {} is not built and no java-host/build.sh was found: run {}",
                    mods_dir.display(),
                    host_dir.display(),
                    build_hint
                ));
            };
            eprintln!(
                "[java-host] building {} from {} (first use or mods changed)",
                host_dir.display(),
                script_path.display()
            );
            run_build(script_path, game_dir)?;
            if host_needs_build(&host_dir, &mods_dir, Some(script_path)) {
                return Err(format!(
                    "{} still looks incomplete after running {}: check its output",
                    host_dir.display(),
                    script_path.display()
                ));
            }
        }
        let listed = std::fs::read_to_string(host_dir.join("classpath.txt")).map_err(|_| {
            format!(
                "{} has mods but {} is not built: run {}",
                mods_dir.display(),
                host_dir.display(),
                build_hint_for(game_dir, script.as_deref())
            )
        })?;
        for f in ["provider.jar", "facade.jar"] {
            if !host_dir.join(f).is_file() {
                return Err(format!(
                    "{} is missing: rebuild it",
                    host_dir.join(f).display()
                ));
            }
        }
        let jdk = find_jdk().ok_or("no JDK 21 or newer found: set HORIZON_JAVA_HOME")?;
        let mut classpath = vec![host_dir.join("provider.jar")];
        classpath.extend(
            listed
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(PathBuf::from),
        );
        Ok(HostConfig {
            game_dir: game_dir.to_path_buf(),
            mods_dir,
            host_dir,
            jdk,
            classpath,
            initial_items: Vec::new(),
        })
    })())
}

fn build_hint_for(game_dir: &Path, script: Option<&Path>) -> String {
    script.map_or_else(
        || format!("java-host/build.sh {}", game_dir.display()),
        |s| format!("{} {}", s.display(), game_dir.display()),
    )
}

/// Whether `mods_dir` has any `.jar` file (ignoring directories and other files).
fn has_mods(mods_dir: &Path) -> bool {
    std::fs::read_dir(mods_dir).ok().is_some_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("jar"))
        })
    })
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// The newest `.jar` in the mods folder.
fn newest_mod_mtime(mods_dir: &Path) -> Option<SystemTime> {
    let entries = std::fs::read_dir(mods_dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("jar")))
        .filter_map(|p| modified(&p))
        .max()
}

/// True when the built host is absent or older than the mods folder or the build script.
fn host_needs_build(host_dir: &Path, mods_dir: &Path, script: Option<&Path>) -> bool {
    let Some(stamp) = modified(&host_dir.join("classpath.txt")) else {
        return true;
    };
    if !host_dir.join("provider.jar").is_file() || !host_dir.join("facade.jar").is_file() {
        return true;
    }
    if script.and_then(modified).is_some_and(|t| t > stamp) {
        return true;
    }
    newest_mod_mtime(mods_dir).is_some_and(|t| t > stamp)
}

/// Finds `java-host/build.sh`: `HORIZON_JAVA_HOST_BUILD`, the game folder, beside/above the executable
/// (release/dev layouts), the working directory, or this checkout.
fn find_build_script(game_dir: &Path) -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("HORIZON_JAVA_HOST_BUILD") {
        let p = PathBuf::from(v);
        if p.is_dir() {
            let p = p.join("build.sh");
            return p.is_file().then_some(p);
        }
        return Some(p);
    }
    let mut candidates = vec![
        game_dir.join("javahost/build.sh"),
        game_dir.join("java-host/build.sh"),
    ];
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("java-host/build.sh"));
        for up in 1..=5 {
            if let Some(a) = dir.ancestors().nth(up) {
                candidates.push(a.join("java-host/build.sh"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("java-host/build.sh"));
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../java-host/build.sh"));
    candidates.into_iter().find(|p| p.is_file())
}

/// Runs the host build synchronously (only on the first frame with `javamods/`), returning the script's output
/// tail on failure.
fn run_build(script: &Path, game_dir: &Path) -> Result<(), String> {
    if !script.is_file() {
        return Err(format!("build script not found: {}", script.display()));
    }
    let run = |via_bash: bool| {
        let mut cmd = if via_bash || cfg!(windows) {
            let mut c = Command::new("bash");
            c.arg(script);
            c
        } else {
            Command::new(script)
        };
        cmd.arg(game_dir);
        cmd.output()
    };
    let output = match run(false) {
        Ok(o) if o.status.success() => o,
        Ok(bad) => bad,
        Err(_) => run(true).map_err(|e| format!("could not run {}: {e}", script.display()))?,
    };
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        let tail: String = if text.chars().count() > 6000 {
            text.chars()
                .skip(text.chars().count() - 6000)
                .collect::<String>()
        } else {
            text
        };
        return Err(format!(
            "{} failed ({}):\n{}",
            script.display(),
            output.status,
            tail.trim_end()
        ));
    }
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if line.starts_with("[java-host]") {
            eprintln!("{line}");
        } else {
            eprintln!("[java-host] {line}");
        }
    }
    Ok(())
}

/// The JDK's major version from its `release` file (`JAVA_VERSION="21.0.11"`).
fn jdk_major(home: &Path) -> Option<u32> {
    let release = std::fs::read_to_string(home.join("release")).ok()?;
    let line = release.lines().find(|l| l.starts_with("JAVA_VERSION="))?;
    let v = line.trim_start_matches("JAVA_VERSION=").trim_matches('"');
    v.split(['.', '-', '+']).next()?.parse().ok()
}

fn jvm_library(home: &Path) -> PathBuf {
    if cfg!(windows) {
        home.join("bin/server/jvm.dll")
    } else if cfg!(target_vendor = "apple") {
        home.join("lib/server/libjvm.dylib")
    } else {
        home.join("lib/server/libjvm.so")
    }
}

/// The first JDK of 21 or newer: `HORIZON_JAVA_HOME`, `JAVA_HOME`, the `java`/`javac` on PATH, then the usual
/// install folders (Windows, Linux, macOS).
pub fn find_jdk() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = ["HORIZON_JAVA_HOME", "JAVA_HOME"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .collect();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for exe in ["java", "java.exe", "javac", "javac.exe"] {
                let bin = dir.join(exe);
                if !bin.is_file() {
                    continue;
                }
                let real = std::fs::canonicalize(&bin).unwrap_or(bin);
                if let Some(home) = real.parent().and_then(Path::parent) {
                    candidates.push(home.to_path_buf());
                }
            }
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if cfg!(windows) {
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(key) {
                let dir = PathBuf::from(dir);
                roots.extend([
                    dir.join("Java"),
                    dir.join("Eclipse Adoptium"),
                    dir.join("Microsoft"),
                ]);
            }
        }
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            roots.push(PathBuf::from(dir).join("Programs/Eclipse Adoptium"));
        }
        if let Some(home) = &home {
            roots.extend([
                PathBuf::from(home).join(".jdks"),
                PathBuf::from(home).join(".sdkman/candidates/java"),
            ]);
        }
    } else {
        roots.extend([
            PathBuf::from("/usr/lib/jvm"),
            PathBuf::from("/usr/java"),
            PathBuf::from("/opt/java"),
            PathBuf::from("/opt/jdk"),
            PathBuf::from("/Library/Java/JavaVirtualMachines"),
        ]);
        if let Some(home) = &home {
            roots.extend([
                PathBuf::from(home).join(".jdks"),
                PathBuf::from(home).join(".sdkman/candidates/java"),
            ]);
        }
    }
    for root in roots {
        if let Ok(dir) = std::fs::read_dir(&root) {
            let mut found: Vec<PathBuf> = dir.flatten().map(|e| e.path()).collect();
            found.sort();
            found.reverse();
            for p in found {
                candidates.push(p.join("Contents/Home"));
                candidates.push(p);
            }
        }
    }
    candidates
        .into_iter()
        .find(|h| jdk_major(h).is_some_and(|v| v >= 21) && jvm_library(h).is_file())
}

/// The JVM's options: the class path, the facade, Fabric's mods folder, a small heap.
fn jvm_options(cfg: &HostConfig) -> Vec<String> {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let cp: Vec<String> = cfg
        .classpath
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    let mut o = vec![
        format!("-Djava.class.path={}", cp.join(sep)),
        "-Dfabric.side=client".into(),
        format!(
            "-Dhorizon.facade={}",
            cfg.host_dir.join("facade.jar").display()
        ),
        "-Dhorizon.entrypoint=dev.horizon.host.Bridge".into(),
        format!(
            "-Dhorizon.itemsFile={}",
            cfg.host_dir.join("items.tsv").display()
        ),
        "-Dmixin.ignoreRequired=true".into(),
        format!("-Dfabric.modsFolder={}", cfg.mods_dir.display()),
        // No signal or console handlers: they are Horizon's.
        "-Xrs".into(),
        "-Xms16m".into(),
        "-Xmx256m".into(),
        "-XX:+UseSerialGC".into(),
        "-Dfile.encoding=UTF-8".into(),
    ];
    if let Ok(extra) = std::env::var("HORIZON_JAVA_HOST_OPTS") {
        o.extend(extra.split_whitespace().map(str::to_owned));
    }
    o
}

/// The JVM and Fabric starting on their own thread.
pub struct Booting {
    rx: mpsc::Receiver<Result<Booted, String>>,
    pub started: Instant,
}

struct Booted {
    vm: JavaVM,
    bridge: GlobalRef,
}

/// Starts the JVM, boots Fabric Loader (Knot) with the horizon game provider and waits for the facade game.
pub fn start(cfg: HostConfig) -> Booting {
    if let Err(e) = write_initial_items(&cfg) {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Err(format!("could not write the item list: {e}")));
        return Booting {
            rx,
            started: Instant::now(),
        };
    }
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("Java mod host".into())
        .stack_size(16 << 20)
        .spawn(move || {
            let r = boot(&cfg);
            let ok = r.is_ok();
            let _ = tx.send(r);
            // The thread that created the JVM stays attached; parking it keeps that simple.
            if ok {
                loop {
                    std::thread::park();
                }
            }
        });
    if let Err(e) = spawned {
        let (tx2, rx2) = mpsc::channel();
        let _ = tx2.send(Err(format!("could not start the boot thread: {e}")));
        return Booting {
            rx: rx2,
            started: Instant::now(),
        };
    }
    Booting {
        rx,
        started: Instant::now(),
    }
}

/// Writes `<host_dir>/items.tsv` for Bridge.main to load before mod initializers run.
fn write_initial_items(cfg: &HostConfig) -> Result<(), String> {
    let mut out = String::new();
    for (id, max_stack) in &cfg.initial_items {
        out.push_str(&format!("{max_stack}\t{id}\n"));
    }
    std::fs::write(cfg.host_dir.join("items.tsv"), out).map_err(|e| e.to_string())
}

type CreateJavaVm = unsafe extern "system" fn(
    *mut *mut jni::sys::JavaVM,
    *mut *mut std::ffi::c_void,
    *mut std::ffi::c_void,
) -> jni::sys::jint;

fn load_jvm(path: &Path) -> Result<libloading::Library, String> {
    #[cfg(windows)]
    {
        // The JDK's own folder first for jvm.dll's imports (its VC runtime).
        // SAFETY: loading the JDK's jvm library runs its initializers, which only set up the library.
        unsafe {
            libloading::os::windows::Library::load_with_flags(
                path,
                libloading::os::windows::LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        }
        .map(Into::into)
        .map_err(|e| format!("{}: {e}", path.display()))
    }
    #[cfg(not(windows))]
    {
        // SAFETY: as above.
        unsafe { libloading::Library::new(path) }.map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn boot(cfg: &HostConfig) -> Result<Booted, String> {
    let lib = load_jvm(&jvm_library(&cfg.jdk))?;
    // SAFETY: JNI_CreateJavaVM has this signature in every JDK (jni.h).
    let create: CreateJavaVm = unsafe {
        *lib.get::<CreateJavaVm>(b"JNI_CreateJavaVM\0")
            .map_err(|e| format!("JNI_CreateJavaVM: {e}"))?
    };
    // The JVM is never unloaded.
    std::mem::forget(lib);
    let strings: Vec<std::ffi::CString> = jvm_options(cfg)
        .into_iter()
        .map(|o| std::ffi::CString::new(o).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let mut options: Vec<jni::sys::JavaVMOption> = strings
        .iter()
        .map(|s| jni::sys::JavaVMOption {
            optionString: s.as_ptr() as *mut _,
            extraInfo: std::ptr::null_mut(),
        })
        .collect();
    let mut args = jni::sys::JavaVMInitArgs {
        version: jni::sys::JNI_VERSION_1_8,
        nOptions: options.len() as i32,
        options: options.as_mut_ptr(),
        ignoreUnrecognized: jni::sys::JNI_FALSE,
    };
    let mut vm_ptr: *mut jni::sys::JavaVM = std::ptr::null_mut();
    let mut env_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: the pointers are valid for the call; the option strings outlive it.
    let rc = unsafe {
        create(
            &mut vm_ptr,
            &mut env_ptr,
            (&mut args as *mut jni::sys::JavaVMInitArgs).cast(),
        )
    };
    if rc != jni::sys::JNI_OK || vm_ptr.is_null() {
        return Err(format!(
            "JNI_CreateJavaVM failed ({rc}); is another JVM already in this process?"
        ));
    }
    // SAFETY: a JavaVM the JDK just created.
    let vm = unsafe { JavaVM::from_raw(vm_ptr) }.map_err(|e| e.to_string())?;
    let mut env = vm.get_env().map_err(|e| e.to_string())?;
    let r = (|| -> jni::errors::Result<Result<GlobalRef, String>> {
        let knot = env.find_class("net/fabricmc/loader/impl/launch/knot/KnotClient")?;
        let string = env.find_class("java/lang/String")?;
        let argv = env.new_object_array(2, &string, JObject::null())?;
        let a0 = env.new_string("--gameDir")?;
        let a1 = env.new_string(cfg.game_dir.display().to_string())?;
        env.set_object_array_element(&argv, 0, &a0)?;
        env.set_object_array_element(&argv, 1, &a1)?;
        env.call_static_method(
            &knot,
            "main",
            "([Ljava/lang/String;)V",
            &[JValue::Object(&argv)],
        )?;
        let handle = env.find_class("dev/horizon/loader/HostHandle")?;
        let bridge = env
            .get_static_field(&handle, "bridge", "Ljava/lang/Class;")?
            .l()?;
        if bridge.is_null() {
            let err = env
                .get_static_field(&handle, "error", "Ljava/lang/String;")?
                .l()?;
            let msg: String = if err.is_null() {
                "no error recorded".into()
            } else {
                env.get_string(&JString::from(err))?.into()
            };
            return Ok(Err(format!("the facade game did not start: {msg}")));
        }
        Ok(Ok(env.new_global_ref(bridge)?))
    })();
    match r {
        Ok(Ok(bridge)) => Ok(Booted { vm, bridge }),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(describe(&mut env, e)),
    }
}

/// A JNI error as text; a pending Java exception is printed and cleared.
fn describe(env: &mut JNIEnv, e: jni::errors::Error) -> String {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    e.to_string()
}

impl Booting {
    /// The host once it is up (then call [`Host::attach`] on the game thread), its error, or None while it boots.
    pub fn poll(&mut self) -> Option<Result<Host, String>> {
        match self.rx.try_recv() {
            Ok(Ok(b)) => Some(Host::new(b, self.started.elapsed())),
            Ok(Err(e)) => Some(Err(e)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("the boot thread died".into())),
        }
    }
}

/// A shared direct buffer.
struct Shared {
    ptr: *mut u8,
    len: usize,
}
impl Shared {
    fn bytes(&self) -> &[u8] {
        // SAFETY: a direct ByteBuffer that a static field keeps alive for the JVM's life; only the game thread
        // touches it, and never during a call into Java.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
    fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `bytes`.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

/// Cached ids of the hot hooks.
struct Hooks {
    tick: JStaticMethodID,
    render_hud: JStaticMethodID,
    render_world: JStaticMethodID,
    key: JStaticMethodID,
    char_typed: JStaticMethodID,
    mouse_button: JStaticMethodID,
    mouse_move: JStaticMethodID,
    scroll: JStaticMethodID,
    open_screen: JStaticMethodID,
    close_screen: JStaticMethodID,
}

/// Rolling timings of the hot hooks, in nanoseconds.
#[derive(Default)]
pub struct Timings {
    pub tick: Vec<u32>,
    pub frame: Vec<u32>,
    pub world: Vec<u32>,
}
impl Timings {
    fn push(v: &mut Vec<u32>, d: Duration) {
        if v.len() >= 4096 {
            v.drain(..2048);
        }
        v.push(d.as_nanos().min(u32::MAX as u128) as u32);
    }
    /// Median and 99th percentile in microseconds.
    pub fn summary(v: &[u32]) -> (f64, f64) {
        if v.is_empty() {
            return (0.0, 0.0);
        }
        let mut s = v.to_vec();
        s.sort_unstable();
        (
            s[s.len() / 2] as f64 / 1e3,
            s[(s.len() * 99 / 100).min(s.len() - 1)] as f64 / 1e3,
        )
    }
}

/// The running host. Lives on the game thread: every hook is a call into Java on that thread.
pub struct Host {
    vm: JavaVM,
    bridge: GlobalRef,
    hooks: Option<Hooks>,
    snapshot: Option<Shared>,
    world: Option<Shared>,
    draw: Option<Shared>,
    world_draw: Option<Shared>,
    outbox: Option<Shared>,
    /// From [`start`] to the facade game being ready.
    pub boot_time: Duration,
    pub timings: Timings,
}

/// What a hook's error means for the caller: the host is broken and should be stopped.
pub type HookResult<T> = Result<T, String>;

impl Host {
    fn new(b: Booted, boot_time: Duration) -> Result<Host, String> {
        Ok(Host {
            vm: b.vm,
            bridge: b.bridge,
            hooks: None,
            snapshot: None,
            world: None,
            draw: None,
            world_draw: None,
            outbox: None,
            boot_time,
            timings: Timings::default(),
        })
    }

    fn class(&self) -> &JClass<'static> {
        <&JClass>::from(self.bridge.as_obj())
    }

    /// Makes the calling thread the game thread: attaches it to the JVM and fetches the buffers and hooks.
    pub fn attach(&mut self) -> HookResult<()> {
        let mut env = self
            .vm
            .attach_current_thread_permanently()
            .map_err(|e| e.to_string())?;
        let class = <&JClass>::from(self.bridge.as_obj());
        let r = env.with_local_frame(32, |env| -> jni::errors::Result<_> {
            env.call_static_method(class, "attach", "()V", &[])?;
            let mut buffer = |name: &str| -> jni::errors::Result<Shared> {
                let b = env
                    .call_static_method(class, name, "()Ljava/nio/ByteBuffer;", &[])?
                    .l()?;
                let b = JByteBuffer::from(b);
                Ok(Shared {
                    ptr: env.get_direct_buffer_address(&b)?,
                    len: env.get_direct_buffer_capacity(&b)?,
                })
            };
            let snapshot = buffer("snapshotBuffer")?;
            let world = buffer("worldBuffer")?;
            let draw = buffer("drawBuffer")?;
            let world_draw = buffer("worldDrawBuffer")?;
            let outbox = buffer("outboxBuffer")?;
            let mut id = |name: &str, sig: &str| env.get_static_method_id(class, name, sig);
            let hooks = Hooks {
                tick: id("tick", "()V")?,
                render_hud: id("renderHud", "(FIIDIII)V")?,
                render_world: id("renderWorld", "(FDDDFFFIIF)V")?,
                key: id("key", "(IIII)Z")?,
                char_typed: id("charTyped", "(II)Z")?,
                mouse_button: id("mouseButton", "(III)Z")?,
                mouse_move: id("mouseMove", "(DD)V")?,
                scroll: id("scroll", "(DD)Z")?,
                open_screen: id("openScreen", "(I)V")?,
                close_screen: id("closeScreen", "()V")?,
            };
            Ok((snapshot, world, draw, world_draw, outbox, hooks))
        });
        let r = r.map_err(|e| describe(&mut env, e));
        match r {
            Ok((s, w, d, wd, o, h)) => {
                self.snapshot = Some(s);
                self.world = Some(w);
                self.draw = Some(d);
                self.world_draw = Some(wd);
                self.outbox = Some(o);
                self.hooks = Some(h);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn env(&self) -> HookResult<JNIEnv<'_>> {
        self.vm.get_env().map_err(|e| e.to_string())
    }

    /// Calls a cached hook with primitive arguments.
    fn call(
        &self,
        pick: impl Fn(&Hooks) -> JStaticMethodID,
        ret: ReturnType,
        args: &[jvalue],
    ) -> HookResult<jni::objects::JValueOwned<'_>> {
        let hooks = self.hooks.as_ref().ok_or("the host is not attached")?;
        let mut env = self.env()?;
        // SAFETY: the id was looked up on this class with a signature matching `ret` and `args` (see `attach`).
        let r = unsafe { env.call_static_method_unchecked(self.class(), pick(hooks), ret, args) };
        r.map_err(|e| describe(&mut env, e))
    }

    /// Calls a hook by name, with references (strings, arrays): only for rare hooks.
    fn call_slow<T>(
        &self,
        f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<T>,
    ) -> HookResult<T> {
        let mut env = self.env()?;
        let class = self.class();
        let r = env.with_local_frame(16, |env| f(env, class));
        r.map_err(|e| describe(&mut env, e))
    }

    /// Horizon's items, in the order of its item indices, with their max stack sizes.
    pub fn set_items(&self, ids: &[&str], max_stack: &[i32]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let string = env.find_class("java/lang/String")?;
            let arr = env.new_object_array(ids.len() as i32, &string, JObject::null())?;
            for (i, id) in ids.iter().enumerate() {
                let s = env.new_string(id)?;
                env.set_object_array_element(&arr, i as i32, &s)?;
                env.delete_local_ref(s)?;
            }
            let max = env.new_int_array(max_stack.len() as i32)?;
            env.set_int_array_region(&max, 0, max_stack)?;
            env.call_static_method(
                c,
                "setItems",
                "([Ljava/lang/String;[I)V",
                &[JValue::Object(&arr), JValue::Object(&max)],
            )?;
            Ok(())
        })
    }

    /// Horizon's glyph advances (index = char), for `Font.width`.
    pub fn set_font(&self, advances: &[f32]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let arr = env.new_float_array(advances.len() as i32)?;
            env.set_float_array_region(&arr, 0, advances)?;
            env.call_static_method(c, "setFont", "([F)V", &[JValue::Object(&arr)])?;
            Ok(())
        })
    }

    /// Horizon's shared-atlas sprites: `ids[i]` has 6 floats in `rects` (u0, v0, u1, v1, pixel
    /// width, pixel height), for the facade's `TextureAtlasSprite` / block models.
    pub fn set_sprites(&self, ids: &[&str], rects: &[f32]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let string = env.find_class("java/lang/String")?;
            let arr = env.new_object_array(ids.len() as i32, &string, JObject::null())?;
            for (i, id) in ids.iter().enumerate() {
                let s = env.new_string(id)?;
                env.set_object_array_element(&arr, i as i32, &s)?;
                env.delete_local_ref(s)?;
            }
            let values = env.new_float_array(rects.len() as i32)?;
            env.set_float_array_region(&values, 0, rects)?;
            env.call_static_method(
                c,
                "setSprites",
                "([Ljava/lang/String;[F)V",
                &[JValue::Object(&arr), JValue::Object(&values)],
            )?;
            Ok(())
        })
    }

    /// Biome colours as packed `0xRRGGBB` values: `colors` holds 7 per id in `ids` (grass,
    /// foliage, dry foliage, water, sky, fog, water fog), sent to `Bridge.setBiomeColors`. A
    /// mismatched length or an empty list is ignored (returns Ok without calling Java).
    pub fn set_biome_colors(&self, ids: &[&str], colors: &[i32]) -> HookResult<()> {
        if ids.is_empty() || colors.len() != ids.len() * 7 {
            return Ok(());
        }
        self.call_slow(|env, c| {
            let string = env.find_class("java/lang/String")?;
            let arr = env.new_object_array(ids.len() as i32, &string, JObject::null())?;
            for (i, id) in ids.iter().enumerate() {
                let s = env.new_string(id)?;
                env.set_object_array_element(&arr, i as i32, &s)?;
                env.delete_local_ref(s)?;
            }
            let values = env.new_int_array(colors.len() as i32)?;
            env.set_int_array_region(&values, 0, colors)?;
            env.call_static_method(
                c,
                "setBiomeColors",
                "([Ljava/lang/String;[I)V",
                &[JValue::Object(&arr), JValue::Object(&values)],
            )?;
            Ok(())
        })
    }

    /// The vanilla biome zoom seed (already obfuscated), for `Level.getBiome` via
    /// `Bridge.setBiomeZoomSeed` (`(J)V`).
    pub fn set_biome_zoom_seed(&self, seed: i64) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "setBiomeZoomSeed", "(J)V", &[JValue::Long(seed)])?;
            Ok(())
        })
    }

    /// The biome blend radius (clamped 0..=7 by the facade; 0 disables blending), sent to
    /// `Bridge.setBiomeBlend` (`(I)V`).
    pub fn set_biome_blend(&self, radius: i32) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "setBiomeBlend", "(I)V", &[JValue::Int(radius)])?;
            Ok(())
        })
    }

    /// Biome climate facts, one per id in `ids`: `modifiers` is the `GrassModifier`
    /// ordinal (0 none, 1 dark forest, 2 swamp), `temperatures` the biome temperature and
    /// `downfalls` its downfall, sent to `Bridge.setBiomeClimate`. A mismatched length or an
    /// empty list is ignored (returns Ok without calling Java).
    pub fn set_biome_climate(
        &self,
        ids: &[&str],
        modifiers: &[u8],
        temperatures: &[f32],
        downfalls: &[f32],
    ) -> HookResult<()> {
        if ids.is_empty()
            || modifiers.len() != ids.len()
            || temperatures.len() != ids.len()
            || downfalls.len() != ids.len()
        {
            return Ok(());
        }
        self.call_slow(|env, c| {
            let string = env.find_class("java/lang/String")?;
            let arr = env.new_object_array(ids.len() as i32, &string, JObject::null())?;
            for (i, id) in ids.iter().enumerate() {
                let s = env.new_string(id)?;
                env.set_object_array_element(&arr, i as i32, &s)?;
                env.delete_local_ref(s)?;
            }
            let mods: Vec<i8> = modifiers.iter().map(|&m| m as i8).collect();
            let mods_arr = env.new_byte_array(mods.len() as i32)?;
            env.set_byte_array_region(&mods_arr, 0, &mods)?;
            let temps_arr = env.new_float_array(temperatures.len() as i32)?;
            env.set_float_array_region(&temps_arr, 0, temperatures)?;
            let downfalls_arr = env.new_float_array(downfalls.len() as i32)?;
            env.set_float_array_region(&downfalls_arr, 0, downfalls)?;
            env.call_static_method(
                c,
                "setBiomeClimate",
                "([Ljava/lang/String;[B[F[F)V",
                &[
                    JValue::Object(&arr),
                    JValue::Object(&mods_arr),
                    JValue::Object(&temps_arr),
                    JValue::Object(&downfalls_arr),
                ],
            )?;
            Ok(())
        })
    }

    /// Baked block models as encoded by [`wire::encode_block_models`] (`Bridge.setBlockModels`).
    pub fn set_block_models(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setBlockModels", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    /// Crafting recipes as encoded by [`wire::encode_recipes`] (`Bridge.setRecipes`).
    pub fn set_recipes(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setRecipes", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    /// Creative tabs as encoded by [`wire::encode_creative_tabs`] (`Bridge.setCreativeTabs`).
    pub fn set_creative_tabs(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setCreativeTabs", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    /// The player list as encoded by [`wire::encode_player_list`] (`Bridge.setPlayerList`).
    pub fn set_player_list(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setPlayerList", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    /// The recipe book's open and filtering flags as encoded by
    /// [`wire::encode_recipe_book_settings`] (`Bridge.setRecipeBookSettings`).
    pub fn set_recipe_book_settings(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(
                c,
                "setRecipeBookSettings",
                "([B)V",
                &[JValue::Object(&bytes)],
            )?;
            Ok(())
        })
    }

    /// A ghost recipe as encoded by [`wire::encode_ghost_recipe`] (`Bridge.setGhostRecipe`).
    pub fn set_ghost_recipe(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setGhostRecipe", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    /// Villager trade offers as encoded by [`wire::encode_merchant_offers`]
    /// (`Bridge.setMerchantOffers`).
    pub fn set_merchant_offers(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setMerchantOffers", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    /// Screen items (containers, slots, cursor, player inventory and data) as encoded by
    /// [`wire::encode_screen_ops`] (`Bridge.setScreenItems`).
    pub fn set_screen_items(&self, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(c, "setScreenItems", "([B)V", &[JValue::Object(&bytes)])?;
            Ok(())
        })
    }

    fn call_strings(&self, name: &str, sig: &str, strings: &[&str]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let mut objs = Vec::with_capacity(strings.len());
            for s in strings {
                objs.push(JObject::from(env.new_string(s)?));
            }
            let args: Vec<JValue> = objs.iter().map(JValue::Object).collect();
            env.call_static_method(c, name, sig, &args)?;
            Ok(())
        })
    }

    /// Joined a world (`ClientPacketListener.handleLogin`).
    pub fn join_world(&self, dimension: &str, name: &str, uuid: &str) -> HookResult<()> {
        self.call_strings(
            "joinWorld",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
            &[dimension, name, uuid],
        )
    }
    /// Moved to another dimension (`Minecraft.setLevel`).
    pub fn set_level(&self, dimension: &str) -> HookResult<()> {
        self.call_strings("setLevel", "(Ljava/lang/String;)V", &[dimension])
    }
    /// Left the world (`Minecraft.disconnect`).
    pub fn disconnect(&self) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "disconnect", "()V", &[])?;
            Ok(())
        })
    }
    /// A custom payload from the server.
    pub fn custom_payload(&self, channel: &str, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let ch = env.new_string(channel)?;
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(
                c,
                "customPayload",
                "(Ljava/lang/String;[B)V",
                &[JValue::Object(&ch), JValue::Object(&bytes)],
            )?;
            Ok(())
        })
    }
    /// The connection entered configuration (`Bridge.beginConfiguration`), where Fabric
    /// mods' configuration-phase listeners start.
    pub fn begin_configuration(&self) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "beginConfiguration", "()V", &[])?;
            Ok(())
        })
    }
    /// A configuration-phase custom payload from the server (`Bridge.configCustomPayload`).
    pub fn config_payload(&self, channel: &str, data: &[u8]) -> HookResult<()> {
        self.call_slow(|env, c| {
            let ch = env.new_string(channel)?;
            let bytes = env.byte_array_from_slice(data)?;
            env.call_static_method(
                c,
                "configCustomPayload",
                "(Ljava/lang/String;[B)V",
                &[JValue::Object(&ch), JValue::Object(&bytes)],
            )?;
            Ok(())
        })
    }
    /// Configuration finished (`Bridge.finishConfiguration`).
    pub fn finish_configuration(&self) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "finishConfiguration", "()V", &[])?;
            Ok(())
        })
    }
    /// Configuration was left before finishing (`Bridge.abortConfiguration`).
    pub fn abort_configuration(&self) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "abortConfiguration", "()V", &[])?;
            Ok(())
        })
    }
    /// The tab list header and footer as plain text (`Bridge.tabList`).
    pub fn tab_list(&self, header: &str, footer: &str) -> HookResult<()> {
        self.call_slow(|env, c| {
            let header = env.new_string(header)?;
            let footer = env.new_string(footer)?;
            env.call_static_method(
                c,
                "tabList",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&header), JValue::Object(&footer)],
            )?;
            Ok(())
        })
    }
    /// The tab list header and footer as JSON text components (`Bridge.tabListJson`).
    pub fn tab_list_json(&self, header_json: &str, footer_json: &str) -> HookResult<()> {
        self.call_slow(|env, c| {
            let header = env.new_string(header_json)?;
            let footer = env.new_string(footer_json)?;
            env.call_static_method(
                c,
                "tabListJson",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&header), JValue::Object(&footer)],
            )?;
            Ok(())
        })
    }
    /// The level's game time (`Bridge.setTime`), for HUDs that show it.
    pub fn set_time(&self, game_time: i64) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "setTime", "(J)V", &[JValue::Long(game_time)])?;
            Ok(())
        })
    }
    /// The level's default spawn position (`Bridge.setSpawn`).
    pub fn set_spawn(&self, x: i32, y: i32, z: i32) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(
                c,
                "setSpawn",
                "(III)V",
                &[JValue::Int(x), JValue::Int(y), JValue::Int(z)],
            )?;
            Ok(())
        })
    }
    /// A system chat line as plain text, and whether it is the action bar
    /// (`Bridge.systemChat`).
    pub fn system_chat(&self, text: &str, overlay: bool) -> HookResult<()> {
        self.call_slow(|env, c| {
            let text = env.new_string(text)?;
            env.call_static_method(
                c,
                "systemChat",
                "(Ljava/lang/String;Z)V",
                &[JValue::Object(&text), JValue::Bool(u8::from(overlay))],
            )?;
            Ok(())
        })
    }
    /// A system chat line as a JSON text component, and whether it is the action bar
    /// (`Bridge.systemChatJson`).
    pub fn system_chat_json(&self, json: &str, overlay: bool) -> HookResult<()> {
        self.call_slow(|env, c| {
            let json = env.new_string(json)?;
            env.call_static_method(
                c,
                "systemChatJson",
                "(Ljava/lang/String;Z)V",
                &[JValue::Object(&json), JValue::Bool(u8::from(overlay))],
            )?;
            Ok(())
        })
    }
    /// A player chat line as a JSON text component, its message signature bytes (empty for
    /// unsigned/disguised chat) and trust tag (0 normal, 1 modified, 2 not secure, 3 error)
    /// (`Bridge.playerChatJson`).
    pub fn player_chat_json(&self, json: &str, signature: &[u8], tag: i32) -> HookResult<()> {
        self.call_slow(|env, c| {
            let json = env.new_string(json)?;
            let bytes = if signature.is_empty() {
                JObject::null()
            } else {
                JObject::from(env.byte_array_from_slice(signature)?)
            };
            env.call_static_method(
                c,
                "playerChatJson",
                "(Ljava/lang/String;[BI)V",
                &[
                    JValue::Object(&json),
                    JValue::Object(&bytes),
                    JValue::Int(tag),
                ],
            )?;
            Ok(())
        })
    }
    fn string_of(&self, name: &str, sig: &str, args: &[JValue]) -> HookResult<String> {
        self.call_slow(|env, c| {
            let s = env.call_static_method(c, name, sig, args)?.l()?;
            Ok(env.get_string(&JString::from(s))?.into())
        })
    }
    /// The name of a mesh's pipeline (`malilib:pipeline/position_color/...`).
    pub fn pipeline_name(&self, id: i32) -> HookResult<String> {
        self.string_of("pipelineName", "(I)Ljava/lang/String;", &[JValue::Int(id)])
    }
    /// Facade members the mods called that are not implemented yet, with counts.
    pub fn miss_report(&self) -> HookResult<String> {
        self.string_of("missReport", "()Ljava/lang/String;", &[])
    }
    /// The JVM's heap, non-heap and class counts.
    pub fn stats(&self) -> HookResult<String> {
        self.string_of("stats", "()Ljava/lang/String;", &[])
    }

    /// The snapshot buffer to write before [`Host::tick`].
    pub fn write_snapshot(&mut self, s: &wire::Snapshot) -> bool {
        self.snapshot
            .as_mut()
            .is_some_and(|b| wire::write_snapshot(b.bytes_mut(), s))
    }
    /// The world block/fluid snapshot to write before [`Host::tick`]. `false` when it does not fit the
    /// shared buffer (nothing is changed then and the facade keeps its previous snapshot).
    pub fn write_world(&mut self, s: &wire::WorldSnapshot) -> bool {
        self.world
            .as_mut()
            .is_some_and(|b| wire::write_world(b.bytes_mut(), s))
    }
    /// Diagnostic query against the facade's world (`Bridge.probeWorld`): the block id, properties, air
    /// flag, fluid and height values `Level` answers at `(x, y, z)`.
    pub fn probe_world(&self, x: i32, y: i32, z: i32) -> HookResult<String> {
        self.string_of(
            "probeWorld",
            "(III)Ljava/lang/String;",
            &[JValue::Int(x), JValue::Int(y), JValue::Int(z)],
        )
    }
    /// Diagnostic query against the facade's `Level` entity queries (`Bridge.probeEntities`).
    pub fn probe_entities(&self) -> HookResult<String> {
        self.string_of("probeEntities", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's block entities (`Bridge.probeBlockEntities`).
    pub fn probe_block_entities(&self) -> HookResult<String> {
        self.string_of("probeBlockEntities", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's light and biome queries (`Bridge.probeLightBiomes`).
    pub fn probe_light_biomes(&self, x: i32, y: i32, z: i32) -> HookResult<String> {
        self.string_of(
            "probeLightBiomes",
            "(III)Ljava/lang/String;",
            &[JValue::Int(x), JValue::Int(y), JValue::Int(z)],
        )
    }
    /// Diagnostic query against the facade's durability bar and item cooldown state
    /// (`Bridge.probeDurabilityCooldown`).
    pub fn probe_durability_cooldown(&self) -> HookResult<String> {
        self.string_of("probeDurabilityCooldown", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's render view (`Bridge.probeRenderView`): FOV, depth far,
    /// window size and aspect.
    pub fn probe_render_view(&self) -> HookResult<String> {
        self.string_of("probeRenderView", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's item component/NBT and block entity NBT round-trips
    /// (`Bridge.probeComponentsNbt`).
    pub fn probe_components_nbt(&self) -> HookResult<String> {
        self.string_of("probeComponentsNbt", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's block model, liquid and special block rendering
    /// (`Bridge.probeBlockRender`).
    pub fn probe_block_render(&self) -> HookResult<String> {
        self.string_of("probeBlockRender", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's sprite-region and styled world text draw ops
    /// (`Bridge.probeDrawOps`).
    pub fn probe_draw_ops(&self) -> HookResult<String> {
        self.string_of("probeDrawOps", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's recipe display resolution, ingredients and
    /// crafting/merchant menus (`Bridge.probeRecipeVillager`).
    pub fn probe_recipe_villager(&self) -> HookResult<String> {
        self.string_of("probeRecipeVillager", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's structured text component parsing
    /// (`Bridge.probeStructuredText`).
    pub fn probe_structured_text(&self) -> HookResult<String> {
        self.string_of("probeStructuredText", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's per-entity snapshot details
    /// (`Bridge.probeEntityDetail`).
    pub fn probe_entity_detail(&self) -> HookResult<String> {
        self.string_of("probeEntityDetail", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's fed block models
    /// (`Bridge.probeBlockModels`).
    pub fn probe_block_models(&self) -> HookResult<String> {
        self.string_of("probeBlockModels", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's biome and block colours
    /// (`Bridge.probeBlockColors`).
    pub fn probe_block_colors(&self) -> HookResult<String> {
        self.string_of("probeBlockColors", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the joined player's fed recipe book
    /// (`Bridge.probeRecipeBook`).
    pub fn probe_recipe_book(&self) -> HookResult<String> {
        self.string_of("probeRecipeBook", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the open merchant menu's fed offers
    /// (`Bridge.probeMerchantOffers`).
    pub fn probe_merchant_offers(&self) -> HookResult<String> {
        self.string_of("probeMerchantOffers", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's forwarded screen items
    /// (`Bridge.probeScreenItems`).
    pub fn probe_screen_items(&self) -> HookResult<String> {
        self.string_of("probeScreenItems", "()Ljava/lang/String;", &[])
    }
    /// Selects a trade in the open merchant menu (`Bridge.probeSelectTrade`), emitting Outbox
    /// op 5.
    pub fn probe_select_trade(&self, index: i32) -> HookResult<String> {
        self.string_of(
            "probeSelectTrade",
            "(I)Ljava/lang/String;",
            &[JValue::Int(index)],
        )
    }
    /// Diagnostic query against the facade's block entity item/raw-NBT payloads
    /// (`Bridge.probeBlockEntityPayloads`).
    pub fn probe_block_entity_payloads(&self) -> HookResult<String> {
        self.string_of("probeBlockEntityPayloads", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the decorated pot block entity's raw NBT
    /// (`Bridge.probeDecoratedPot`).
    pub fn probe_decorated_pot(&self) -> HookResult<String> {
        self.string_of("probeDecoratedPot", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the snapshot's sparse stack raw NBT (`Bridge.probeSnapshotStackNbt`).
    pub fn probe_snapshot_stack_nbt(&self) -> HookResult<String> {
        self.string_of("probeSnapshotStackNbt", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the component stream codecs and `ItemStack.MAP_CODEC`
    /// (`Bridge.probeComponentStreams`).
    pub fn probe_component_streams(&self) -> HookResult<String> {
        self.string_of("probeComponentStreams", "()Ljava/lang/String;", &[])
    }
    /// Enables MiniHUD's structure overlay, HUD data sync and mob caps (`Bridge.enableMiniHud`).
    pub fn enable_mini_hud(&self) -> HookResult<()> {
        self.call_slow(|env, c| {
            env.call_static_method(c, "enableMiniHud", "()V", &[])?;
            Ok(())
        })
    }
    /// Diagnostic query against MiniHUD's Servux/carpet state (`Bridge.probeMiniHud`).
    pub fn probe_mini_hud(&self) -> HookResult<String> {
        self.string_of("probeMiniHud", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's advanced item components
    /// (`Bridge.probeAdvancedComponents`).
    pub fn probe_advanced_components(&self) -> HookResult<String> {
        self.string_of("probeAdvancedComponents", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's block model variants
    /// (`Bridge.probeBlockModelVariants`).
    pub fn probe_block_model_variants(&self) -> HookResult<String> {
        self.string_of("probeBlockModelVariants", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's biome modifiers
    /// (`Bridge.probeBiomeModifiers`).
    pub fn probe_biome_modifiers(&self) -> HookResult<String> {
        self.string_of("probeBiomeModifiers", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's entity class subclasses
    /// (`Bridge.probeEntitySubclasses`).
    pub fn probe_entity_subclasses(&self) -> HookResult<String> {
        self.string_of("probeEntitySubclasses", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's player list state
    /// (`Bridge.probePlayerList`).
    pub fn probe_player_list(&self) -> HookResult<String> {
        self.string_of("probePlayerList", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's recipe book flow
    /// (`Bridge.probeRecipeBookFlow`).
    pub fn probe_recipe_book_flow(&self) -> HookResult<String> {
        self.string_of("probeRecipeBookFlow", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's styled HUD text
    /// (`Bridge.probeStyledHud`).
    pub fn probe_styled_hud(&self) -> HookResult<String> {
        self.string_of("probeStyledHud", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's chat history
    /// (`Bridge.probeChatHistory`).
    pub fn probe_chat_history(&self) -> HookResult<String> {
        self.string_of("probeChatHistory", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's creative search state
    /// (`Bridge.probeCreativeSearch`).
    pub fn probe_creative_search(&self) -> HookResult<String> {
        self.string_of("probeCreativeSearch", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's Tweakeroo feature state
    /// (`Bridge.probeTweakerooFeatures`).
    pub fn probe_tweakeroo_features(&self) -> HookResult<String> {
        self.string_of("probeTweakerooFeatures", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the facade's Item Scroller feature state
    /// (`Bridge.probeItemScrollerFeatures`).
    pub fn probe_item_scroller_features(&self) -> HookResult<String> {
        self.string_of("probeItemScrollerFeatures", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the Mixin target class loader state
    /// (`Bridge.probeMixinTargets`).
    pub fn probe_mixin_targets(&self) -> HookResult<String> {
        self.string_of("probeMixinTargets", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the entity selector and NBT path parsers
    /// (`Bridge.probeSelectorsAndNbtPath`).
    pub fn probe_selectors_and_nbt_path(&self) -> HookResult<String> {
        self.string_of("probeSelectorsAndNbtPath", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the entity variant, owner and leash facade wiring
    /// (`Bridge.probeEntityVariants`).
    pub fn probe_entity_variants(&self) -> HookResult<String> {
        self.string_of("probeEntityVariants", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the variant entity class factory
    /// (`Bridge.probeVariantFactory`).
    pub fn probe_variant_factory(&self) -> HookResult<String> {
        self.string_of("probeVariantFactory", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the renderer class loading
    /// (`Bridge.probeRenderersLoad`).
    pub fn probe_renderers_load(&self) -> HookResult<String> {
        self.string_of("probeRenderersLoad", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the entity and block entity renderer dispatch
    /// (`Bridge.probeEntityRenderers`).
    pub fn probe_entity_renderers(&self) -> HookResult<String> {
        self.string_of("probeEntityRenderers", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the Litematica synthetic schematic ghost render
    /// (`Bridge.probeGhostRender`).
    pub fn probe_ghost_render(&self) -> HookResult<String> {
        self.string_of("probeGhostRender", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against Tweakeroo's behavioral feature hooks
    /// (`Bridge.probeTweakerooBehavioral`).
    pub fn probe_tweakeroo_behavioral(&self) -> HookResult<String> {
        self.string_of("probeTweakerooBehavioral", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against ItemScroller's behavioral feature hooks
    /// (`Bridge.probeItemScrollerBehavioral`).
    pub fn probe_item_scroller_behavioral(&self) -> HookResult<String> {
        self.string_of(
            "probeItemScrollerBehavioral",
            "()Ljava/lang/String;",
            &[],
        )
    }
    /// Diagnostic query against the Tweakeroo/ItemScroller class and method reachability
    /// (`Bridge.probeFeatureClasses`).
    pub fn probe_feature_classes(&self) -> HookResult<String> {
        self.string_of("probeFeatureClasses", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the fed block model light/ambient-occlusion metadata
    /// (`Bridge.probeModelLightAo`).
    pub fn probe_model_light_ao(&self) -> HookResult<String> {
        self.string_of("probeModelLightAo", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the vanilla biome zoom algorithm
    /// (`Bridge.probeBiomeZoom`).
    pub fn probe_biome_zoom(&self) -> HookResult<String> {
        self.string_of("probeBiomeZoom", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the biome blend radius colour averaging
    /// (`Bridge.probeBiomeBlend`).
    pub fn probe_biome_blend(&self) -> HookResult<String> {
        self.string_of("probeBiomeBlend", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the special block/liquid render paths
    /// (`Bridge.probeSpecialLiquid`).
    pub fn probe_special_liquid(&self) -> HookResult<String> {
        self.string_of("probeSpecialLiquid", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the recipe book fidelity helpers
    /// (`Bridge.probeRecipeBookFidelity`).
    pub fn probe_recipe_book_fidelity(&self) -> HookResult<String> {
        self.string_of("probeRecipeBookFidelity", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the recipe book seen-recipe outbox op
    /// (`Bridge.probeRecipeBookSeen`).
    pub fn probe_recipe_book_seen(&self) -> HookResult<String> {
        self.string_of("probeRecipeBookSeen", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the creative tab model
    /// (`Bridge.probeCreativeTabs`).
    pub fn probe_creative_tabs(&self) -> HookResult<String> {
        self.string_of("probeCreativeTabs", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the creative tab registry
    /// (`Bridge.probeCreativeTabRegistry`).
    pub fn probe_creative_tab_registry(&self) -> HookResult<String> {
        self.string_of("probeCreativeTabRegistry", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the creative op-tab extra items hook
    /// (`Bridge.probeCreativeExtraItems`).
    pub fn probe_creative_extra_items(&self) -> HookResult<String> {
        self.string_of("probeCreativeExtraItems", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the creative tab feed and permissions gating
    /// (`Bridge.probeCreativeFeed`).
    pub fn probe_creative_feed(&self) -> HookResult<String> {
        self.string_of("probeCreativeFeed", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the chat screen input/history hooks
    /// (`Bridge.probeChatScreen`).
    pub fn probe_chat_screen(&self) -> HookResult<String> {
        self.string_of("probeChatScreen", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the chat screen mixin-facing members
    /// (`Bridge.probeChatScreenHooks`).
    pub fn probe_chat_screen_hooks(&self) -> HookResult<String> {
        self.string_of("probeChatScreenHooks", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the helper chat history/tag/icon probe
    /// (`Bridge.probeChatHistoryHelper`).
    pub fn probe_chat_history_helper(&self) -> HookResult<String> {
        self.string_of("probeChatHistoryHelper", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the Bridge player-chat feed (`Bridge.probePlayerChatFeed`).
    pub fn probe_player_chat_feed(&self) -> HookResult<String> {
        self.string_of("probePlayerChatFeed", "()Ljava/lang/String;", &[])
    }
    /// Diagnostic query against the version 8 snapshot entity variant/leash fields
    /// (`Bridge.probeSnapshotVariants`).
    pub fn probe_snapshot_variants(&self) -> HookResult<String> {
        self.string_of("probeSnapshotVariants", "()Ljava/lang/String;", &[])
    }
    /// `Minecraft.tick`, after the snapshot is applied to the facade.
    pub fn tick(&mut self) -> HookResult<()> {
        let t = Instant::now();
        self.call(|h| h.tick, ReturnType::Primitive(Primitive::Void), &[])?;
        Timings::push(&mut self.timings.tick, t.elapsed());
        Ok(())
    }
    /// One frame: the mods' HUD (or the open screen's overlays). Returns the draw list buffer to decode
    /// with [`wire::draw_ops`].
    #[allow(clippy::too_many_arguments)]
    pub fn render_hud(
        &mut self,
        partial_tick: f32,
        gui_size: [i32; 2],
        gui_scale: f64,
        window: [i32; 2],
        fps: i32,
    ) -> HookResult<&[u8]> {
        let t = Instant::now();
        self.call(
            |h| h.render_hud,
            ReturnType::Primitive(Primitive::Void),
            &[
                JValue::Float(partial_tick).as_jni(),
                JValue::Int(gui_size[0]).as_jni(),
                JValue::Int(gui_size[1]).as_jni(),
                JValue::Double(gui_scale).as_jni(),
                JValue::Int(window[0]).as_jni(),
                JValue::Int(window[1]).as_jni(),
                JValue::Int(fps).as_jni(),
            ],
        )?;
        Timings::push(&mut self.timings.frame, t.elapsed());
        let d = self.draw.as_ref().ok_or("the host is not attached")?;
        let used = wire::used(d.bytes());
        Ok(&d.bytes()[..used])
    }

    /// One world frame: the mods' world-space renderers (`Bridge.renderWorld`, MaLiLib/Litematica).
    /// Returns the world draw list buffer to decode with [`wire::world_draw_ops`]. `cam_x/y/z` is
    /// the camera eye in world coordinates, `yaw` and `pitch` degrees, `fov` vertical degrees,
    /// `window` the framebuffer's pixel size and `depth_far` the far clipping depth.
    #[allow(clippy::too_many_arguments)]
    pub fn render_world(
        &mut self,
        partial_tick: f32,
        cam_x: f64,
        cam_y: f64,
        cam_z: f64,
        yaw: f32,
        pitch: f32,
        fov: f32,
        window: [i32; 2],
        depth_far: f32,
    ) -> HookResult<&[u8]> {
        let t = Instant::now();
        self.call(
            |h| h.render_world,
            ReturnType::Primitive(Primitive::Void),
            &[
                JValue::Float(partial_tick).as_jni(),
                JValue::Double(cam_x).as_jni(),
                JValue::Double(cam_y).as_jni(),
                JValue::Double(cam_z).as_jni(),
                JValue::Float(yaw).as_jni(),
                JValue::Float(pitch).as_jni(),
                JValue::Float(fov).as_jni(),
                JValue::Int(window[0]).as_jni(),
                JValue::Int(window[1]).as_jni(),
                JValue::Float(depth_far).as_jni(),
            ],
        )?;
        Timings::push(&mut self.timings.world, t.elapsed());
        let d = self.world_draw.as_ref().ok_or("the host is not attached")?;
        let used = wire::used(d.bytes());
        Ok(&d.bytes()[..used])
    }

    fn bool_hook(
        &self,
        pick: impl Fn(&Hooks) -> JStaticMethodID,
        args: &[jvalue],
    ) -> HookResult<bool> {
        self.call(pick, ReturnType::Primitive(Primitive::Boolean), args)?
            .z()
            .map_err(|e| e.to_string())
    }
    /// `KeyboardHandler.keyPress` with GLFW codes (action 0 release, 1 press, 2 repeat). True: a mod
    /// consumed the key.
    pub fn key(&self, key: i32, scancode: i32, action: i32, mods: i32) -> HookResult<bool> {
        self.bool_hook(
            |h| h.key,
            &[key, scancode, action, mods].map(|v| JValue::Int(v).as_jni()),
        )
    }
    /// `KeyboardHandler.charTyped`.
    pub fn char_typed(&self, codepoint: i32, mods: i32) -> HookResult<bool> {
        self.bool_hook(
            |h| h.char_typed,
            &[codepoint, mods].map(|v| JValue::Int(v).as_jni()),
        )
    }
    /// `MouseHandler.onPress`. True: a mod consumed the click.
    pub fn mouse_button(&self, button: i32, action: i32, mods: i32) -> HookResult<bool> {
        self.bool_hook(
            |h| h.mouse_button,
            &[button, action, mods].map(|v| JValue::Int(v).as_jni()),
        )
    }
    /// `MouseHandler.onMove`, in window pixels.
    pub fn mouse_move(&self, x: f64, y: f64) -> HookResult<()> {
        self.call(
            |h| h.mouse_move,
            ReturnType::Primitive(Primitive::Void),
            &[JValue::Double(x).as_jni(), JValue::Double(y).as_jni()],
        )
        .map(|_| ())
    }
    /// `MouseHandler.onScroll`, raw wheel steps. True: a mod consumed it.
    pub fn scroll(&self, dx: f64, dy: f64) -> HookResult<bool> {
        self.bool_hook(
            |h| h.scroll,
            &[JValue::Double(dx).as_jni(), JValue::Double(dy).as_jni()],
        )
    }
    /// `Bridge.openScreen(int)`: 1 = inventory, 2 = merchant, 3 = crafting table, 4 = creative
    /// inventory; any other value closes the facade screen (container id 0, empty title).
    pub fn open_screen(&self, kind: i32) -> HookResult<()> {
        self.call(
            |h| h.open_screen,
            ReturnType::Primitive(Primitive::Void),
            &[JValue::Int(kind).as_jni()],
        )
        .map(|_| ())
    }
    /// A screen opened with the server menu's container id and title component JSON
    /// (`Bridge.openScreen(int, int, String)`): 1 = inventory, 2 = merchant, 3 = crafting table,
    /// 4 = creative inventory. `container_id` and `title_json` are used for merchant and crafting;
    /// the title JSON is parsed via `HorizonComponents.parseJson`, and an empty string keeps the
    /// screen's default title. Kind 4 ignores both (the container menu is reset to `inventoryMenu`),
    /// and any other value closes the facade screen.
    pub fn open_screen_with(
        &self,
        kind: i32,
        container_id: i32,
        title_json: &str,
    ) -> HookResult<()> {
        self.call_slow(|env, c| {
            let title = env.new_string(title_json)?;
            env.call_static_method(
                c,
                "openScreen",
                "(IILjava/lang/String;)V",
                &[
                    JValue::Int(kind),
                    JValue::Int(container_id),
                    JValue::Object(&title),
                ],
            )?;
            Ok(())
        })
    }
    pub fn close_screen(&self) -> HookResult<()> {
        self.call(
            |h| h.close_screen,
            ReturnType::Primitive(Primitive::Void),
            &[],
        )
        .map(|_| ())
    }
    /// What the mods asked for since the last call (clicks, messages), emptying the outbox.
    pub fn take_outbox(&mut self) -> HookResult<Vec<wire::OutboxOp>> {
        let Some(o) = self.outbox.as_mut() else {
            return Ok(Vec::new());
        };
        if wire::used(o.bytes()) <= 4 {
            return Ok(Vec::new());
        }
        let ops = wire::outbox_ops(o.bytes());
        o.bytes_mut()[..4].copy_from_slice(&4i32.to_le_bytes());
        ops
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct TempDir {
        path: PathBuf,
    }
    impl TempDir {
        fn new(tag: &str) -> Self {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "horizon-java-host-test-{tag}-{}-{n}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn set_mtime(path: &Path, t: SystemTime) {
        let f = File::options().write(true).open(path).unwrap();
        f.set_modified(t).unwrap();
    }

    #[test]
    fn opt_in_needs_a_jar_in_javamods() {
        let dir = TempDir::new("optin");
        assert!(discover(&dir.path).is_none());
        let mods = dir.path.join("javamods");
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("notes.txt"), b"x").unwrap();
        assert!(!has_mods(&mods));
        assert!(discover(&dir.path).is_none());
        fs::write(mods.join("SomeMod.jar"), b"jar").unwrap();
        assert!(has_mods(&mods));
    }

    #[test]
    fn host_needs_build_when_missing_or_older_than_mods_or_script() {
        let dir = TempDir::new("stale");
        let host = dir.path.join("javahost");
        let mods = dir.path.join("javamods");
        fs::create_dir_all(&host).unwrap();
        fs::create_dir_all(&mods).unwrap();
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for f in ["classpath.txt", "provider.jar", "facade.jar"] {
            fs::write(host.join(f), b"x").unwrap();
            set_mtime(&host.join(f), base);
        }
        let jar = mods.join("a.jar");
        fs::write(&jar, b"jar").unwrap();
        set_mtime(&jar, base - Duration::from_secs(10));
        let script = dir.path.join("build.sh");
        fs::write(&script, b"#!/bin/sh\n").unwrap();
        set_mtime(&script, base - Duration::from_secs(10));

        assert!(!host_needs_build(&host, &mods, Some(&script)));
        // a non-jar file in javamods does not trigger a rebuild
        let txt = mods.join("readme.txt");
        fs::write(&txt, b"x").unwrap();
        set_mtime(&txt, base + Duration::from_secs(100));
        assert!(!host_needs_build(&host, &mods, Some(&script)));
        // a newer jar does
        set_mtime(&jar, base + Duration::from_secs(10));
        assert!(host_needs_build(&host, &mods, Some(&script)));
        set_mtime(&jar, base - Duration::from_secs(10));
        // a newer build script does
        set_mtime(&script, base + Duration::from_secs(10));
        assert!(host_needs_build(&host, &mods, Some(&script)));
        set_mtime(&script, base - Duration::from_secs(10));
        // missing outputs always rebuild
        fs::remove_file(host.join("facade.jar")).unwrap();
        assert!(host_needs_build(&host, &mods, Some(&script)));
        fs::write(host.join("facade.jar"), b"x").unwrap();
        set_mtime(&host.join("facade.jar"), base);
        fs::remove_file(host.join("classpath.txt")).unwrap();
        assert!(host_needs_build(&host, &mods, Some(&script)));
    }

    #[test]
    fn jvm_options_use_the_platform_classpath_separator() {
        let cfg = HostConfig {
            game_dir: PathBuf::from("game"),
            mods_dir: PathBuf::from("game/javamods"),
            host_dir: PathBuf::from("game/javahost"),
            jdk: PathBuf::from("jdk"),
            classpath: vec![PathBuf::from("a.jar"), PathBuf::from("b.jar")],
            initial_items: Vec::new(),
        };
        let opts = jvm_options(&cfg);
        let sep = if cfg!(windows) { ";" } else { ":" };
        assert!(
            opts.iter()
                .any(|o| *o == format!("-Djava.class.path=a.jar{sep}b.jar")),
            "{opts:?}"
        );
        assert!(opts.iter().any(|o| o == "-Dfabric.side=client"));
        assert!(
            opts.iter()
                .any(|o| o == "-Dfabric.modsFolder=game/javamods")
        );
        assert!(
            opts.iter()
                .any(|o| o == "-Dhorizon.facade=game/javahost/facade.jar")
        );
    }

    #[test]
    fn initial_items_file_is_max_stack_then_id_per_line() {
        let dir = TempDir::new("items");
        let cfg = HostConfig {
            game_dir: dir.path.clone(),
            mods_dir: dir.path.join("javamods"),
            host_dir: dir.path.clone(),
            jdk: PathBuf::from("jdk"),
            classpath: Vec::new(),
            initial_items: vec![
                ("minecraft:cobblestone".into(), 64),
                ("minecraft:stick".into(), 16),
            ],
        };
        write_initial_items(&cfg).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path.join("items.tsv")).unwrap(),
            "64\tminecraft:cobblestone\n16\tminecraft:stick\n"
        );
    }

    #[test]
    fn jdk_major_reads_the_release_file() {
        let dir = TempDir::new("release");
        let release = dir.path.join("release");
        fs::write(&release, "JAVA_VERSION=\"21.0.11\"\n").unwrap();
        assert_eq!(jdk_major(&dir.path), Some(21));
        fs::write(&release, "JAVA_VERSION=\"17.0.9\"\n").unwrap();
        assert_eq!(jdk_major(&dir.path), Some(17));
        fs::write(&release, "JAVA_VERSION=\"24\"\n").unwrap();
        assert_eq!(jdk_major(&dir.path), Some(24));
        assert_eq!(jdk_major(&dir.path.join("nope")), None);
    }
}
