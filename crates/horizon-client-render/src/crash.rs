//! Crash reports, laid out like vanilla's CrashReport.getFriendlyReport: a comment, the time,
//! a description, the error with its stack, then the details of the game and the machine.
//! Written to `crash-reports/crash-<yyyy-MM-dd_HH.mm.ss>-client.txt` in the game folder when
//! the main thread panics or `main` gets an error back. It leaves the machine only scrubbed, and
//! only if the player allows crash reports (`telemetry`).
use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Local};

/// What the game is doing, set as it goes: graphics adapter, settings, packs, world.
static DETAILS: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());
static REPORTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// How many `contain` calls this thread is inside.
    static CONTAINED: Cell<u32> = const { Cell::new(0) };
    /// The message of the last panic `contain` caught on this thread, from the hook.
    static CAUGHT: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The native mod hook this thread is inside, for the panic hook to name.
    static IN_NATIVE_MOD: Cell<Option<NativeModCall>> = const { Cell::new(None) };
}

/// A call into one hook of a native mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeModCall {
    /// The mod's `[mod] id`, None in a build that didn't name its mods.
    pub id: Option<&'static str>,
    /// Its place in dispatch order, which names it then.
    pub index: usize,
    pub hook: &'static str,
}

/// Marks this thread as inside `call` until the guard drops, which also happens while a panic
/// unwinds. A hook called from a hook is named by the inner call.
pub fn enter_native_mod(call: NativeModCall) -> NativeModGuard {
    NativeModGuard {
        outer: IN_NATIVE_MOD.with(|c| c.replace(Some(call))),
    }
}

/// Puts back the call that `enter_native_mod` found.
#[must_use]
pub struct NativeModGuard {
    outer: Option<NativeModCall>,
}

impl Drop for NativeModGuard {
    fn drop(&mut self) {
        IN_NATIVE_MOD.with(|c| c.set(self.outer));
    }
}

/// `message`, with the native mod hook this thread is inside, if any.
fn attributed(message: String) -> String {
    match IN_NATIVE_MOD.with(Cell::get) {
        Some(NativeModCall {
            id: Some(id), hook, ..
        }) => format!("{message}\nin native mod {id}, hook {hook}"),
        Some(NativeModCall {
            id: None,
            index,
            hook,
        }) => format!("{message}\nin native mod #{index}, hook {hook}"),
        None => message,
    }
}

/// Runs `f`, and returns a panic in it as an error with the panic's message instead of letting
/// it end the game. For work that is not the game's own and whose failure the caller recovers
/// from, such as handing a shader pack's programs to the GPU driver's compiler: the panic goes
/// to the log with its stack, and no crash report is made for it.
pub fn contain<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    CONTAINED.with(|c| c.set(c.get() + 1));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    CONTAINED.with(|c| c.set(c.get() - 1));
    result.map_err(|payload| {
        CAUGHT
            .with(|c| c.borrow_mut().take())
            .unwrap_or_else(|| payload_text(&*payload))
    })
}

