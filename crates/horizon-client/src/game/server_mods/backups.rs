//! Fastback-style in-engine backups for the bare dedicated server: the game glue around
//! `horizon_server_mods::backups` (zip archives in `<world>/backups/`, the automatic schedule,
//! `/backup` and the live restore swap).
use super::commands::Line;
use crate::game::{
    Game,
    dedicated::{log, set_auto_save},
};
use horizon_client::text::Text;
use horizon_server_mods::backups::{self as pure, BackupEntry, Command, Config, Schedule};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// A Fastback live restore waiting for the dedicated server to stop and swap the world's files.
pub(in crate::game) struct RestoreRequest {
    pub id: String,
    pub world_dir: PathBuf,
    pub staging: PathBuf,
    pub replaced_name: String,
}

/// The pending live restore: set by `/backup restore`, taken by the dedicated server loop
/// once the world is saved and closed.
static RESTORE_REQUEST: Mutex<Option<RestoreRequest>> = Mutex::new(None);

/// Takes the pending restore, if any.
pub(in crate::game) fn take_restore_request() -> Option<RestoreRequest> {
    RESTORE_REQUEST
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}

fn restore_pending() -> bool {
    RESTORE_REQUEST
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

/// The backup lock file an in-game live restore holds while it swaps and reloads the world.
/// It is shared with the supervisor's periodic and API backups (`<server>/.horizon/backup.lock`).
const LOCK_FILE: &str = "backup.lock";
const LOCK_CONFLICT: &str = "A backup is already running; try again in a moment";

/// The path of the held live-restore lock, when one is held by this process.
static RESTORE_LOCK: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The `.horizon` lock folder for a server root: `None` for a bare dedicated server, which
/// runs without the supervisor's lock.
fn lock_dir_from(root: Option<OsString>) -> Option<PathBuf> {
    let root = root?;
    if root.is_empty() {
        return None;
    }
    Some(PathBuf::from(root).join(".horizon"))
}

fn lock_dir() -> Option<PathBuf> {
    lock_dir_from(std::env::var_os("HORIZON_SERVER_ROOT"))
}

fn lock_path_in(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE)
}

fn lock_path() -> Option<PathBuf> {
    lock_dir().map(|dir| lock_path_in(&dir))
}

/// Takes the backup lock at `path` atomically (`create_new`); fails with [`LOCK_CONFLICT`]
/// when another backup or restore holds it.
fn try_lock_path(path: &Path) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err(format!("{}: has no parent folder", path.display()));
    };
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(LOCK_CONFLICT.into());
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Err(e) = writeln!(file, "pid={} time={secs}", std::process::id()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

fn unlock_path(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => log(
            "WARN",
            &format!("Fastback: could not remove {}: {e}", path.display()),
        ),
    }
}

fn hold_restore_lock(path: PathBuf) {
    let previous = RESTORE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(path);
    if let Some(previous) = previous {
        unlock_path(&previous);
    }
}

/// Acquires the supervisor's backup lock when the game runs under it; nothing to take for a
/// bare dedicated server.
fn acquire_restore_lock() -> Result<(), String> {
    let Some(path) = lock_path() else {
        return Ok(());
    };
    try_lock_path(&path)?;
    hold_restore_lock(path);
    Ok(())
}

/// Releases the live-restore lock, if one is held (removing its file; a missing one is fine).
pub(in crate::game) fn release_restore_lock() {
    let path = RESTORE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(path) = path {
        unlock_path(&path);
    }
}

/// The reloaded world is ready: the live restore is over and the supervisor may back up again.
pub(in crate::game) fn restore_reload_ready() {
    release_restore_lock();
}

/// A fresh dedicated start clears a stale restore lock left behind by a killed restore.
/// Under `horizon-server` the supervisor clears stale locks before spawning the game (and may
/// hold the lock itself for its own backup), so the game leaves it alone there.
pub(in crate::game) fn clear_stale_restore_lock() {
    if std::env::var_os("HORIZON_SUPERVISOR").is_some() {
        return;
    }
    if RESTORE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
    {
        return;
    }
    if let Some(path) = lock_path() {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => log(
                "WARN",
                &format!("Fastback: could not remove stale {}: {e}", path.display()),
            ),
        }
    }
}

/// Whether periodic snapshots are off: under `horizon-server`, the supervisor's `[backups]`
/// schedule owns them.
fn supervisor_interval(interval_secs: u64, under_supervisor: bool) -> u64 {
    if under_supervisor && interval_secs > 0 {
        0
    } else {
        interval_secs
    }
}

pub(super) struct Fastback {
    pub config: Config,
    pub world_dir: PathBuf,
    schedule: Schedule,
    ticks: u64,
    busy: bool,
    worker: Option<JoinHandle<()>>,
    done: Option<Receiver<Result<(String, u64), String>>>,
    paused_autosave: Option<bool>,
    last_snapshot: Option<String>,
}

pub(super) fn load(world_dir: &Path) -> Option<Fastback> {
    let conf = fs::read_to_string(world_dir.join("fastback.conf")).ok();
    let (mut config, warnings) = pure::load_config(conf.as_deref());
    for warning in warnings {
        log("WARN", &warning);
    }
    if !config.enabled {
        log("INFO", "Fastback backups are disabled in fastback.conf");
        return None;
    }
    let under_supervisor = std::env::var_os("HORIZON_SUPERVISOR").is_some();
    let configured_interval = config.interval_secs;
    config.interval_secs = supervisor_interval(configured_interval, under_supervisor);
    if config.interval_secs != configured_interval {
        log(
            "INFO",
            "Fastback periodic backups are off under horizon-server (the supervisor's [backups] schedule owns them); /backup still works",
        );
    }
    let every = if config.interval_secs == 0 {
        "off".to_owned()
    } else {
        pure::format_duration(config.interval_secs)
    };
    log(
        "INFO",
        &format!(
            "Fastback backups: snapshots in {} every {} (keep {})",
            backups_dir(world_dir).display(),
            every,
            config.keep
        ),
    );
    let schedule = pure::fresh_schedule(&config);
    let last_snapshot = list_entries(world_dir)
        .into_iter()
        .next()
        .map(|entry| entry.id);
    Some(Fastback {
        config,
        world_dir: world_dir.to_path_buf(),
        schedule,
        ticks: 0,
        busy: false,
        worker: None,
        done: None,
        paused_autosave: None,
        last_snapshot,
    })
}

fn backups_dir(world_dir: &Path) -> PathBuf {
    world_dir.join("backups")
}

fn list_entries(world_dir: &Path) -> Vec<BackupEntry> {
    let mut entries = Vec::new();
    let Ok(read) = fs::read_dir(backups_dir(world_dir)) else {
        return entries;
    };
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if let Some(parsed) = pure::parse_entry(&name, meta.len()) {
            entries.push(parsed);
        }
    }
    pure::sort_newest_first(&mut entries);
    entries
}

