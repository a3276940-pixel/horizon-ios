//! World save files (`[engine] files_in_ram`): level.dat, playerdata, saved
//! data and ServerLevel data files round-trip with RAM mode off and on, and
//! on serves its cached copy and writes through to disk.
extern crate horizon_client_lib as horizon_client;

use horizon_client::save::{self, LevelShape, SavedFile};
use horizon_world::{nbt::Tag, ram_files};
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "horizon-client-ram-files-{name}-{}-{}",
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

fn tag(name: &str) -> Tag {
    Tag::compound([("name", Tag::String(name.into()))])
}

#[test]
fn world_save_files_round_trip_with_ram_on_and_off() {
    let _reset = Reset;
    let root = scratch("roundtrip");
    let world = root.join("world");
    fs::create_dir_all(&world).unwrap();
    let level = world.join("level.dat");
    let player = world.join("playerdata/00000000-0000-0000-0000-000000000001.dat");

    for ram in [false, true] {
        ram_files::set_enabled(ram);
        save::write_dat(&level, tag(&format!("level-{ram}"))).unwrap();
        assert_eq!(
            save::read_dat(&level).unwrap(),
            tag(&format!("level-{ram}"))
        );
        save::write_dat(&player, tag("player")).unwrap();
        assert_eq!(save::read_dat(&player).unwrap(), tag("player"));
        save::write_saved(&world, SavedFile::Scoreboard, tag("board")).unwrap();
        assert_eq!(
            save::read_saved(&world, SavedFile::Scoreboard).unwrap(),
            tag("board")
        );

        let save = save::SaveDir::new(world.clone(), LevelShape::OVERWORLD);
        let mut forced = HashSet::new();
        forced.insert((3, -4));
        save.save_forced_chunks(&forced).unwrap();
        drop(save);
        let reopened = save::SaveDir::new(world.clone(), LevelShape::OVERWORLD);
        assert_eq!(reopened.load_forced_chunks(), forced);
    }

    // On: reads come from the cached copy; disk-only edits are invisible
    // until a write updates both disk and cache.
    ram_files::set_enabled(true);
    let cached = save::read_dat(&level).unwrap();
    fs::write(&level, b"not nbt").unwrap();
    assert_eq!(save::read_dat(&level).unwrap(), cached);
    save::write_dat(&level, tag("written")).unwrap();
    assert_eq!(save::read_dat(&level).unwrap(), tag("written"));
    assert_ne!(fs::read(&level).unwrap(), b"not nbt");

    // write_dat renames the previous level.dat to level.dat_old; its cached
    // copy moves with the rename so the fallback reads the old data.
    save::write_dat(&level, tag("second")).unwrap();
    assert_eq!(save::read_dat(&level).unwrap(), tag("second"));
    assert_eq!(save::read_dat(&world.join("level.dat_old")).unwrap(), tag("written"));

    // Off reads the disk again.
    ram_files::set_enabled(false);
    assert_eq!(save::read_dat(&level).unwrap(), tag("second"));
    let _ = fs::remove_dir_all(&root);
}