/// For the hook: a panic inside `contain` is logged with its stack and kept for `contain` to
/// return. False for any other panic.
fn contained_panic(info: &std::panic::PanicHookInfo) -> bool {
    if CONTAINED.with(Cell::get) == 0 {
        return false;
    }
    let message = panic_message(info);
    let stack = stack_lines(
        &std::backtrace::Backtrace::force_capture().to_string(),
        true,
    );
    log::error!(
        "Recovered from an error: {message}\n{}",
        stack
            .lines()
            .map(|l| format!("\tat {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    CAUGHT.with(|c| *c.borrow_mut() = Some(message));
    true
}

/// Sets one line of the report's details (replacing the last value under `key`).
pub fn set_detail(key: &'static str, value: impl Into<String>) {
    let mut details = DETAILS.lock().unwrap_or_else(|e| e.into_inner());
    let value = value.into();
    match details.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => details.push((key, value)),
    }
}

pub fn clear_detail(key: &'static str) {
    DETAILS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(k, _)| *k != key);
}

fn details() -> Vec<(&'static str, String)> {
    DETAILS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `CrashReportCategory.formatLocation`: the world, section and region around
/// a block position, with the level's minimum and maximum build height.
pub fn format_location(min_y: i32, max_y: i32, [x, y, z]: [i32; 3]) -> String {
    let (sx, sy, sz) = (x >> 4, y >> 4, z >> 4);
    let (lx, ly, lz) = (x & 15, y & 15, z & 15);
    let (chunk_x0, chunk_x1) = (sx << 4, ((sx + 1) << 4) - 1);
    let (chunk_z0, chunk_z1) = (sz << 4, ((sz + 1) << 4) - 1);
    let (rx, rz) = (x >> 9, z >> 9);
    let (chunks_x0, chunks_x1) = (rx << 5, ((rx + 1) << 5) - 1);
    let (chunks_z0, chunks_z1) = (rz << 5, ((rz + 1) << 5) - 1);
    let (blocks_x0, blocks_x1) = (rx << 9, ((rx + 1) << 9) - 1);
    let (blocks_z0, blocks_z1) = (rz << 9, ((rz + 1) << 9) - 1);
    format!(
        "World: ({x},{y},{z}), Section: (at {lx},{ly},{lz} in {sx},{sy},{sz}; \
         chunk contains blocks {chunk_x0},{min_y},{chunk_z0} to {chunk_x1},{max_y},{chunk_z1}), \
         Region: ({rx},{rz}; contains chunks {chunks_x0},{chunks_z0} to {chunks_x1},{chunks_z1}, \
         blocks {blocks_x0},{min_y},{blocks_z0} to {blocks_x1},{max_y},{blocks_z1})"
    )
}

/// `CrashReportCategory.formatLocation`: the double-coordinate overload, the
/// block position floored and the decimals printed before the location.
pub fn format_location_at(min_y: i32, max_y: i32, [x, y, z]: [f64; 3]) -> String {
    let block = [x.floor() as i32, y.floor() as i32, z.floor() as i32];
    format!(
        "{x:.2},{y:.2},{z:.2} - {}",
        format_location(min_y, max_y, block)
    )
}

/// `CrashReportCategory.populateBlockDetails`: the block state text and its
/// location in the report's flat detail list.
pub fn populate_block_details(block: impl Into<String>, min_y: i32, max_y: i32, pos: [i32; 3]) {
    set_detail("Block", block);
    set_detail("Block location", format_location(min_y, max_y, pos));
}

/// Vanilla picks a line from a list of jokes; these only say what happened.
const COMMENTS: &[&str] = &[
    "Something went wrong.",
    "The game stopped here.",
    "This should not have happened.",
    "Details below.",
];

/// One crash, ready to be written.
pub struct Report {
    pub time: DateTime<Local>,
    pub description: String,
    /// The error's message, first line of the stack section.
    pub error: String,
    /// Where it happened and how it got there: one frame a line (`function (file:line:col)`).
    pub stack: String,
    pub thread: String,
    /// `client` or `server`, the end of the file name.
    pub side: &'static str,
    pub details: Vec<(String, String)>,
    pub log: Vec<String>,
}

/// `crash-2026-10-14_09.05.07-client.txt`
pub fn file_name(time: &DateTime<Local>, side: &str) -> String {
    format!("crash-{}-{side}.txt", time.format("%Y-%m-%d_%H.%M.%S"))
}

impl Report {
    /// The report's text.
    pub fn text(&self) -> String {
        let comment = COMMENTS[self.time.timestamp().rem_euclid(COMMENTS.len() as i64) as usize];
        let mut out = String::new();
        let _ = writeln!(out, "---- Horizon Crash Report ----");
        let _ = writeln!(out, "// {comment}\n");
        let _ = writeln!(out, "Time: {}", self.time.format("%Y-%m-%d %H:%M:%S"));
        let _ = writeln!(out, "Description: {}\n", self.description);
        let _ = writeln!(out, "{}", self.error);
        for line in self.stack.lines() {
            let _ = writeln!(out, "\tat {line}");
        }
        let _ = writeln!(
            out,
            "\n\nA detailed walkthrough of the error, its code path and all known details is as follows:"
        );
        let _ = writeln!(out, "{}\n", "-".repeat(87));
        let _ = writeln!(out, "-- Head --");
        let _ = writeln!(out, "Thread: {}\n", self.thread);
        let _ = writeln!(out, "-- System Details --");
        let _ = writeln!(out, "Details:");
        for (key, value) in &self.details {
            let _ = writeln!(out, "\t{key}: {value}");
        }
        let _ = writeln!(out, "\n-- Last {} log lines --", self.log.len());
        for line in &self.log {
            let _ = writeln!(out, "{line}");
        }
        out
    }

    /// Writes the report in `home/crash-reports` and returns its path.
    pub fn save(&self, home: &Path) -> std::io::Result<PathBuf> {
        let dir = crate::logging::crash_reports_dir(home);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(file_name(&self.time, self.side));
        std::fs::write(&path, self.text())?;
        Ok(path)
    }
}

/// The release this binary is (`v0.2.3`); a nightly's label (`Nightly 2026-10-28 · 0c02067`); for a
/// release from before 0.2, its tag and the client's crate version; for a build from source, that
/// version alone.
pub fn version() -> String {
    if let Some(label) = horizon_core::release::nightly_label() {
        return label;
    }
    let version = env!("CARGO_PKG_VERSION");
    match (horizon_core::release::RELEASE, release_tag()) {
        (Some(_), Some(tag)) => tag,
        (None, Some(tag)) => format!("{tag} (client {version})"),
        (_, None) => version.to_owned(),
    }
}

/// The release this binary came with: the version release.yml built in (docs/versioning.md), else
/// the folder the launcher installed it in, named after the tag (releases from before 0.2). A
/// nightly is its version as the launcher installs it (`nightly-2026-10-28-0c02067`).
pub fn release_tag() -> Option<String> {
    if let Some(nightly) = horizon_core::release::nightly_version() {
        return Some(nightly);
    }
    if let Some(version) = horizon_core::release::RELEASE {
        return Some(format!("v{version}"));
    }
    let exe = std::env::current_exe().ok()?;
    let folder = exe.parent()?.file_name()?.to_str()?;
    (folder.starts_with('v') && folder[1..].starts_with(|c: char| c.is_ascii_digit()))
        .then(|| folder.to_owned())
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// `PRETTY_NAME` of /etc/os-release and the kernel, or the system's own version string.
fn operating_system() -> String {
    let arch = std::env::consts::ARCH;
    let version = if cfg!(target_os = "linux") {
        let name = read("/etc/os-release").and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_owned())
        });
        let kernel = read("/proc/sys/kernel/osrelease").map(|k| k.trim().to_owned());
        match (name, kernel) {
            (Some(n), Some(k)) => Some(format!("{n}, kernel {k}")),
            (n, k) => n.or(k),
        }
    } else if cfg!(target_os = "macos") {
        command_output("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}"))
    } else if cfg!(windows) {
        horizon_telemetry::system::windows_version()
    } else {
        None
    };
    format!(
        "{} ({arch}) version {}",
        std::env::consts::OS,
        version.unwrap_or_else(|| "unknown".into())
    )
}