fn add_dir(zip: &mut ZipWriter<BufWriter<File>>, dir: &Path, prefix: &str) -> Result<(), String> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "session.lock" || name == "backups" || name.ends_with(".zip.part") {
            continue;
        }
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if file_type.is_symlink() {
            return Err(format!("Cannot back up symbolic link: {}", path.display()));
        }
        let inner = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if file_type.is_dir() {
            add_dir(zip, &path, &inner)?;
        } else if file_type.is_file() {
            zip.start_file(inner.as_str(), options)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let mut file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            io::copy(&mut file, zip).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn create_archive(world_dir: &Path, id: &str) -> Result<u64, String> {
    let dir = backups_dir(world_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let final_path = dir.join(format!("{id}.zip"));
    let part_path = dir.join(format!("{id}.zip.part"));
    let result = (|| -> Result<u64, String> {
        let file = File::create(&part_path).map_err(|e| format!("{}: {e}", part_path.display()))?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        add_dir(&mut zip, world_dir, "")?;
        let file = zip
            .finish()
            .map_err(|e| format!("{}: {e}", part_path.display()))?
            .into_inner()
            .map_err(|e| format!("{}: {e}", part_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("{}: {e}", part_path.display()))?;
        let bytes = file
            .metadata()
            .map_err(|e| format!("{}: {e}", part_path.display()))?
            .len();
        drop(file);
        fs::rename(&part_path, &final_path)
            .map_err(|e| format!("{}: {e}", final_path.display()))?;
        Ok(bytes)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

fn safe_archive_path(name: &str) -> Result<PathBuf, String> {
    let unsafe_name = || format!("unsafe path in backup: {name:?}");
    if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return Err(unsafe_name());
    }
    if matches!(
        Path::new(name).components().next(),
        Some(std::path::Component::Prefix(_))
    ) {
        return Err(unsafe_name());
    }
    let mut out = PathBuf::new();
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(unsafe_name());
        }
        let bytes = part.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(unsafe_name());
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        return Err(unsafe_name());
    }
    Ok(out)
}

fn restore_archive(world_dir: &Path, id: &str) -> Result<PathBuf, String> {
    let backups = backups_dir(world_dir);
    let source = backups.join(format!("{id}.zip"));
    if !source.is_file() {
        return Err(format!("backup '{id}' does not exist"));
    }
    let dest = backups.join("restores").join(id);
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    let file = File::open(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("{}: {e}", source.display()))?;
    match zip.by_name("level.dat") {
        Ok(entry) if !entry.is_dir() => {}
        _ => return Err("backup has no level.dat".into()),
    }
    let result = (|| -> Result<(), String> {
        fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        for index in 0..zip.len() {
            let mut entry = zip
                .by_index(index)
                .map_err(|e| format!("{}: {e}", source.display()))?;
            let name = entry
                .name()
                .map_err(|e| format!("{}: {e}", source.display()))?
                .into_owned();
            let relative =
                safe_archive_path(&name).map_err(|e| format!("{}: {e}", source.display()))?;
            let out = dest.join(&relative);
            if entry.is_dir() {
                fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
                continue;
            }
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            let mut file = File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            io::copy(&mut entry, &mut file).map_err(|e| format!("{}: {e}", out.display()))?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(dest)
}

/// Checks a freshly extracted restore tree before the world is saved and stopped: `level.dat`
/// must be present and every staged entry name must be safe. On failure `restore_command`
/// removes the staging folder; `apply_restore` leaves it in place.
fn validate_staged_restore(staging: &Path) -> Result<(), String> {
    if !staging.join("level.dat").is_file() {
        return Err("backup has no level.dat".into());
    }
    let names = collect_restore_entries(staging)?;
    pure::validate_restore_entries(names.iter().map(String::as_str))
}

/// Lists every file and directory in `root` as a slash-separated relative path (directories
/// end in `/`), for [`pure::validate_restore_entries`].
fn collect_restore_entries(root: &Path) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .collect::<io::Result<Vec<_>>>()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if file_type.is_symlink() {
                return Err(format!("Cannot restore symbolic link: {}", path.display()));
            }
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                return Err(format!("unsafe path in backup: {file_name:?}"));
            };
            let relative = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if file_type.is_dir() {
                out.push(format!("{relative}/"));
                walk(&path, &relative, out)?;
            } else if file_type.is_file() {
                out.push(relative);
            } else {
                return Err(format!("unsupported entry in backup: {}", path.display()));
            }
        }
        Ok(())
    }
    let mut names = Vec::new();
    walk(root, "", &mut names)?;
    Ok(names)
}

/// Removes a path, file or directory alike; a missing path is fine.
fn remove_path_inner(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Removes a staged top-level entry during a failed restore, file or directory alike.
fn remove_path(path: &Path) {
    let _ = remove_path_inner(path);
}

/// Copies one staged entry into the live world, recursively.
fn copy_restore_tree(src: &Path, dest: &Path) -> Result<(), String> {
    let file_type = fs::symlink_metadata(src)
        .map_err(|e| format!("{}: {e}", src.display()))?
        .file_type();
    if file_type.is_symlink() {
        return Err(format!("Cannot restore symbolic link: {}", src.display()));
    }
    if file_type.is_dir() {
        fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let mut entries: Vec<_> = fs::read_dir(src)
            .map_err(|e| format!("{}: {e}", src.display()))?
            .collect::<io::Result<Vec<_>>>()
            .map_err(|e| format!("{}: {e}", src.display()))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            copy_restore_tree(&entry.path(), &dest.join(entry.file_name()))?;
        }
        Ok(())
    } else if file_type.is_file() {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(src, dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        Ok(())
    } else {
        Err(format!("unsupported entry in backup: {}", src.display()))
    }
}

/// Moves `src` to `dst`, trying `rename` first (atomic on one filesystem) and falling back to a
/// recursive copy followed by removing the source. The destination must not exist.
fn move_path_with(
    src: &Path,
    dst: &Path,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let rename_err = if fs::symlink_metadata(dst).is_ok() {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", dst.display()),
        )
    } else {
        match rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e) => e,
        }
    };
    if fs::symlink_metadata(dst).is_ok() {
        return Err(format!(
            "moving {} to {} failed: rename: {rename_err}; copy: {} already exists",
            src.display(),
            dst.display(),
            dst.display()
        ));
    }
    if let Err(copy_err) = copy_restore_tree(src, dst) {
        remove_path(dst);
        return Err(format!(
            "moving {} to {} failed: rename: {rename_err}; copy: {copy_err}",
            src.display(),
            dst.display()
        ));
    }
    if let Err(e) = remove_path_inner(src) {
        remove_path(dst);
        return Err(format!(
            "moving {} to {} failed: rename: {rename_err}; copy succeeded but removing the source failed: {e}",
            src.display(),
            dst.display()
        ));
    }
    Ok(())
}

/// [`move_path_with`] with the real filesystem rename.
fn move_path(src: &Path, dst: &Path) -> Result<(), String> {
    move_path_with(src, dst, |src, dst| fs::rename(src, dst))
}

/// Creates `<backups>/<base>`, appending `-2`, `-3`, ... until the name is free.
fn unique_replaced_dir(backups: &Path, base: &str) -> Result<PathBuf, String> {
    let mut name = base.to_owned();
    let mut suffix: u64 = 2;
    loop {
        let candidate = backups.join(&name);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                name = format!("{base}-{suffix}");
                suffix = suffix.saturating_add(1);
            }
            Err(e) => return Err(format!("{}: {e}", candidate.display())),
        }
    }
}

