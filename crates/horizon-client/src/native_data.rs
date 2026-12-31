//! Data files of native mods (docs/native-mods.md, "Data files"). A bundle's `data/` folder is
//! staged as `native-data/<mod id>/` at the root of the workspace the launcher builds, and
//! [`native_data!`](crate::native_data) compiles one of its files into the game. What a mod's
//! post-build step writes at build time is read at run time from [`built`].
use std::path::PathBuf;

/// The bytes of file `$file` of native mod `$id`'s `data/` folder, compiled in
/// (`&'static [u8; N]`): `horizon_client::native_data!("my_mod", "table.bin")` in a helper or
/// support module of the game's crate, `crate::native_data!` in the lib's. A mod's own crate
/// reads its files with `include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/…"))`.
/// Hook points API 41.
#[macro_export]
macro_rules! native_data {
    ($id:literal, $file:literal $(,)?) => {
        include_bytes!($crate::native_data!(@path $id, $file))
    };
    (@path $id:literal, $file:literal) => {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../native-data/",
            $id,
            "/",
            $file
        )
    };
}

/// The folder native mod `mod_id`'s post-build step wrote into
/// (`HORIZON_NATIVE_DATA_DIR`): `native-data/<mod id>/` beside the game's executable, in the
/// native build's version folder. Empty or missing for a mod without one. None when the
/// game's own path is unknown: never a folder relative to wherever the game was started.
pub fn built(mod_id: &str) -> Option<PathBuf> {
    if !valid_mod_id(mod_id) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("native-data").join(mod_id))
}

fn valid_mod_id(mod_id: &str) -> bool {
    (1..=64).contains(&mod_id.len())
        && mod_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

#[cfg(test)]
mod tests {
    #[test]
    fn built_accepts_native_mod_ids_and_rejects_invalid_ids() {
        for id in ["a", "mod_1", &format!("{}a", "x".repeat(63))] {
            assert!(super::valid_mod_id(id), "expected valid id: {id:?}");
            assert!(super::built(id).is_some(), "expected built path: {id:?}");
        }

        for id in [
            "",
            "UPPER",
            "has-hyphen",
            "../escape",
            "a/b",
            "a\\b",
            "é",
            &"x".repeat(65),
        ] {
            assert!(!super::valid_mod_id(id), "expected invalid id: {id:?}");
            assert_eq!(super::built(id), None, "expected rejection: {id:?}");
        }
    }

    #[test]
    fn data_is_found_from_the_workspace_root_and_beside_the_game() {
        // From the workspace root, two folders above any of its crates.
        let path = crate::native_data!(@path "zoom", "levels/a.bin");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(
            std::path::Path::new(path),
            root.join("native-data/zoom/levels/a.bin")
        );
        let exe = std::env::current_exe().unwrap();
        let dir = super::built("zoom").unwrap();
        assert_eq!(dir.parent().unwrap().parent(), exe.parent());
        assert!(dir.ends_with("native-data/zoom"));
    }
}