/// Logical processors and the CPU's name (`12x AMD Ryzen 5 5600X ...`).
pub fn cpu() -> String {
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let name = if cfg!(target_os = "linux") {
        read("/proc/cpuinfo").and_then(|t| horizon_telemetry::system::linux_cpu_name(&t))
    } else if cfg!(target_os = "macos") {
        command_output("sysctl", &["-n", "machdep.cpu.brand_string"])
    } else if cfg!(windows) {
        horizon_telemetry::system::windows_cpu()
    } else {
        std::env::var("PROCESSOR_IDENTIFIER").ok()
    };
    format!(
        "{threads}x {}",
        name.unwrap_or_else(|| std::env::consts::ARCH.into())
    )
}

/// Total memory and what this process uses, in MiB where the system says.
fn memory() -> String {
    const MIB: u64 = 1024 * 1024;
    let kib = |text: &str, key: &str| -> Option<u64> {
        text.lines()
            .find(|l| l.starts_with(key))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let (total, used) = if cfg!(target_os = "linux") {
        (
            read("/proc/meminfo")
                .and_then(|t| kib(&t, "MemTotal:"))
                .map(|k| k * 1024),
            read("/proc/self/status")
                .and_then(|t| kib(&t, "VmRSS:"))
                .map(|k| k * 1024),
        )
    } else if cfg!(target_os = "macos") {
        (
            command_output("sysctl", &["-n", "hw.memsize"]).and_then(|v| v.parse().ok()),
            None,
        )
    } else if cfg!(windows) {
        (
            command_output(
                "powershell",
                &[
                    "-NoProfile",
                    "-Command",
                    "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
                ],
            )
            .and_then(|v| v.parse().ok()),
            None,
        )
    } else {
        (None, None)
    };
    match (total, used) {
        (Some(t), Some(u)) => format!(
            "{} MiB used by the game, {} MiB installed",
            u / MIB,
            t / MIB
        ),
        (Some(t), None) => format!("{} MiB installed", t / MIB),
        _ => "unknown".into(),
    }
}

/// `SystemReport.sizeInMiB`: bytes as MiB, with Java's float arithmetic.
fn size_in_mib(bytes: u64) -> f32 {
    bytes as f32 / 1_048_576.0
}

/// What `/proc/meminfo` gives for the virtual and swap memory details
/// (`LinuxGlobalMemory` and `LinuxVirtualMemory`).
#[derive(Debug, PartialEq, Eq)]
struct MemInfo {
    mem_total: u64,
    mem_available: u64,
    swap_total: u64,
    swap_free: u64,
    commit_limit: u64,
}

/// Reads `/proc/meminfo` the way OSHI's Linux memory classes do: values in
/// kB are bytes, and without `MemAvailable` the available memory is
/// `MemFree + Active(file) + Inactive(file) + SReclaimable`.
fn parse_meminfo(text: &str) -> MemInfo {
    let mut mem_total = 0;
    let mut mem_available = None;
    let mut mem_free = 0;
    let mut active_file = 0;
    let mut inactive_file = 0;
    let mut sreclaimable = 0;
    let mut swap_total = 0;
    let mut swap_free = 0;
    let mut commit_limit = 0;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(value) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        let value = if parts.next() == Some("kB") {
            value.saturating_mul(1024)
        } else {
            value
        };
        match key {
            "MemTotal:" => mem_total = value,
            "MemAvailable:" => mem_available = Some(value),
            "MemFree:" => mem_free = value,
            "Active(file):" => active_file = value,
            "Inactive(file):" => inactive_file = value,
            "SReclaimable:" => sreclaimable = value,
            "SwapTotal:" => swap_total = value,
            "SwapFree:" => swap_free = value,
            "CommitLimit:" => commit_limit = value,
            _ => {}
        }
    }
    let mem_available =
        mem_available.unwrap_or_else(|| mem_free + active_file + inactive_file + sreclaimable);
    MemInfo {
        mem_total,
        mem_available,
        swap_total,
        swap_free,
        commit_limit,
    }
}

fn virtual_memory_rows(info: &MemInfo) -> Vec<(&'static str, String)> {
    let swap_used = info.swap_total.saturating_sub(info.swap_free);
    let virtual_used = info
        .mem_total
        .saturating_sub(info.mem_available)
        .saturating_add(swap_used);
    let mib = |bytes: u64| format!("{:.2}", size_in_mib(bytes));
    vec![
        ("Virtual memory max (MiB)", mib(info.commit_limit)),
        ("Virtual memory used (MiB)", mib(virtual_used)),
        ("Swap memory total (MiB)", mib(info.swap_total)),
        ("Swap memory used (MiB)", mib(swap_used)),
    ]
}

/// `SystemReport.putVirtualMemory`: virtual memory max and used, swap total
/// and used, in MiB. This follows OSHI's Linux formulas (CommitLimit,
/// SwapTotal/SwapFree and total - available + swap used); other systems report
/// no lines.
pub fn virtual_memory_details() -> Vec<(&'static str, String)> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let Some(text) = read("/proc/meminfo") else {
        return Vec::new();
    };
    virtual_memory_rows(&parse_meminfo(&text))
}