/// Undoes the live-world swap after a failure: removes what the restore copied in and moves
/// the live world's entries back out of `replaced_dir`. Returns what could not be put back;
/// on failure `replaced_dir` is kept with every entry that could not be moved back.
fn rollback_restore(
    world_dir: &Path,
    replaced_dir: &Path,
    created: &[OsString],
    moved: &[OsString],
) -> Vec<String> {
    let mut errors = Vec::new();
    for name in created.iter().rev() {
        let path = world_dir.join(name);
        if let Err(e) = remove_path_inner(&path) {
            errors.push(format!("could not remove {}: {e}", path.display()));
        }
    }
    for name in moved.iter().rev() {
        let from = replaced_dir.join(name);
        let to = world_dir.join(name);
        if let Err(e) = move_path(&from, &to) {
            errors.push(format!("could not move {} back: {e}", from.display()));
        }
    }
    if errors.is_empty()
        && fs::read_dir(replaced_dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false)
    {
        let _ = fs::remove_dir(replaced_dir);
    }
    errors
}

/// The error returned by [`apply_restore`] when its swap failed and the rollback did or did
/// not put the previous live world back.
fn rollback_error(context: String, errors: Vec<String>, replaced_dir: &Path) -> String {
    if errors.is_empty() {
        format!("{context}; the live world was restored")
    } else {
        format!(
            "{context}; rollback incomplete ({}); the remaining previous world files are kept in {}",
            errors.join("; "),
            replaced_dir.display()
        )
    }
}

/// Swaps a validated staged snapshot into the live world folder after the server closed its
/// world: the live world's save data moves to `<world>/backups/<replaced_name>`, preserved
/// entries (`backups`, `session.lock`, configs) stay, and the staged files are copied in.
/// On failure the live world is restored and `Err` is returned. Returns the replaced folder.
pub(in crate::game) fn apply_restore(req: &RestoreRequest) -> Result<PathBuf, String> {
    let world_dir = &req.world_dir;
    let staging = &req.staging;
    if !staging.is_dir() {
        return Err(format!(
            "restore staging folder {} is missing",
            staging.display()
        ));
    }
    validate_staged_restore(staging)?;
    if req.replaced_name.is_empty()
        || req.replaced_name == "."
        || req.replaced_name == ".."
        || req.replaced_name.contains(['/', '\\', '\0'])
    {
        return Err(format!(
            "invalid replaced world folder name {:?}",
            req.replaced_name
        ));
    }

    let mut staged: Vec<_> = fs::read_dir(staging)
        .map_err(|e| format!("{}: {e}", staging.display()))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|e| format!("{}: {e}", staging.display()))?;
    staged.sort_by_key(|entry| entry.file_name());
    let staged: Vec<(OsString, PathBuf)> = staged
        .into_iter()
        .filter(|entry| {
            let name = entry.file_name();
            !name.to_str().is_some_and(pure::preserved_on_restore)
        })
        .map(|entry| (entry.file_name(), entry.path()))
        .collect();

    let mut live: Vec<_> = fs::read_dir(world_dir)
        .map_err(|e| format!("{}: {e}", world_dir.display()))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|e| format!("{}: {e}", world_dir.display()))?;
    live.sort_by_key(|entry| entry.file_name());
    let live: Vec<OsString> = live
        .into_iter()
        .map(|entry| entry.file_name())
        .filter(|name| !name.to_str().is_some_and(pure::preserved_on_restore))
        .collect();

    let backups = backups_dir(world_dir);
    fs::create_dir_all(&backups).map_err(|e| format!("{}: {e}", backups.display()))?;
    let replaced_dir = unique_replaced_dir(&backups, &req.replaced_name)?;

    let mut moved = Vec::new();
    for name in live {
        let from = world_dir.join(&name);
        let to = replaced_dir.join(&name);
        if let Err(e) = move_path(&from, &to) {
            let errors = rollback_restore(world_dir, &replaced_dir, &[], &moved);
            return Err(rollback_error(
                format!("moving {} aside: {e}", from.display()),
                errors,
                &replaced_dir,
            ));
        }
        moved.push(name);
    }

    let mut created = Vec::new();
    for (name, src) in staged {
        let dest = world_dir.join(&name);
        if fs::symlink_metadata(&dest).is_ok() {
            let errors = rollback_restore(world_dir, &replaced_dir, &created, &moved);
            return Err(rollback_error(
                format!("{} already exists", dest.display()),
                errors,
                &replaced_dir,
            ));
        }
        created.push(name);
        if let Err(e) = copy_restore_tree(&src, &dest) {
            let errors = rollback_restore(world_dir, &replaced_dir, &created, &moved);
            return Err(rollback_error(e, errors, &replaced_dir));
        }
    }

    if let Err(e) = fs::remove_dir_all(staging)
        && e.kind() != io::ErrorKind::NotFound
    {
        log(
            "WARN",
            &format!(
                "Fastback: could not remove restore staging {}: {e}",
                staging.display()
            ),
        );
    }
    Ok(replaced_dir)
}

fn prune_archives(world_dir: &Path, keep: usize) -> Vec<String> {
    let entries = list_entries(world_dir);
    let ids = pure::prune_ids(&entries, keep);
    let dir = backups_dir(world_dir);
    for id in &ids {
        let path = dir.join(format!("{id}.zip"));
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => log(
                "WARN",
                &format!("Fastback: could not remove {}: {e}", path.display()),
            ),
        }
    }
    ids
}

/// Remembers the snapshot just created unless pruning already removed it.
fn remember_created_snapshot(last_snapshot: &mut Option<String>, id: &str, pruned: &[String]) {
    *last_snapshot = (!pruned.iter().any(|removed| removed == id)).then(|| id.to_owned());
}

fn make_sync(world_dir: &Path, label: Option<&str>) -> Result<String, String> {
    let entries = list_entries(world_dir);
    let taken: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
    let id = pure::snapshot_id(SystemTime::now(), label, &taken)?;
    create_archive(world_dir, &id)?;
    Ok(id)
}

fn restore_autosave(game: &Game, fb: &mut Fastback) {
    if fb.paused_autosave.take().is_some()
        && let Some(lists) = &game.server_lists
    {
        set_auto_save(lists, true);
    }
}

