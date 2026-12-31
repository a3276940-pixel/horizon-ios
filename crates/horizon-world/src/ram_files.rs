//! Optional in-memory storage for the world's save files (`server.toml`'s
//! `[engine] files_in_ram`, passed to the game as `--files-in-ram` or
//! `HORIZON_FILES_IN_RAM=1`).
//!
//! When enabled, world `.dat` and `.json` save files (level.dat, playerdata,
//! data/, stats/, advancements/) are read once into a process-wide cache and
//! served from memory after that; writes still go to disk at once and update
//! the cached copy. Region `.mca` files keep their own in-memory copy per
//! open handle in [`crate::region::RegionFile`]. When disabled (the default)
//! every operation is the plain disk call it replaced.
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Once, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static ENV_READ: Once = Once::new();
static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<[u8]>>>> = OnceLock::new();

fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn env_truthy(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| truthy(&value))
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Arc<[u8]>>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_cache() -> std::sync::MutexGuard<'static, HashMap<PathBuf, Arc<[u8]>>> {
    cache().lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether save files are kept in RAM. The environment variable is read once;
/// [`set_enabled`] (the game's `--files-in-ram`) overrides it.
pub fn enabled() -> bool {
    ENV_READ.call_once(|| {
        if env_truthy("HORIZON_FILES_IN_RAM") {
            ENABLED.store(true, Ordering::Release);
        }
    });
    ENABLED.load(Ordering::Acquire)
}

/// Turns the cache on or off. Turning it off drops every cached file.
pub fn set_enabled(enabled: bool) {
    ENV_READ.call_once(|| {});
    ENABLED.store(enabled, Ordering::Release);
    if !enabled {
        clear();
    }
}

/// Drops every cached file (for example between worlds or in tests).
pub fn clear() {
    lock_cache().clear();
}

/// The cache key of a path: absolute, so a relative and absolute spelling of
/// the same world file share one entry.
fn key(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Reads a file, serving it from the cache when it was read or written before
/// while RAM mode is on. Errors (including `NotFound`) are the disk call's.
pub fn read(path: &Path) -> io::Result<Arc<[u8]>> {
    if !enabled() {
        return Ok(Arc::from(fs::read(path)?));
    }
    let key = key(path);
    if let Some(bytes) = lock_cache().get(&key) {
        return Ok(bytes.clone());
    }
    let bytes: Arc<[u8]> = Arc::from(fs::read(path)?);
    lock_cache().insert(key, bytes.clone());
    Ok(bytes)
}

/// [`read`] as text.
pub fn read_string(path: &Path) -> io::Result<String> {
    let bytes = read(path)?;
    std::str::from_utf8(&bytes)
        .map(str::to_owned)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// A cached file's bytes, without touching the disk on a miss.
pub fn cached(path: &Path) -> Option<Arc<[u8]>> {
    if !enabled() {
        return None;
    }
    lock_cache().get(&key(path)).cloned()
}

/// Puts `bytes` in the cache (only while RAM mode is on), after the caller
/// wrote them to disk.
pub fn remember(path: &Path, bytes: &[u8]) {
    if !enabled() {
        return;
    }
    lock_cache().insert(key(path), Arc::from(bytes));
}

/// `fs::write`, updating the cache when RAM mode is on.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)?;
    remember(path, bytes);
    Ok(())
}

/// `fs::remove_file`, forgetting the cached copy when the file is gone.
pub fn remove_file(path: &Path) -> io::Result<()> {
    let result = fs::remove_file(path);
    if result.is_ok()
        || result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        forget(path);
    }
    result
}

/// `fs::rename`, moving the cached bytes along when RAM mode is on so a
/// fallback to `.dat_old` sees the same contents the disk has.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)?;
    if enabled() {
        let (from_key, to_key) = (key(from), key(to));
        let mut cache = lock_cache();
        let moved = cache.remove(&from_key);
        cache.remove(&to_key);
        if let Some(bytes) = moved {
            cache.insert(to_key, bytes);
        }
    }
    Ok(())
}

/// How many attempts [`run_with_retries`] makes before giving up, as
/// `Util.safeMoveFile` and `Util.safeReplaceOrMoveFile` pass to
/// `Util.runWithRetries` for Windows file locks.
const RETRY_ATTEMPTS: usize = 10;