/// `SystemReport.putSpaceForPath`: one `Space in storage for <name> (MiB)`
/// detail: available and total MiB, `<path not set>` when there is no path,
/// `<invalid path>` for a NUL path and `ERR` when the filesystem cannot be
/// asked.
pub fn space_for_path(name: &str, path: Option<&Path>) -> (String, String) {
    let key = format!("Space in storage for {name} (MiB)");
    let value = match path {
        None => "<path not set>".to_owned(),
        Some(path) if path.as_os_str().as_encoded_bytes().contains(&0) => {
            "<invalid path>".to_owned()
        }
        Some(path) => {
            // Java's `Path.of("")` is the current directory, which
            // `putStorage`'s `workdir` supplier passes.
            let path = if path.as_os_str().is_empty() {
                Path::new(".")
            } else {
                path
            };
            match (fs4::available_space(path), fs4::total_space(path)) {
                (Ok(available), Ok(total)) => space_text(available, total),
                _ => "ERR".to_owned(),
            }
        }
    };
    (key, value)
}

/// `available: %.2f, total: %.2f` in MiB, as `putSpaceForPath` writes it.
fn space_text(available: u64, total: u64) -> String {
    format!(
        "available: {:.2}, total: {:.2}",
        size_in_mib(available),
        size_in_mib(total)
    )
}

/// `SystemReport.putStorage`: the storage space for the temporary and working
/// directories. Rust has no JNA, LWJGL or Netty temp-directory properties, so
/// those Java-property lines have no counterpart.
pub fn storage_details() -> Vec<(String, String)> {
    let temp = std::env::temp_dir();
    vec![
        space_for_path("tmpdir", Some(temp.as_path())),
        space_for_path("workdir", Some(Path::new(""))),
    ]
}

/// The report's details: Horizon's and the machine's, then what the game set as it ran. A dedicated
/// server renders nothing: it leaves out the render settings it read from options.txt.
pub fn system_details(side: &str) -> Vec<(String, String)> {
    let mut out = vec![
        ("Horizon Version".to_owned(), version()),
        (
            "Minecraft Version".to_owned(),
            horizon_core::VANILLA_VERSION.to_owned(),
        ),
        ("Operating System".to_owned(), operating_system()),
        ("CPU".to_owned(), cpu()),
        ("Memory".to_owned(), memory()),
    ];
    out.extend(
        virtual_memory_details()
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v)),
    );
    out.extend(storage_details());
    out.extend(
        details()
            .into_iter()
            .filter(|(k, _)| side != "server" || *k != "Render Settings")
            .map(|(k, v)| (k.to_owned(), v)),
    );
    out
}

/// The thread's name as vanilla's reports say it: the main thread is the client's "Render thread"
/// and the dedicated server's "Server thread".
fn thread_name(side: &str) -> String {
    let current = std::thread::current();
    match current.name() {
        Some("main") | None if side == "server" => "Server thread".into(),
        Some("main") | None => "Render thread".into(),
        Some(name) => name.into(),
    }
}

/// What starts the stderr line naming a saved report, the path follows: the Launch API's
/// promise to launchers (docs/api/launch.md), so it never changes within a line of that API.
pub const SAVED_LINE: &str = "Horizon: crash report saved to ";