fn start_worker(
    game: &mut Game,
    fb: &mut Fastback,
    label: Option<&str>,
    automatic: bool,
) -> Result<String, String> {
    if fb.busy {
        return Err("a backup is already running".into());
    }
    if restore_pending() {
        return Err("a restore is already pending".into());
    }
    game.save_game().map_err(|e| e.to_string())?;
    let entries = list_entries(&fb.world_dir);
    let taken: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
    let id = pure::snapshot_id(SystemTime::now(), label, &taken)?;
    let lists = game.server_lists.clone();
    if let Some(lists) = &lists {
        let prev = lists.lock().unwrap_or_else(|e| e.into_inner()).autosave;
        if prev {
            set_auto_save(lists, false);
            fb.paused_autosave = Some(true);
        }
    }
    let world_dir = fb.world_dir.clone();
    let id_for_worker = id.clone();
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("Fastback backup".into())
        .spawn(move || {
            let result =
                create_archive(&world_dir, &id_for_worker).map(|bytes| (id_for_worker, bytes));
            let _ = tx.send(result);
        });
    let worker = match spawned {
        Ok(worker) => worker,
        Err(e) => {
            restore_autosave(game, fb);
            return Err(format!("could not start the backup thread: {e}"));
        }
    };
    fb.worker = Some(worker);
    fb.done = Some(rx);
    fb.busy = true;
    let suffix = if automatic { " (automatic)" } else { "" };
    log(
        "INFO",
        &format!(
            "Backing up the world to {}{suffix}",
            backups_dir(&fb.world_dir)
                .join(format!("{id}.zip"))
                .display()
        ),
    );
    Ok(id)
}

/// Whether this tick starts an automatic snapshot: not busy, an interval is set, the schedule
/// is due, and no live restore is waiting for the world to stop. `/backup restore` runs in the
/// tick prelude before `server_mods::tick`; a periodic snapshot started then would race the
/// world swap (and its worker would hold the world's files open while they are moved aside).
fn auto_snapshot_due(
    busy: bool,
    interval_ticks: u64,
    schedule: &Schedule,
    now_tick: u64,
    restore_pending: bool,
) -> bool {
    !busy && interval_ticks > 0 && schedule.due(now_tick) && !restore_pending
}

pub(super) fn tick(game: &mut Game, fb: &mut Fastback) {
    fb.ticks = fb.ticks.saturating_add(1);
    let outcome = fb.done.as_ref().and_then(|rx| match rx.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("backup worker stopped".into())),
    });
    if let Some(result) = outcome {
        if let Some(worker) = fb.worker.take() {
            let _ = worker.join();
        }
        fb.done = None;
        fb.busy = false;
        restore_autosave(game, fb);
        match result {
            Ok((id, bytes)) => {
                let path = backups_dir(&fb.world_dir).join(format!("{id}.zip"));
                log(
                    "INFO",
                    &format!("Backed up to {} ({bytes} bytes)", path.display()),
                );
                let pruned = prune_archives(&fb.world_dir, fb.config.keep);
                remember_created_snapshot(&mut fb.last_snapshot, &id, &pruned);
                if !pruned.is_empty() {
                    log(
                        "INFO",
                        &format!("Pruned {} old automatic backup(s)", pruned.len()),
                    );
                }
            }
            Err(e) => log("WARN", &format!("The automatic backup failed: {e}")),
        }
    }
    if auto_snapshot_due(
        fb.busy,
        fb.config.interval_ticks(),
        &fb.schedule,
        fb.ticks,
        restore_pending(),
    ) {
        fb.schedule.mark(fb.ticks);
        if let Err(e) = start_worker(game, fb, Some("auto"), true) {
            log("WARN", &format!("The automatic backup failed: {e}"));
        }
    }
}

pub(super) fn shutdown(mut fb: Fastback) {
    if fb.busy {
        if let Some(rx) = fb.done.take() {
            let _ = rx.recv_timeout(Duration::from_secs(30));
        }
        if let Some(worker) = fb.worker.take() {
            let _ = worker.join();
        }
    }
}

/// `/backup restore <query>`: extracts and validates the snapshot, saves the live world, takes
/// a manual `pre-restore` safety snapshot and asks the dedicated server to stop and reload the
/// world in place. The swap itself runs in the dedicated server loop after the world closes.
fn restore_command(game: &mut Game, fb: &mut Fastback, query: &str) -> Vec<Line> {
    if fb.busy {
        return vec![Line::Failure(Text::literal("a backup is already running"))];
    }
    if restore_pending() {
        return vec![Line::Failure(Text::literal("a restore is already pending"))];
    }
    if let Err(e) = acquire_restore_lock() {
        return vec![Line::Failure(Text::literal(e))];
    }
    let entries = list_entries(&fb.world_dir);
    let entry = match pure::select(&entries, query) {
        Ok(entry) => entry,
        Err(e) => {
            release_restore_lock();
            return vec![Line::Failure(Text::literal(e))];
        }
    };
    let staging_path = match restore_archive(&fb.world_dir, &entry.id) {
        Ok(staging) => staging,
        Err(e) => {
            release_restore_lock();
            return vec![Line::Failure(Text::literal(e))];
        }
    };
    if let Err(e) = validate_staged_restore(&staging_path) {
        remove_path(&staging_path);
        release_restore_lock();
        return vec![Line::Failure(Text::literal(e))];
    }
    if let Err(e) = game.save_game() {
        let _ = fs::remove_dir_all(&staging_path);
        release_restore_lock();
        return vec![Line::Failure(Text::literal(format!(
            "The world could not be saved: {e}"
        )))];
    }
    let safety_id = match make_sync(&fb.world_dir, Some(pure::PRE_RESTORE_LABEL)) {
        Ok(id) => id,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_path);
            release_restore_lock();
            log(
                "ERROR",
                &format!("Fastback: the pre-restore snapshot failed: {e}"),
            );
            return vec![Line::Failure(Text::literal(format!(
                "The safety snapshot could not be made: {e}"
            )))];
        }
    };
    fb.last_snapshot = Some(safety_id.clone());
    let request = RestoreRequest {
        id: entry.id.clone(),
        world_dir: fb.world_dir.clone(),
        staging: staging_path.clone(),
        replaced_name: pure::replaced_dir_name(SystemTime::now()),
    };
    let stored = {
        let mut slot = RESTORE_REQUEST.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            false
        } else {
            *slot = Some(request);
            true
        }
    };
    if !stored {
        let _ = fs::remove_dir_all(&staging_path);
        release_restore_lock();
        return vec![Line::Failure(Text::literal("a restore is already pending"))];
    }
    let Some(lists) = game.server_lists.clone() else {
        if let Some(request) = take_restore_request() {
            let _ = fs::remove_dir_all(&request.staging);
        }
        release_restore_lock();
        return vec![Line::Failure(Text::literal("The server is not running"))];
    };
    lists.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
    log(
        "INFO",
        &format!(
            "Restoring backup '{}' (safety snapshot '{}')",
            entry.id, safety_id
        ),
    );
    vec![Line::Success(Text::literal(pure::restore_reply(
        &entry.id, &safety_id,
    )))]
}

/// Why a manual `/backup create` cannot start now, if it can't.
fn create_blocked(fb: &Fastback) -> Option<&'static str> {
    if fb.busy {
        Some("a backup is already running")
    } else if restore_pending() {
        Some("a restore is already pending")
    } else {
        None
    }
}