/// `Util.executeInSequence`: runs `steps` in order and stops at the first
/// failure, whose error is returned.
pub fn execute_in_sequence(steps: &mut [&mut dyn FnMut() -> io::Result<()>]) -> io::Result<()> {
    for step in steps {
        step()?;
    }
    Ok(())
}

/// `Util.runWithRetries`: runs `steps` in order as one operation, retrying the
/// whole sequence up to 10 attempts in all and logging each failure; returns
/// the last error once every attempt has failed.
pub fn run_with_retries(
    what: &str,
    steps: &mut [&mut dyn FnMut() -> io::Result<()>],
) -> io::Result<()> {
    let mut last = None;
    for attempt in 1..=RETRY_ATTEMPTS {
        match execute_in_sequence(&mut *steps) {
            Ok(()) => return Ok(()),
            Err(error) => {
                log::warn!(
                    "Failed to {}, retrying {}/{}",
                    what,
                    attempt,
                    RETRY_ATTEMPTS
                );
                last = Some(error);
            }
        }
    }
    log::warn!("Failed to {}, aborting", what);
    Err(last.unwrap_or_else(|| io::Error::other("no attempts")))
}

/// Forgets a cached file, so the next read comes from disk.
pub fn forget(path: &Path) {
    if !enabled() {
        return;
    }
    lock_cache().remove(&key(path));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_and_absolute_path_share_the_cache_key() {
        let relative = Path::new("horizon-ram-files-key-test.dat");
        assert_eq!(key(relative), key(&std::path::absolute(relative).unwrap()));
    }

    #[test]
    fn environment_flags_are_read_as_booleans() {
        for value in ["1", "true", "TRUE", " yes ", "On"] {
            assert!(truthy(value), "{value:?}");
        }
        for value in ["", "0", "false", "off", "no", "2"] {
            assert!(!truthy(value), "{value:?}");
        }
    }

    #[test]
    fn execute_in_sequence_runs_steps_in_order_and_stops_at_a_failure() {
        let order = std::cell::RefCell::new(Vec::new());
        let mut first = || -> io::Result<()> {
            order.borrow_mut().push(1);
            Ok(())
        };
        let mut second = || -> io::Result<()> {
            order.borrow_mut().push(2);
            Err(io::Error::other("second step failed"))
        };
        let mut third = || -> io::Result<()> {
            order.borrow_mut().push(3);
            Ok(())
        };
        let mut steps: [&mut dyn FnMut() -> io::Result<()>; 3] =
            [&mut first, &mut second, &mut third];
        let error = execute_in_sequence(&mut steps).unwrap_err();
        assert_eq!(error.to_string(), "second step failed");
        assert_eq!(order.borrow().clone(), vec![1, 2]);
    }

    #[test]
    fn run_with_retries_retries_until_every_step_succeeds() {
        let attempts = std::cell::Cell::new(0);
        let order = std::cell::RefCell::new(Vec::new());
        let mut first = || -> io::Result<()> {
            order.borrow_mut().push(1);
            Ok(())
        };
        let mut second = || -> io::Result<()> {
            order.borrow_mut().push(2);
            attempts.set(attempts.get() + 1);
            if attempts.get() < 3 {
                Err(io::Error::other("file locked"))
            } else {
                Ok(())
            }
        };
        let mut steps: [&mut dyn FnMut() -> io::Result<()>; 2] = [&mut first, &mut second];
        run_with_retries("move a to b", &mut steps).unwrap();
        assert_eq!(attempts.get(), 3);
        assert_eq!(order.borrow().clone(), vec![1, 2, 1, 2, 1, 2]);
    }

    #[test]
    fn run_with_retries_gives_up_after_ten_attempts() {
        let attempts = std::cell::Cell::new(0);
        let mut always_fails = || -> io::Result<()> {
            attempts.set(attempts.get() + 1);
            Err(io::Error::other("file locked"))
        };
        let mut steps: [&mut dyn FnMut() -> io::Result<()>; 1] = [&mut always_fails];
        let error = run_with_retries("move a to b", &mut steps).unwrap_err();
        assert_eq!(attempts.get(), 10);
        assert_eq!(error.to_string(), "file locked");
    }
}