/// Writes the report and tells where it is; the log gets the error too.
fn deliver(home: &Path, report: Report) -> Option<PathBuf> {
    if REPORTED.swap(true, Ordering::SeqCst) {
        return None;
    }
    // The panic is on stderr already: the stack goes to the log only.
    crate::logging::write_only(
        log::Level::Error,
        &format!(
            "Horizon crashed: {}\n{}",
            report.error,
            report
                .stack
                .lines()
                .map(|l| format!("\tat {l}"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    );
    crate::logging::flush();
    crate::telemetry::keep_crash(home, &report);
    // A player of a shared game folder (`--player-dir`) finds the report beside its own log.
    match report.save(crate::logging::player_dir_override().unwrap_or(home)) {
        Ok(path) => {
            eprintln!("{SAVED_LINE}{}", path.display());
            Some(path)
        }
        Err(e) => {
            eprintln!("Horizon: could not save a crash report: {e}");
            eprintln!("{}", report.text());
            None
        }
    }
}

/// The report for a hung server tick, written by the watchdog thread
/// (`ServerWatchdog`): the stuck thread's stack is not available to Rust, so
/// the report carries none.
pub fn report_watchdog(home: &Path, side: &'static str, message: String) -> Option<PathBuf> {
    deliver(
        home,
        Report {
            time: Local::now(),
            description: "Watching Server".into(),
            error: format!("{message} (Watching Server)"),
            stack: String::new(),
            thread: thread_name(side),
            side,
            details: system_details(side),
            log: crate::logging::recent_lines(),
        },
    )
}

/// `MinecraftServer.reportPacketHandlingException`: a server packet handler's
/// exception is logged and kept for the crash report's details, under
/// `Packet error`, naming the packet type and the stack where it was raised.
pub fn report_packet_error(packet_type: impl AsRef<str>, error: impl std::fmt::Display) {
    let packet_type = packet_type.as_ref();
    let error = error.to_string();
    log::error!("Error handling packet {packet_type}: {error}");
    let stack = stack_lines(
        &std::backtrace::Backtrace::force_capture().to_string(),
        false,
    );
    let mut detail = format!("{packet_type}: {error}");
    for line in stack.lines() {
        let _ = write!(detail, "\n\tat {line}");
    }
    set_detail("Packet error", detail);
}

fn payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "Box<dyn Any>".into())
}

fn panic_message(info: &std::panic::PanicHookInfo) -> String {
    let text = payload_text(info.payload());
    attributed(match info.location() {
        Some(at) => format!("panicked at {at}:\n{text}"),
        None => format!("panicked:\n{text}"),
    })
}

/// A `std::backtrace` as one line a frame, `function (file:line:col)`. Captured in a panic hook
/// (`from_panic`), it starts at the frame that panicked: the hook's and the panic machinery's
/// frames go. Paths inside the workspace lose the build machine's prefix.
pub fn stack_lines(backtrace: &str, from_panic: bool) -> String {
    // The workspace as it was on the machine that built this binary (it need not exist here).
    // A report names workspace files the same way on every host, whatever
    // separator the build machine used.
    let manifest = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    let root = manifest
        .strip_suffix("crates/horizon-client-render")
        .unwrap_or(&manifest);
    let mut frames: Vec<(String, Option<String>)> = Vec::new();
    for line in backtrace.lines() {
        let line = line.trim();
        if let Some(at) = line.strip_prefix("at ") {
            if let Some(frame) = frames.last_mut() {
                frame.1 = Some(short_path(&at.replace('\\', "/"), root).to_owned());
            }
        } else if let Some((n, name)) = line.split_once(": ")
            && n.chars().all(|c| c.is_ascii_digit())
        {
            frames.push((name.to_owned(), None));
        }
    }
    let machinery = |name: &str| {
        [
            "std::panicking::",
            "core::panicking::",
            "std::sys::backtrace::",
            "__rustc::",
        ]
        .iter()
        .any(|p| name.starts_with(p))
            || name.contains("rust_begin_unwind")
    };
    // The hook's frames, then the panic machinery's, then the code that panicked.
    let top = frames.iter().take(30).position(|(name, _)| machinery(name));
    let first = match top.filter(|_| from_panic) {
        Some(start) => {
            start
                + frames[start..]
                    .iter()
                    .take_while(|(name, _)| machinery(name))
                    .count()
        }
        None => 0,
    };
    // Some platforms keep std's own capture frames (`<std::backtrace::Backtrace>::create`).
    let first = first
        + frames[first..]
            .iter()
            .take_while(|(name, _)| name.trim_start_matches('<').starts_with("std::backtrace"))
            .count();
    frames[first..]
        .iter()
        .map(|(name, at)| match at {
            Some(at) => format!("{name} ({at})\n"),
            None => format!("{name}\n"),
        })
        .collect()
}

/// A source path without the build machine's folders: relative to the workspace, or from the
/// crate's folder for dependencies (`winit-0.30.13/src/event_loop.rs:642:56`).
fn short_path<'a>(path: &'a str, root: &str) -> &'a str {
    if let Some(rest) = path.strip_prefix(root) {
        return rest;
    }
    if let Some(i) = path.find("/registry/src/") {
        let rest = &path[i + "/registry/src/".len()..];
        if let Some((_index, krate)) = rest.split_once('/') {
            return krate;
        }
    }
    path
}

/// A report for a panic, with the stack captured now (RUST_BACKTRACE or not).
pub fn panic_report(info: &std::panic::PanicHookInfo, side: &'static str) -> Report {
    Report {
        time: Local::now(),
        description: "Unexpected error".into(),
        error: panic_message(info),
        stack: stack_lines(
            &std::backtrace::Backtrace::force_capture().to_string(),
            true,
        ),
        thread: thread_name(side),
        side,
        details: system_details(side),
        log: crate::logging::recent_lines(),
    }
}

/// Whether `name` is one of the shared worker pool's threads (`horizon_threads::jobs`), vanilla's
/// `Util` worker threads.
fn is_worker_thread(name: Option<&str>) -> bool {
    name.is_some_and(|n| n.starts_with("horizon-worker-"))
}

/// `Util.onThreadException`: a panic on a worker thread is made a report titled "Exception on
/// worker thread", with the thread's name, as `BlockableEventLoop.relayDelayCrash` hands it to
/// the main thread.
pub fn worker_panic_report(info: &std::panic::PanicHookInfo, side: &'static str) -> Report {
    Report {
        description: "Exception on worker thread".into(),
        ..panic_report(info, side)
    }
}

/// Reports panics: on the main thread a crash report (the panic then ends the game, exit code
/// 101); on a worker thread (`Util.onThreadException`) a crash report too, and the game ends
/// with it; on other threads the error goes to the log, as vanilla's uncaught exception handler
/// does. The default hook still prints the panic. A panic inside `contain` is only logged. A
/// panic inside a native mod's hook names the mod and the hook.
pub fn install(home: PathBuf, side: &'static str) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if contained_panic(info) {
            return;
        }
        default(info);
        let main = std::thread::current().name() == Some("main");
        if main {
            deliver(&home, panic_report(info, side));
        } else if is_worker_thread(std::thread::current().name()) {
            deliver(&home, worker_panic_report(info, side));
            // The crash ends the game, as the relayed report does on vanilla's main thread.
            std::process::exit(101);
        } else {
            log::error!(
                "Caught previously unhandled exception in thread {}: {}",
                thread_name(side),
                panic_message(info)
            );
        }
    }));
}