pub(super) fn run_command(game: &mut Game, fb: &mut Fastback, args: &str, permission: u8) -> bool {
    let lines: Vec<Line> = if permission < 2 {
        vec![Line::Unknown]
    } else {
        match pure::parse_command(args) {
            Err(errors) => errors
                .into_iter()
                .map(|error| Line::Failure(Text::literal(error)))
                .collect(),
            Ok(command) => match command {
                Command::Help => pure::help_lines()
                    .into_iter()
                    .map(|line| Line::Quiet(Text::literal(line)))
                    .collect(),
                Command::List => pure::format_list(&list_entries(&fb.world_dir))
                    .into_iter()
                    .map(|line| Line::Quiet(Text::literal(line)))
                    .collect(),
                Command::Info => {
                    let entries = list_entries(&fb.world_dir);
                    let last = fb
                        .last_snapshot
                        .clone()
                        .or_else(|| entries.first().map(|entry| entry.id.clone()));
                    pure::info_lines(&fb.config, &entries, last.as_deref())
                        .into_iter()
                        .map(|line| Line::Quiet(Text::literal(line)))
                        .collect()
                }
                Command::Create { label } => {
                    if let Some(reason) = create_blocked(fb) {
                        vec![Line::Failure(Text::literal(reason))]
                    } else if let Err(e) = game.save_game() {
                        vec![Line::Failure(Text::literal(format!(
                            "The world could not be saved: {e}"
                        )))]
                    } else {
                        match make_sync(&fb.world_dir, label.as_deref()) {
                            Ok(id) => {
                                let pruned = prune_archives(&fb.world_dir, fb.config.keep);
                                remember_created_snapshot(&mut fb.last_snapshot, &id, &pruned);
                                vec![Line::Success(Text::literal(pure::create_reply(&id)))]
                            }
                            Err(e) => {
                                log("ERROR", &format!("Fastback: backup failed: {e}"));
                                vec![Line::Failure(Text::literal(e))]
                            }
                        }
                    }
                }
                Command::Restore { .. } | Command::Delete { .. } | Command::Prune
                    if permission < 4 =>
                {
                    vec![Line::Unknown]
                }
                Command::Restore { query } => restore_command(game, fb, &query),
                Command::Delete { query } => {
                    let entries = list_entries(&fb.world_dir);
                    match pure::select(&entries, &query) {
                        Err(e) => vec![Line::Failure(Text::literal(e))],
                        Ok(entry) => {
                            let path = backups_dir(&fb.world_dir).join(format!("{}.zip", entry.id));
                            match fs::remove_file(&path) {
                                Ok(()) => {
                                    if fb.last_snapshot.as_deref() == Some(entry.id.as_str()) {
                                        fb.last_snapshot = None;
                                    }
                                    vec![Line::Success(Text::literal(pure::delete_reply(
                                        &entry.id,
                                    )))]
                                }
                                Err(e) => vec![Line::Failure(Text::literal(format!(
                                    "Could not delete backup '{}': {e}",
                                    entry.id
                                )))],
                            }
                        }
                    }
                }
                Command::Prune => {
                    let ids = prune_archives(&fb.world_dir, fb.config.keep);
                    let last_pruned = fb
                        .last_snapshot
                        .as_ref()
                        .is_some_and(|last| ids.iter().any(|id| id == last));
                    if last_pruned {
                        fb.last_snapshot = None;
                    }
                    vec![Line::Success(Text::literal(pure::prune_reply(&ids)))]
                }
            },
        }
    };
    super::commands::answer(game, lines);
    true
}

