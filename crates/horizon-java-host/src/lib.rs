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
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
}

/// The game folder's host, if the player opted in: None when `javamods/` has no jars (then nothing else is
/// looked at), Some(Err) when it has but something else is missing.
pub fn discover(game_dir: &Path) -> Option<Result<HostConfig, String>> {
    let mods_dir = game_dir.join("javamods");
    let has_mods = std::fs::read_dir(&mods_dir).ok()?.flatten().any(|e| {
        e.path()
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("jar"))
    });
    if !has_mods {
        return None;
    }
    Some((|| {
        let host_dir = game_dir.join("javahost");
        let listed = std::fs::read_to_string(host_dir.join("classpath.txt")).map_err(|_| {
            format!(
                "{} has mods but {} is not built: run java-host/build.sh {}",
                mods_dir.display(),
                host_dir.display(),
                game_dir.display()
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
        })
    })())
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

/// The first JDK of 21 or newer: `HORIZON_JAVA_HOME`, `JAVA_HOME`, then the usual install folders.
pub fn find_jdk() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = ["HORIZON_JAVA_HOME", "JAVA_HOME"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .collect();
    candidates.push(PathBuf::from("C:/Program Files/Java/jdk-21.0.11"));
    for root in [
        "C:/Program Files/Java",
        "C:/Program Files/Eclipse Adoptium",
        "/usr/lib/jvm",
        "/Library/Java/JavaVirtualMachines",
    ] {
        if let Ok(dir) = std::fs::read_dir(root) {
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
    draw: Option<Shared>,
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
            draw: None,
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
            let draw = buffer("drawBuffer")?;
            let outbox = buffer("outboxBuffer")?;
            let mut id = |name: &str, sig: &str| env.get_static_method_id(class, name, sig);
            let hooks = Hooks {
                tick: id("tick", "()V")?,
                render_hud: id("renderHud", "(FIIDIII)V")?,
                key: id("key", "(IIII)Z")?,
                char_typed: id("charTyped", "(II)Z")?,
                mouse_button: id("mouseButton", "(III)Z")?,
                mouse_move: id("mouseMove", "(DD)V")?,
                scroll: id("scroll", "(DD)Z")?,
                open_screen: id("openScreen", "(I)V")?,
                close_screen: id("closeScreen", "()V")?,
            };
            Ok((snapshot, draw, outbox, hooks))
        });
        let r = r.map_err(|e| describe(&mut env, e));
        match r {
            Ok((s, d, o, h)) => {
                self.snapshot = Some(s);
                self.draw = Some(d);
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
    /// A screen opened: 1 = the player's inventory.
    pub fn open_screen(&self, kind: i32) -> HookResult<()> {
        self.call(
            |h| h.open_screen,
            ReturnType::Primitive(Primitive::Void),
            &[JValue::Int(kind).as_jni()],
        )
        .map(|_| ())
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