/// Vanilla's debug crash (`key.debug.crash` held for ten seconds): the error `main` gets back,
/// with the stack where it was raised.
#[derive(Debug)]
pub struct DebugCrash {
    stack: String,
}

impl DebugCrash {
    pub const MESSAGE: &str = "Manually triggered debug crash";
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            stack: stack_lines(
                &std::backtrace::Backtrace::force_capture().to_string(),
                false,
            ),
        }
    }
}

impl std::fmt::Display for DebugCrash {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(Self::MESSAGE)
    }
}

impl std::error::Error for DebugCrash {}

/// A report for an error `main` got back: the game ends with it.
pub fn report_error(
    home: &Path,
    side: &'static str,
    error: &(dyn std::error::Error + 'static),
) -> Option<PathBuf> {
    if let Some(debug) = error.downcast_ref::<DebugCrash>() {
        return deliver(
            home,
            Report {
                time: Local::now(),
                description: DebugCrash::MESSAGE.into(),
                error: DebugCrash::MESSAGE.into(),
                stack: debug.stack.clone(),
                thread: thread_name(side),
                side,
                details: system_details(side),
                log: crate::logging::recent_lines(),
            },
        );
    }
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(e) = source {
        let _ = write!(message, "\nCaused by: {e}");
        source = e.source();
    }
    deliver(
        home,
        Report {
            time: Local::now(),
            description: "Fatal error".into(),
            error: message,
            stack: String::new(),
            thread: thread_name(side),
            side,
            details: system_details(side),
            log: crate::logging::recent_lines(),
        },
    )
}

/// Called every frame: panics once `HORIZON_DEBUG_CRASH` asks (development builds only).
pub fn debug_crash_tick() {
    static AT: std::sync::OnceLock<Option<(std::time::Instant, std::time::Duration)>> =
        std::sync::OnceLock::new();
    if let Some((first, after)) =
        AT.get_or_init(|| debug_crash_after().map(|d| (std::time::Instant::now(), d)))
        && first.elapsed() >= *after
    {
        panic!("Manually triggered debug crash");
    }
}

/// Development builds crash on purpose when `HORIZON_DEBUG_CRASH` is set (vanilla has F3+C held
/// for ten seconds): the number is seconds after the first frame (default 5).
pub fn debug_crash_after() -> Option<std::time::Duration> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let value = std::env::var("HORIZON_DEBUG_CRASH").ok()?;
    let seconds = value.parse::<f64>().unwrap_or(5.0).max(0.0);
    Some(std::time::Duration::from_secs_f64(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_reports_its_built_in_version() {
        // release.yml builds with HORIZON_VERSION (docs/versioning.md): `v0.2.3`, wherever it is installed.
        if let Some(label) = horizon_core::release::nightly_label() {
            assert_eq!(super::version(), label);
            assert_eq!(release_tag(), horizon_core::release::nightly_version());
            return;
        }
        match horizon_core::release::RELEASE {
            Some(version) => {
                assert_eq!(release_tag(), Some(format!("v{version}")));
                assert_eq!(super::version(), format!("v{version}"));
            }
            None => assert!(release_tag().is_none() || super::version().contains("(client ")),
        }
    }

    #[test]
    fn a_panic_in_a_native_mods_hook_names_it() {
        let outer = enter_native_mod(NativeModCall {
            id: None,
            index: 1,
            hook: "render",
        });
        let inner = enter_native_mod(NativeModCall {
            id: Some("b"),
            index: 0,
            hook: "tick",
        });
        assert!(attributed("boom".into()).ends_with("\nin native mod b, hook tick"));
        drop(inner);
        assert!(attributed("boom".into()).ends_with("\nin native mod #1, hook render"));
        drop(outer);
        assert_eq!(attributed("boom".into()), "boom");
    }

    fn report() -> Report {
        Report {
            time: chrono::TimeZone::with_ymd_and_hms(&Local, 2026, 10, 14, 9, 5, 7).unwrap(),
            description: "Unexpected error".into(),
            error: "panicked at src/game.rs:10:5:\nboom".into(),
            stack: "horizon_client::game::frame (src/game.rs:10:5)\n".into(),
            thread: "Render thread".into(),
            side: "client",
            details: vec![
                ("Horizon Version".into(), "0.1.0".into()),
                ("Minecraft Version".into(), "26.3".into()),
                ("Graphics".into(), "Test GPU (Vulkan), driver 1.0".into()),
            ],
            log: vec!["[09:05:06] [Render thread/INFO]: load assets: 1.20s".into()],
        }
    }

    #[test]
    fn file_names_are_vanillas() {
        assert_eq!(
            file_name(&report().time, "client"),
            "crash-2026-10-14_09.05.07-client.txt"
        );
    }

    #[test]
    fn the_report_reads_like_vanillas() {
        let text = report().text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "---- Horizon Crash Report ----");
        assert!(lines[1].starts_with("// "));
        assert_eq!(lines[3], "Time: 2026-10-14 09:05:07");
        assert_eq!(lines[4], "Description: Unexpected error");
        assert_eq!(lines[6], "panicked at src/game.rs:10:5:");
        assert_eq!(lines[7], "boom");
        assert_eq!(
            lines[8],
            "\tat horizon_client::game::frame (src/game.rs:10:5)"
        );
        assert!(text.contains("-- Head --\nThread: Render thread\n"));
        assert!(text.contains(
            "-- System Details --\nDetails:\n\tHorizon Version: 0.1.0\n\tMinecraft Version: 26.3\n\tGraphics: Test GPU (Vulkan), driver 1.0\n"
        ));
        assert!(text.ends_with(
            "-- Last 1 log lines --\n[09:05:06] [Render thread/INFO]: load assets: 1.20s\n"
        ));
    }

    #[test]
    fn a_dedicated_servers_report_names_its_server_thread_and_no_render_settings() {
        let unnamed = |side: &'static str| {
            std::thread::spawn(move || thread_name(side))
                .join()
                .unwrap()
        };
        assert_eq!(unnamed("server"), "Server thread");
        assert_eq!(unnamed("client"), "Render thread");
        set_detail("Render Settings", "render distance 12");
        let has = |side| {
            system_details(side)
                .iter()
                .any(|(k, _)| k == "Render Settings")
        };
        assert!(has("client"));
        assert!(!has("server"));
        clear_detail("Render Settings");
    }

    #[test]
    fn stacks_start_at_the_panicking_frame() {
        let bt = format!(
            "   0: horizon_client::crash::panic_report\n             at {root}/src/crash.rs:296:16\n   1: std::panicking::panic_with_hook\n             at /rustc/abc/library/std/src/panicking.rs:823:13\n   2: core::panicking::panic_fmt\n             at /rustc/abc/library/core/src/panicking.rs:80:14\n   3: horizon_client::crash::debug_crash_tick\n             at {root}/src/crash.rs:359:9\n   4: winit::dispatch\n             at /home/someone/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/winit-0.30.13/src/event_loop.rs:642:56\n   5: main\n",
            root = env!("CARGO_MANIFEST_DIR")
        );
        assert_eq!(
            stack_lines(&bt, true),
            "horizon_client::crash::debug_crash_tick (crates/horizon-client-render/src/crash.rs:359:9)\nwinit::dispatch (winit-0.30.13/src/event_loop.rs:642:56)\nmain\n"
        );
    }

    #[test]
    fn contained_panics_come_back_as_errors() {
        assert_eq!(contain(|| 7), Ok(7));
        let error = contain(|| -> u8 { panic!("a pack's program") }).unwrap_err();
        assert!(error.contains("a pack's program"), "{error}");
        // Nested, and the thread is no longer inside one after.
        let outer = contain(|| contain(|| -> u8 { panic!("inner") }));
        assert!(outer.unwrap().unwrap_err().contains("inner"));
        assert_eq!(CONTAINED.with(Cell::get), 0);
    }

    #[test]
    fn the_debug_crash_is_reported_as_vanillas() {
        let error: Box<dyn std::error::Error> = DebugCrash::new().into();
        assert_eq!(error.to_string(), "Manually triggered debug crash");
        let debug = error.downcast_ref::<DebugCrash>().unwrap();
        // The stack starts where the crash was raised (DebugCrash::new, in this file).
        // Debuginfo adds the file and line; stripped builds (`fast`) keep only the symbol.
        let first = debug.stack.lines().next().unwrap();
        assert!(
            first.contains("DebugCrash") && first.contains("new"),
            "{}",
            debug.stack
        );
        if first.contains(" (") {
            assert!(first.contains("crash.rs"), "{}", debug.stack);
        }
    }

    #[test]
    fn worker_threads_are_the_streaming_pool() {
        assert!(is_worker_thread(Some("horizon-worker-3")));
        assert!(!is_worker_thread(Some("main")));
        assert!(!is_worker_thread(None));
    }

    #[test]
    fn a_panic_becomes_a_report() {
        // A real panic through a hook, as the game's would be.
        let caught = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = caught.clone();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if panic_message(info).contains("the test crash") {
                sink.lock().unwrap().push(panic_report(info, "client"));
            }
        }));
        let _ = std::panic::catch_unwind(|| panic!("the test crash"));
        // The same panic inside a native mod's hook, which the hook sees before the unwind.
        let _ = std::panic::catch_unwind(|| {
            let _guard = enter_native_mod(NativeModCall {
                id: Some("a"),
                index: 0,
                hook: "tick",
            });
            panic!("the test crash")
        });
        std::panic::set_hook(previous);
        // A caught panic leaves the thread as it found it.
        assert_eq!(attributed("boom".into()), "boom");
        let mut reports = std::mem::take(&mut *caught.lock().unwrap());
        assert_eq!(reports.len(), 2, "the hook ran for both panics");
        let in_mod = reports.pop().unwrap();
        assert!(
            in_mod.error.ends_with("\nin native mod a, hook tick"),
            "{}",
            in_mod.error
        );
        let report = reports.pop().unwrap();
        assert!(!report.error.contains("native mod"));
        assert!(report.error.contains("the test crash"));
        assert!(report.error.contains("crash.rs"));
        // The first frame is the test's own code, not the panic machinery. With debuginfo
        // it names the file too; stripped builds (`fast`) keep only the symbol.
        let first = report.stack.lines().next().unwrap();
        assert!(
            first.contains("a_panic_becomes_a_report"),
            "{}",
            report.stack
        );
        if first.contains(" (") {
            assert!(first.contains("crash.rs"), "{}", report.stack);
        }
        let text = report.text();
        assert!(text.contains("Description: Unexpected error"));
        assert!(text.contains(&format!(
            "\tMinecraft Version: {}\n",
            horizon_core::VANILLA_VERSION
        )));
        assert!(text.contains("\tOperating System: "));
        assert!(text.contains("\tCPU: "));
        let home = std::env::temp_dir().join(format!("horizon-crash-save-{}", std::process::id()));
        let path = report.save(&home).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .ends_with("-client.txt")
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn locations_are_printed_like_crash_report_category() {
        assert_eq!(
            format_location(-64, 319, [100, -64, -300]),
            "World: (100,-64,-300), Section: (at 4,0,4 in 6,-4,-19; chunk contains blocks 96,-64,-304 to 111,319,-289), Region: (0,-1; contains chunks 0,-32 to 31,-1, blocks 0,-64,-512 to 511,319,-1)"
        );
        assert_eq!(
            format_location(-64, 319, [0, 0, 0]),
            "World: (0,0,0), Section: (at 0,0,0 in 0,0,0; chunk contains blocks 0,-64,0 to 15,319,15), Region: (0,0; contains chunks 0,0 to 31,31, blocks 0,-64,0 to 511,319,511)"
        );
        assert_eq!(
            format_location_at(-64, 319, [100.5, -63.2, -299.9]),
            format!(
                "100.50,-63.20,-299.90 - {}",
                format_location(-64, 319, [100, -64, -300])
            )
        );
    }

    #[test]
    fn block_details_carry_the_state_and_location() {
        populate_block_details("minecraft:stone", -64, 319, [100, -64, -300]);
        let has = |key: &str, value: &str| details().iter().any(|(k, v)| *k == key && v == value);
        assert!(has("Block", "minecraft:stone"));
        assert!(has(
            "Block location",
            &format_location(-64, 319, [100, -64, -300])
        ));
        clear_detail("Block");
        clear_detail("Block location");
        assert!(!has("Block", "minecraft:stone"));
    }

    #[test]
    fn a_packet_error_records_its_packet_type_and_stack() {
        clear_detail("Packet error");
        report_packet_error(
            "minecraft:set_creative_mode_slot",
            "Invalid packet: count 100 is not in 1..=99",
        );
        let detail = details()
            .into_iter()
            .find(|(key, _)| *key == "Packet error")
            .map(|(_, value)| value)
            .expect("a packet error detail is recorded");
        assert!(
            detail.contains("minecraft:set_creative_mode_slot"),
            "{detail}"
        );
        assert!(
            detail.contains("Invalid packet: count 100 is not in 1..=99"),
            "{detail}"
        );
        let mut lines = detail.lines();
        let first = lines.next().expect("packet error line");
        assert!(first.starts_with("minecraft:set_creative_mode_slot: "), "{detail}");
        let stack = lines.next().expect("the exception stack is recorded");
        assert!(stack.starts_with("\tat "), "{detail}");
        assert!(
            stack.contains("report_packet_error")
                || stack.contains("a_packet_error_records_its_packet_type"),
            "{detail}"
        );
        clear_detail("Packet error");
    }

    #[test]
    fn virtual_memory_lines_are_oshi_mebibytes() {
        let info = parse_meminfo(
            "MemTotal:       16777216 kB\n\
             MemAvailable:    8388608 kB\n\
             SwapTotal:       1048576 kB\n\
             SwapFree:         524288 kB\n\
             CommitLimit:    12582912 kB\n",
        );
        assert_eq!(
            virtual_memory_rows(&info),
            [
                ("Virtual memory max (MiB)", "12288.00".to_owned()),
                ("Virtual memory used (MiB)", "8704.00".to_owned()),
                ("Swap memory total (MiB)", "1024.00".to_owned()),
                ("Swap memory used (MiB)", "512.00".to_owned()),
            ]
        );
        // OSHI's fallback when the kernel has no MemAvailable line.
        let fallback = parse_meminfo(
            "MemTotal:       1048576 kB\n\
             MemFree:         262144 kB\n\
             Active(file):    131072 kB\n\
             Inactive(file):   65536 kB\n\
             SReclaimable:     32768 kB\n",
        );
        assert_eq!(
            fallback.mem_available,
            (262144 + 131072 + 65536 + 32768) * 1024
        );
        assert_eq!(size_in_mib(1024 * 1024 * 1024), 1024.0);
    }

    #[test]
    fn storage_space_lines_have_vanillas_text_and_error_cases() {
        let (key, value) = space_for_path("x", None);
        assert_eq!(key, "Space in storage for x (MiB)");
        assert_eq!(value, "<path not set>");
        let bad = std::ffi::OsString::from("bad\0path");
        let (_, value) = space_for_path("bad", Some(Path::new(&bad)));
        assert_eq!(value, "<invalid path>");
        assert_eq!(
            space_text(512 * 1024 * 1024, 1024 * 1024 * 1024),
            "available: 512.00, total: 1024.00"
        );
        let temp = std::env::temp_dir();
        let (_, value) = space_for_path("tmp", Some(temp.as_path()));
        assert!(
            value.starts_with("available: ") && value.contains(", total: "),
            "{value}"
        );
        let missing = temp.join(format!("horizon-no-such-crash-path-{}", std::process::id()));
        let (_, value) = space_for_path("missing", Some(missing.as_path()));
        assert_eq!(value, "ERR");
        let keys: Vec<String> = storage_details().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            [
                "Space in storage for tmpdir (MiB)",
                "Space in storage for workdir (MiB)"
            ]
        );
    }
}