pub(super) fn snapshot_ids(fb: &Fastback) -> Vec<String> {
    list_entries(&fb.world_dir)
        .into_iter()
        .map(|entry| entry.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct TempWorld(PathBuf);

    impl TempWorld {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "horizon-fastback-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempWorld {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn manual_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(BufWriter::new(file));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, bytes) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(*bytes).unwrap();
        }
        let _ = zip
            .finish()
            .map_err(|e| e.to_string())
            .unwrap()
            .into_inner()
            .map_err(|e| e.to_string())
            .unwrap();
    }

    #[test]
    fn create_archive_zips_the_world_and_skips_locks_and_backups() {
        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"level-data").unwrap();
        fs::create_dir_all(root.join("region")).unwrap();
        fs::write(root.join("region/r.0.0.mca"), b"region-data").unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data/raids.dat"), b"raids-data").unwrap();
        fs::write(root.join("session.lock"), b"lock").unwrap();
        fs::write(root.join("temp.zip.part"), b"partial").unwrap();
        fs::create_dir_all(root.join("backups/restores/old")).unwrap();
        fs::write(root.join("backups/old.zip"), b"old backup").unwrap();

        let bytes = create_archive(root, "snap").unwrap();
        assert!(bytes > 0);
        let final_path = backups_dir(root).join("snap.zip");
        assert!(final_path.is_file());
        assert!(!backups_dir(root).join("snap.zip.part").exists());
        assert_eq!(fs::metadata(&final_path).unwrap().len(), bytes);

        let mut archive = ZipArchive::new(File::open(&final_path).unwrap()).unwrap();
        let mut names = Vec::new();
        for index in 0..archive.len() {
            let entry = archive.by_index(index).unwrap();
            names.push(entry.name().unwrap().into_owned());
        }
        assert!(names.iter().any(|name| name == "level.dat"));
        assert!(names.iter().any(|name| name == "region/r.0.0.mca"));
        assert!(names.iter().any(|name| name == "data/raids.dat"));
        assert!(!names.iter().any(|name| name == "session.lock"));
        assert!(
            !names
                .iter()
                .any(|name| name == "backups" || name.starts_with("backups/"))
        );
        assert!(!names.iter().any(|name| name.ends_with(".zip.part")));

        let mut level = archive.by_name("level.dat").unwrap();
        let mut text = String::new();
        level.read_to_string(&mut text).unwrap();
        assert_eq!(text, "level-data");
    }

    #[cfg(unix)]
    #[test]
    fn create_archive_refuses_symbolic_links() {
        use std::os::unix::fs::symlink;

        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"level").unwrap();
        symlink("level.dat", root.join("link")).unwrap();

        let err = create_archive(root, "snap").unwrap_err();
        assert!(err.contains("symbolic link"), "{err}");
        assert!(err.contains("link"), "{err}");
        let backups = backups_dir(root);
        assert!(!backups.join("snap.zip").exists());
        assert!(!backups.join("snap.zip.part").exists());
        let leftovers: Vec<_> = fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .filter(|name| name.to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn safe_archive_path_rejects_escapes_and_windows_prefixes() {
        assert_eq!(
            safe_archive_path("region/r.0.0.mca").unwrap(),
            PathBuf::from("region").join("r.0.0.mca")
        );
        assert_eq!(
            safe_archive_path("./level.dat").unwrap(),
            PathBuf::from("level.dat")
        );
        assert_eq!(
            safe_archive_path("region/").unwrap(),
            PathBuf::from("region")
        );
        for bad in [
            "",
            "/etc/passwd",
            "a\\b",
            "../evil.txt",
            "region/../../evil.txt",
            "region/../level.dat",
            "C:/Windows/system32",
            "C:evil",
            "a/c:evil",
            ".",
            "./",
        ] {
            assert!(safe_archive_path(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn restore_archive_extracts_into_restores_and_leaves_the_world_alone() {
        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"version-1").unwrap();
        fs::create_dir_all(root.join("region")).unwrap();
        fs::write(root.join("region/r.0.0.mca"), b"region-1").unwrap();
        create_archive(root, "snap").unwrap();

        fs::write(root.join("level.dat"), b"version-2").unwrap();
        fs::write(root.join("marker.txt"), b"live-only").unwrap();
        let dest = restore_archive(root, "snap").unwrap();
        assert_eq!(dest, backups_dir(root).join("restores").join("snap"));
        assert_eq!(fs::read(dest.join("level.dat")).unwrap(), b"version-1");
        assert_eq!(
            fs::read(dest.join("region/r.0.0.mca")).unwrap(),
            b"region-1"
        );
        assert!(!dest.join("marker.txt").exists());
        assert_eq!(fs::read(root.join("level.dat")).unwrap(), b"version-2");
        assert_eq!(fs::read(root.join("marker.txt")).unwrap(), b"live-only");

        fs::write(dest.join("stale.txt"), b"stale").unwrap();
        let dest = restore_archive(root, "snap").unwrap();
        assert!(!dest.join("stale.txt").exists());
        assert_eq!(fs::read(dest.join("level.dat")).unwrap(), b"version-1");
    }

    #[test]
    fn restore_archive_rejects_bad_archives() {
        let world = TempWorld::new();
        let root = world.path();
        let backups = backups_dir(root);
        fs::create_dir_all(&backups).unwrap();

        manual_zip(&backups.join("no-level.zip"), &[("a.txt", &b"data"[..])]);
        let err = restore_archive(root, "no-level").unwrap_err();
        assert_eq!(err, "backup has no level.dat");
        assert!(!backups.join("restores/no-level").exists());

        manual_zip(
            &backups.join("traversal.zip"),
            &[("level.dat", &b"level"[..]), ("../evil.txt", &b"evil"[..])],
        );
        let err = restore_archive(root, "traversal").unwrap_err();
        assert!(err.contains("unsafe path"), "{err}");
        assert!(!backups.join("restores/evil.txt").exists());
        assert!(!root.join("evil.txt").exists());
        assert!(!backups.join("restores/traversal").exists());

        assert!(restore_archive(root, "missing").is_err());
    }

    #[test]
    fn list_entries_parses_and_sorts_finished_snapshots() {
        let world = TempWorld::new();
        assert!(list_entries(world.path()).is_empty());
        let backups = backups_dir(world.path());
        fs::create_dir_all(backups.join("restores")).unwrap();
        fs::write(
            backups.join("2026-12-23_08-00-00-before-update.zip"),
            b"old",
        )
        .unwrap();
        fs::write(backups.join("2026-12-24_12-30-05.zip"), b"manual").unwrap();
        fs::write(backups.join("2026-12-24_12-30-05-auto.zip"), b"auto").unwrap();
        fs::write(backups.join("notes.txt"), b"note").unwrap();
        fs::write(backups.join("2026-12-25_00-00-00.zip.part"), b"part").unwrap();

        let entries = list_entries(world.path());
        let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "2026-12-24_12-30-05-auto",
                "2026-12-24_12-30-05",
                "2026-12-23_08-00-00-before-update",
            ]
        );
        assert!(entries[0].auto);
        assert!(!entries[1].auto);
        assert_eq!(entries[0].bytes, 4);
        assert_eq!(entries[1].bytes, 6);
        assert_eq!(entries[2].bytes, 3);
    }

    #[test]
    fn prune_archives_removes_old_automatic_snapshots_only() {
        let world = TempWorld::new();
        let backups = backups_dir(world.path());
        fs::create_dir_all(&backups).unwrap();
        for name in [
            "2026-12-24_11-00-00-auto.zip",
            "2026-12-24_11-30-00-auto.zip",
            "2026-12-24_12-00-00-auto.zip",
            "2026-12-24_12-30-00-auto.zip",
            "2026-12-24_13-00-00.zip",
            "2026-12-24_13-00-00-golden.zip",
        ] {
            fs::write(backups.join(name), b"backup").unwrap();
        }
        assert_eq!(
            prune_archives(world.path(), 2),
            [
                "2026-12-24_11-00-00-auto".to_owned(),
                "2026-12-24_11-30-00-auto".to_owned(),
            ]
        );
        assert!(!backups.join("2026-12-24_11-00-00-auto.zip").exists());
        assert!(!backups.join("2026-12-24_11-30-00-auto.zip").exists());
        assert!(backups.join("2026-12-24_12-00-00-auto.zip").exists());
        assert!(backups.join("2026-12-24_12-30-00-auto.zip").exists());
        assert!(backups.join("2026-12-24_13-00-00.zip").exists());
        assert!(backups.join("2026-12-24_13-00-00-golden.zip").exists());

        assert_eq!(
            prune_archives(world.path(), 0),
            [
                "2026-12-24_12-00-00-auto".to_owned(),
                "2026-12-24_12-30-00-auto".to_owned(),
            ]
        );
        let left: Vec<String> = list_entries(world.path())
            .into_iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(left, ["2026-12-24_13-00-00-golden", "2026-12-24_13-00-00"]);
    }

    #[test]
    fn remember_created_snapshot_ignores_a_snapshot_pruning_removed() {
        let mut last = None;
        remember_created_snapshot(&mut last, "snap", &[]);
        assert_eq!(last.as_deref(), Some("snap"));

        remember_created_snapshot(&mut last, "snap", &["other".to_owned()]);
        assert_eq!(last.as_deref(), Some("snap"));

        let mut last = Some("old".to_owned());
        remember_created_snapshot(&mut last, "snap", &["old".to_owned()]);
        assert_eq!(last.as_deref(), Some("snap"));

        remember_created_snapshot(&mut last, "snap", &["snap".to_owned()]);
        assert_eq!(last, None);
    }

    #[test]
    fn make_sync_names_an_archive_found_by_select() {
        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"level").unwrap();
        let id = make_sync(root, None).unwrap();
        let entries = list_entries(root);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, id);
        assert_eq!(pure::select(&entries, &id).unwrap().id, id);
        assert!(backups_dir(root).join(format!("{id}.zip")).is_file());

        let auto = make_sync(root, Some("auto")).unwrap();
        assert!(auto.ends_with("-auto"));
        let entries = list_entries(root);
        assert_eq!(entries.len(), 2);
        assert_eq!(pure::select(&entries, "auto").unwrap().id, auto);
        assert!(pure::select(&entries, &auto).unwrap().auto);

        assert!(make_sync(root, Some("bad name")).is_err());
        assert_eq!(list_entries(root).len(), 2);
    }

    #[test]
    fn apply_restore_swaps_world_and_preserves_backups_and_configs() {
        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"v1").unwrap();
        fs::create_dir_all(root.join("region")).unwrap();
        fs::write(root.join("region/r.0.0.mca"), b"r1").unwrap();
        fs::write(root.join("fastback.conf"), b"conf").unwrap();
        fs::create_dir_all(root.join("backups")).unwrap();
        fs::write(root.join("backups/old.zip"), b"old backup").unwrap();
        fs::write(root.join("session.lock"), b"lock").unwrap();
        let id = make_sync(root, None).unwrap();

        fs::write(root.join("level.dat"), b"v2").unwrap();
        fs::write(root.join("region/r.0.0.mca"), b"r2").unwrap();
        fs::write(root.join("live_only.txt"), b"live").unwrap();
        let staging = restore_archive(root, &id).unwrap();
        assert_eq!(fs::read(staging.join("level.dat")).unwrap(), b"v1");
        assert!(!staging.join("session.lock").exists());

        let replaced = apply_restore(&RestoreRequest {
            id: id.clone(),
            world_dir: root.to_path_buf(),
            staging: staging.clone(),
            replaced_name: "replaced-test".to_owned(),
        })
        .unwrap();

        assert_eq!(replaced, backups_dir(root).join("replaced-test"));
        assert_eq!(fs::read(root.join("level.dat")).unwrap(), b"v1");
        assert_eq!(fs::read(root.join("region/r.0.0.mca")).unwrap(), b"r1");
        assert!(!root.join("live_only.txt").exists());
        assert_eq!(
            fs::read(root.join("backups/old.zip")).unwrap(),
            b"old backup"
        );
        assert_eq!(fs::read(root.join("fastback.conf")).unwrap(), b"conf");
        assert_eq!(fs::read(root.join("session.lock")).unwrap(), b"lock");
        assert_eq!(fs::read(replaced.join("level.dat")).unwrap(), b"v2");
        assert_eq!(fs::read(replaced.join("region/r.0.0.mca")).unwrap(), b"r2");
        assert_eq!(fs::read(replaced.join("live_only.txt")).unwrap(), b"live");
        assert!(!replaced.join("fastback.conf").exists());
        assert!(!replaced.join("backups").exists());
        assert!(!replaced.join("session.lock").exists());
        assert!(!staging.exists());
    }

    #[test]
    fn apply_restore_rejects_bad_staging_without_touching_world() {
        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"live").unwrap();
        fs::create_dir_all(root.join("region")).unwrap();
        fs::write(root.join("region/r.0.0.mca"), b"live-region").unwrap();
        let check_world = || {
            assert_eq!(fs::read(root.join("level.dat")).unwrap(), b"live");
            assert_eq!(
                fs::read(root.join("region/r.0.0.mca")).unwrap(),
                b"live-region"
            );
            assert!(!backups_dir(root).join("replaced-test").exists());
        };
        let request = |staging: PathBuf| RestoreRequest {
            id: "bad".to_owned(),
            world_dir: root.to_path_buf(),
            staging,
            replaced_name: "replaced-test".to_owned(),
        };

        let missing = backups_dir(root).join("restores/missing");
        let err = apply_restore(&request(missing)).unwrap_err();
        assert!(err.contains("staging"), "{err}");
        check_world();

        let empty = backups_dir(root).join("restores/empty");
        fs::create_dir_all(&empty).unwrap();
        let err = apply_restore(&request(empty.clone())).unwrap_err();
        assert!(err.contains("level.dat"), "{err}");
        check_world();
        assert!(empty.is_dir());

        let no_level = backups_dir(root).join("restores/no-level");
        fs::create_dir_all(no_level.join("region")).unwrap();
        fs::write(no_level.join("region/r.0.0.mca"), b"staged").unwrap();
        let err = apply_restore(&request(no_level.clone())).unwrap_err();
        assert!(err.contains("level.dat"), "{err}");
        check_world();
        assert!(no_level.is_dir());
    }

    #[test]
    fn validate_staged_restore_rejects_bad_staging() {
        let world = TempWorld::new();
        let root = world.path();

        let good = backups_dir(root).join("restores/good");
        fs::create_dir_all(good.join("region")).unwrap();
        fs::write(good.join("level.dat"), b"level").unwrap();
        fs::write(good.join("region/r.0.0.mca"), b"region").unwrap();
        assert_eq!(validate_staged_restore(&good), Ok(()));

        let no_level = backups_dir(root).join("restores/no-level");
        fs::create_dir_all(no_level.join("region")).unwrap();
        fs::write(no_level.join("region/r.0.0.mca"), b"region").unwrap();
        let err = validate_staged_restore(&no_level).unwrap_err();
        assert!(err.contains("level.dat"), "{err}");

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let linked = backups_dir(root).join("restores/linked");
            fs::create_dir_all(&linked).unwrap();
            fs::write(linked.join("level.dat"), b"level").unwrap();
            symlink("level.dat", linked.join("link")).unwrap();
            let err = validate_staged_restore(&linked).unwrap_err();
            assert!(err.contains("symbolic link"), "{err}");

            let bad_name = backups_dir(root).join("restores/bad-name");
            fs::create_dir_all(&bad_name).unwrap();
            fs::write(bad_name.join("level.dat"), b"level").unwrap();
            fs::write(bad_name.join("a\\b"), b"evil").unwrap();
            let err = validate_staged_restore(&bad_name).unwrap_err();
            assert!(err.contains("unsafe path"), "{err}");
        }
    }

    #[test]
    fn apply_restore_uses_a_unique_replaced_folder_name() {
        let world = TempWorld::new();
        let root = world.path();
        fs::write(root.join("level.dat"), b"v1").unwrap();
        let id = make_sync(root, None).unwrap();
        fs::write(root.join("level.dat"), b"v2").unwrap();
        let backups = backups_dir(root);
        fs::create_dir_all(backups.join("replaced-test")).unwrap();
        fs::write(backups.join("replaced-test/keep.txt"), b"keep").unwrap();
        fs::create_dir_all(backups.join("replaced-test-2")).unwrap();

        let staging = restore_archive(root, &id).unwrap();
        let replaced = apply_restore(&RestoreRequest {
            id,
            world_dir: root.to_path_buf(),
            staging,
            replaced_name: "replaced-test".to_owned(),
        })
        .unwrap();
        assert_eq!(replaced, backups.join("replaced-test-3"));
        assert_eq!(fs::read(root.join("level.dat")).unwrap(), b"v1");
        assert_eq!(fs::read(replaced.join("level.dat")).unwrap(), b"v2");
        assert_eq!(
            fs::read(backups.join("replaced-test/keep.txt")).unwrap(),
            b"keep"
        );
        assert!(backups.join("replaced-test-2").is_dir());
    }

    #[test]
    fn supervisor_interval_disables_periodic_snapshots() {
        assert_eq!(supervisor_interval(21_600, false), 21_600);
        assert_eq!(supervisor_interval(21_600, true), 0);
        assert_eq!(supervisor_interval(0, false), 0);
        assert_eq!(supervisor_interval(0, true), 0);
        let offline = Schedule::new(0, supervisor_interval(21_600, true) * 20);
        assert!(!offline.due(0));
        assert!(!offline.due(u64::MAX));
        let schedule = Schedule::new(0, 0);
        assert!(!schedule.due(0));
        assert!(!schedule.due(u64::MAX));
    }

    #[test]
    fn move_path_falls_back_to_copy_when_rename_fails() {
        let world = TempWorld::new();
        let src = world.path().join("src");
        fs::create_dir_all(src.join("region")).unwrap();
        fs::write(src.join("level.dat"), b"level").unwrap();
        fs::write(src.join("region/r.0.0.mca"), b"region").unwrap();
        let dst = world.path().join("nested/dir/dst");
        let mut renames = 0;
        move_path_with(&src, &dst, |_, _| {
            renames += 1;
            Err(io::Error::other("simulated cross-device rename failure"))
        })
        .unwrap();
        assert_eq!(renames, 1);
        assert!(!src.exists());
        assert_eq!(fs::read(dst.join("level.dat")).unwrap(), b"level");
        assert_eq!(fs::read(dst.join("region/r.0.0.mca")).unwrap(), b"region");
    }

    #[test]
    fn move_path_uses_rename_when_it_works() {
        let world = TempWorld::new();
        let src = world.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("level.dat"), b"level").unwrap();
        let dst = world.path().join("dst");
        let mut renames = 0;
        move_path_with(&src, &dst, |src, dst| {
            renames += 1;
            fs::rename(src, dst)
        })
        .unwrap();
        assert_eq!(renames, 1);
        assert!(!src.exists());
        assert_eq!(fs::read(dst.join("level.dat")).unwrap(), b"level");
    }

    #[test]
    fn move_path_rejects_existing_destinations_and_bad_sources() {
        let world = TempWorld::new();
        let src = world.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("level.dat"), b"source").unwrap();
        let dst = world.path().join("dst");
        fs::write(&dst, b"keep").unwrap();
        let err =
            move_path_with(&src, &dst, |_, _| Err(io::Error::other("rename failed"))).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert!(err.contains("rename:"), "{err}");
        assert!(err.contains("copy:"), "{err}");
        assert_eq!(fs::read(&dst).unwrap(), b"keep");
        assert!(src.join("level.dat").is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = world.path().join("link");
            symlink("src/level.dat", &link).unwrap();
            let linked_dst = world.path().join("linked-dst");
            let err = move_path_with(&link, &linked_dst, |_, _| {
                Err(io::Error::other("rename failed"))
            })
            .unwrap_err();
            assert!(err.contains("symbolic link"), "{err}");
            assert!(err.contains("rename:"), "{err}");
            assert!(err.contains("copy:"), "{err}");
            assert!(!linked_dst.exists());
            assert!(fs::symlink_metadata(&link).is_ok());
        }
    }

    #[test]
    fn rollback_restore_moves_entries_back_and_reports_failures() {
        let world = TempWorld::new();
        let root = world.path();
        let replaced = root.join("replaced");
        fs::create_dir_all(replaced.join("region")).unwrap();
        fs::write(replaced.join("level.dat"), b"old-level").unwrap();
        fs::write(replaced.join("region/r.0.0.mca"), b"old-region").unwrap();
        fs::create_dir_all(root.join("new")).unwrap();
        fs::write(root.join("staged.txt"), b"new").unwrap();

        let created = vec![OsString::from("new"), OsString::from("staged.txt")];
        let moved = vec![OsString::from("level.dat"), OsString::from("region")];
        let errors = rollback_restore(root, &replaced, &created, &moved);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!root.join("new").exists());
        assert!(!root.join("staged.txt").exists());
        assert_eq!(fs::read(root.join("level.dat")).unwrap(), b"old-level");
        assert_eq!(
            fs::read(root.join("region/r.0.0.mca")).unwrap(),
            b"old-region"
        );
        assert!(!replaced.exists());

        // A missing entry cannot be put back: the replaced folder is kept and the failure named.
        let world = TempWorld::new();
        let root = world.path();
        let replaced = root.join("replaced");
        fs::create_dir_all(&replaced).unwrap();
        fs::write(replaced.join("present.txt"), b"old").unwrap();
        fs::write(root.join("staged.txt"), b"new").unwrap();
        let created = vec![OsString::from("staged.txt")];
        let moved = vec![OsString::from("missing.txt"), OsString::from("present.txt")];
        let errors = rollback_restore(root, &replaced, &created, &moved);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("missing.txt"), "{errors:?}");
        assert!(!root.join("staged.txt").exists());
        assert_eq!(fs::read(root.join("present.txt")).unwrap(), b"old");
        assert!(replaced.is_dir());
        assert!(!replaced.join("present.txt").exists());
        let text = rollback_error("swapping the world failed".to_owned(), errors, &replaced);
        assert!(text.contains("rollback incomplete"), "{text}");
        assert!(text.contains("missing.txt"), "{text}");
        assert!(text.contains(&replaced.display().to_string()), "{text}");
    }

    #[test]
    fn the_backup_lock_is_shared_and_freed() {
        assert_eq!(lock_dir_from(None), None);
        assert_eq!(lock_dir_from(Some(OsString::new())), None);
        let root = OsString::from("server-root");
        assert_eq!(
            lock_dir_from(Some(root.clone())),
            Some(PathBuf::from(&root).join(".horizon"))
        );
        assert_eq!(
            lock_path_in(&PathBuf::from(&root).join(".horizon")),
            PathBuf::from(&root).join(".horizon").join("backup.lock")
        );

        let world = TempWorld::new();
        let dir = world.path().join(".horizon");
        let path = lock_path_in(&dir);
        try_lock_path(&path).unwrap();
        assert!(path.is_file());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("pid="), "{text}");
        assert!(text.contains("time="), "{text}");
        assert_eq!(try_lock_path(&path).unwrap_err(), LOCK_CONFLICT);

        hold_restore_lock(path.clone());
        release_restore_lock();
        assert!(!path.exists());
        release_restore_lock();
        try_lock_path(&path).unwrap();
        unlock_path(&path);
        assert!(!path.exists());
        unlock_path(&path);
    }

    #[test]
    fn manual_create_is_refused_while_a_backup_runs() {
        let world = TempWorld::new();
        let mut fb = Fastback {
            config: Config::default(),
            world_dir: world.path().to_path_buf(),
            schedule: Schedule::new(0, 0),
            ticks: 0,
            busy: false,
            worker: None,
            done: None,
            paused_autosave: None,
            last_snapshot: None,
        };
        assert_eq!(create_blocked(&fb), None);
        fb.busy = true;
        assert_eq!(create_blocked(&fb), Some("a backup is already running"));
    }

    #[test]
    fn automatic_snapshot_is_not_started_while_a_restore_is_pending() {
        // 30 s = 600 ticks at 20 TPS; due at tick 600.
        let schedule = Schedule::new(0, 600);
        assert!(!auto_snapshot_due(false, 600, &schedule, 599, false));
        assert!(auto_snapshot_due(false, 600, &schedule, 600, false));
        assert!(auto_snapshot_due(false, 600, &schedule, 601, false));
        // A restore command ran earlier in the same tick's prelude: no snapshot may start.
        assert!(!auto_snapshot_due(false, 600, &schedule, 600, true));
        assert!(!auto_snapshot_due(false, 600, &schedule, 601, true));
        // Busy and interval 0 never start one either.
        assert!(!auto_snapshot_due(true, 600, &schedule, 600, false));
        let off = Schedule::new(0, 0);
        assert!(!auto_snapshot_due(false, 0, &off, u64::MAX, false));
    }
}
