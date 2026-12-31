//! In-memory save files (`[engine] files_in_ram`): the `.dat` cache keeps
//! its disk behavior when off and serves cached reads and write-through
//! writes when on; RegionFile round-trips on and off.
use horizon_core::position::ChunkPos;
use horizon_world::{
    compression::Compression,
    ram_files,
    region::{ChunkRecord, RegionFile},
};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

/// The RAM switch is process-wide: run these tests one at a time.
static SERIAL: Mutex<()> = Mutex::new(());
static NEXT: AtomicU32 = AtomicU32::new(0);

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "horizon-world-ram-files-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        ram_files::set_enabled(false);
    }
}

#[test]
fn dat_cache_serves_reads_until_disabled() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _reset = Reset;
    let root = scratch("dat");
    let path = root.join("level.dat");
    let other = root.join("level.dat_old");
    fs::write(&path, b"disk").unwrap();

    // Off: every read is the disk's.
    ram_files::set_enabled(false);
    assert_eq!(&*ram_files::read(&path).unwrap(), b"disk");
    ram_files::write(&path, b"written").unwrap();
    assert_eq!(&*ram_files::read(&path).unwrap(), b"written");

    // On: first read caches; a change made behind the cache's back is not
    // seen until a write/rename updates it, and writes go to disk at once.
    ram_files::set_enabled(true);
    assert_eq!(&*ram_files::read(&path).unwrap(), b"written");
    fs::write(&path, b"behind").unwrap();
    assert_eq!(&*ram_files::read(&path).unwrap(), b"written");
    ram_files::write(&path, b"next").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"next");
    assert_eq!(&*ram_files::read(&path).unwrap(), b"next");

    // rename moves cached bytes to the destination.
    ram_files::rename(&path, &other).unwrap();
    assert!(!path.exists());
    assert_eq!(&*ram_files::read(&other).unwrap(), b"next");
    assert_eq!(fs::read(&other).unwrap(), b"next");

    // remove_file drops the cached copy; reading again fails from disk.
    ram_files::remove_file(&other).unwrap();
    assert!(ram_files::read(&other).is_err());

    // Off again sees a disk write done while on.
    ram_files::set_enabled(true);
    fs::write(&path, b"again").unwrap();
    ram_files::write(&path, b"cached").unwrap();
    ram_files::set_enabled(false);
    fs::write(&path, b"replaced on disk").unwrap();
    assert_eq!(&*ram_files::read(&path).unwrap(), b"replaced on disk");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn region_file_round_trip_with_ram_on_and_off() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _reset = Reset;
    let root = scratch("region");
    let path = root.join("r.0.0.mca");
    let record = |byte: u8| ChunkRecord {
        compression: Compression::None,
        compressed: vec![byte; 100],
        timestamp: 42,
    };
    let pos = ChunkPos::new(1, 2);
    let other = ChunkPos::new(5, 6);

    // Off: plain disk behavior.
    ram_files::set_enabled(false);
    let mut region = RegionFile::open_writable(&path, true).unwrap();
    region.write(pos, &record(7)).unwrap();
    region.sync().unwrap();
    assert_eq!(region.read(pos).unwrap().unwrap().compressed, vec![7; 100]);
    drop(region);
    let mut reader = RegionFile::open(&path).unwrap();
    assert_eq!(reader.read(pos).unwrap().unwrap().compressed, vec![7; 100]);
    drop(reader);

    // On: loads the existing region into memory, writes update memory and
    // write through to disk, and a fresh handle sees the same contents.
    ram_files::set_enabled(true);
    let mut region = RegionFile::open_writable(&path, false).unwrap();
    assert_eq!(region.read(pos).unwrap().unwrap().compressed, vec![7; 100]);
    region.write(other, &record(9)).unwrap();
    assert_eq!(region.read(pos).unwrap().unwrap().compressed, vec![7; 100]);
    assert_eq!(region.read(other).unwrap().unwrap().compressed, vec![9; 100]);
    region.clear(pos, 99).unwrap();
    assert!(region.read(pos).unwrap().is_none());
    region.sync().unwrap();
    drop(region);

    // A new RAM handle reads the updated region.
    let mut reopened = RegionFile::open(&path).unwrap();
    assert!(reopened.read(pos).unwrap().is_none());
    assert_eq!(reopened.read(other).unwrap().unwrap().compressed, vec![9; 100]);
    drop(reopened);

    // Off: the changes were written through to disk.
    ram_files::set_enabled(false);
    let mut disk = RegionFile::open(&path).unwrap();
    assert!(disk.read(pos).unwrap().is_none());
    assert_eq!(disk.read(other).unwrap().unwrap().compressed, vec![9; 100]);

    let _ = fs::remove_dir_all(&root);
}
