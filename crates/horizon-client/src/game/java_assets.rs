//! Assets from the game folder's Java mod jars (`javamods/*.jar`): every
//! jar's `assets/` tree is extracted into one directory cache that the
//! resource root layers under the user's packs, so Java mods' textures,
//! languages, models and sounds reach Horizon's resource loaders.
use horizon_client::{
    pack_screen::Compat,
    packs::{Pack, Source},
    text::{Style, Text},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Mutex,
    time::UNIX_EPOCH,
};

/// The extracted tree inside the game folder.
const CACHE: &str = ".horizon-cache/javamods-assets";
/// What the cache was extracted from: the jars' names, sizes and mtimes.
const STAMP: &str = "horizon-java-assets.stamp";
/// The most one extracted asset may inflate to.
const MAX_ENTRY: u64 = 8 << 20;
/// The most all assets of one extraction may take.
const MAX_TOTAL: u64 = 64 << 20;
/// Serializes extractions when several resource roots are built at once.
static EXTRACT_LOCK: Mutex<()> = Mutex::new(());

fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// The resource pack of the game folder's Java mod jars; `None` when the game
/// folder has no `javamods/` directory or no `.jar` in it.
pub(super) fn assets_pack(game_dir: &Path) -> Option<Pack> {
    let entries = fs::read_dir(game_dir.join("javamods")).ok()?;
    let mut jars: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !fs::metadata(&path).is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".jar") {
            continue;
        }
        jars.push((name, path));
    }
    if jars.is_empty() {
        return None;
    }
    jars.sort_by(|a, b| a.0.cmp(&b.0));
    let stamp = match jar_stamp(&jars) {
        Ok(stamp) => stamp,
        Err(e) => {
            log::warn!("Horizon: Java mod assets not read: {e}");
            return None;
        }
    };
    let cache = game_dir.join(CACHE);
    let stamp_path = cache.join(STAMP);
    let assets_dir = cache.join("assets");
    let cached =
        || fs::read(&stamp_path).is_ok_and(|s| s == stamp.as_bytes()) && assets_dir.is_dir();
    if !cached() {
        let _guard = EXTRACT_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !cached()
            && let Err(e) = refresh(&jars, &cache, &assets_dir, &stamp_path, &stamp)
        {
            log::warn!("Horizon: Java mod assets not extracted: {e}");
            return None;
        }
    }
    Some(pack(cache))
}

fn pack(cache: PathBuf) -> Pack {
    let title = Text::literal("Java mods");
    let description = Text::literal("Assets from javamods/*.jar");
    Pack {
        id: "javamods".into(),
        source: Source::Dir(cache),
        title,
        description: description.clone(),
        raw_description: description,
        description_style: Style::default(),
        compatible: true,
        compatibility: Compat::Compatible,
        overlays: Vec::new(),
        filter: Vec::new(),
        requested_features: Vec::new(),
    }
}

/// What the jars are: their sorted names, lengths and modification times.
fn jar_stamp(jars: &[(String, PathBuf)]) -> io::Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(b"horizon java assets 1");
    for (name, path) in jars {
        let meta = fs::metadata(path)?;
        let modified = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let entry = format!("{name}\0{}\0{}", meta.len(), modified.as_nanos());
        hasher.update((entry.len() as u64).to_le_bytes());
        hasher.update(entry.as_bytes());
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Extracts every jar's `assets/` tree into `assets_dir`, writing the stamp
/// only once all jars are done; a failure removes the partial cache.
fn refresh(
    jars: &[(String, PathBuf)],
    cache: &Path,
    assets_dir: &Path,
    stamp_path: &Path,
    stamp: &str,
) -> io::Result<()> {
    let _ = fs::remove_file(stamp_path);
    if cache.is_dir() {
        fs::remove_dir_all(cache)?;
    } else if cache.exists() {
        fs::remove_file(cache)?;
    }
    let result: io::Result<()> = (|| {
        fs::create_dir_all(assets_dir)?;
        let mut total = 0u64;
        for (_, jar) in jars {
            extract_jar(jar, assets_dir, &mut total)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(cache);
        return Err(e);
    }
    // Write the stamp under another name first: a short write never leaves a
    // partial stamp that a later call would read as matching.
    let tmp = cache.join(format!("{STAMP}.tmp"));
    fs::write(&tmp, stamp)?;
    if let Err(e) = fs::rename(&tmp, stamp_path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn extract_jar(jar: &Path, assets_dir: &Path, total: &mut u64) -> io::Result<()> {
    let file = fs::File::open(jar)?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| invalid(format!("{}: {e}", jar.display())))?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| invalid(format!("{}: {e}", jar.display())))?;
        if entry.is_dir() {
            continue;
        }
        // Only regular files: no symlinks or special entries.
        if entry
            .unix_mode()
            .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000))
        {
            continue;
        }
        let name = entry.name().map_err(invalid)?.into_owned();
        let normalized = name.replace('\\', "/");
        let Some(rel) = asset_relative(&normalized) else {
            continue;
        };
        if entry.size() > MAX_ENTRY {
            continue;
        }
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        (&mut entry).take(MAX_ENTRY + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_ENTRY {
            continue;
        }
        let next_total = total.saturating_add(bytes.len() as u64);
        if next_total > MAX_TOTAL {
            return Err(invalid(format!(
                "{}: assets expand beyond 64 MiB",
                jar.display()
            )));
        }
        *total = next_total;
        let path = assets_dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, &bytes)?;
    }
    Ok(())
}

/// The path under `assets/` an archive entry writes, if `name` is a plain
/// relative path inside `assets/`: no absolute path, `.` or `..` part, empty
/// part, drive/stream colon or NUL. `name` has `/` separators already.
fn asset_relative(name: &str) -> Option<&str> {
    if name.contains([':', '\0']) {
        return None;
    }
    if name
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return None;
    }
    let rest = name.strip_prefix("assets/")?;
    (!rest.is_empty()).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("horizon-java-assets-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_jar(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, bytes) in files {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            if zip.start_file(*name, options).is_ok() {
                zip.write_all(bytes).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    #[test]
    fn assets_are_extracted_and_reused_until_a_jar_changes() {
        let dir = scratch("extract");
        let javamods = dir.join("javamods");
        fs::create_dir_all(&javamods).unwrap();
        let first = javamods.join("a.jar");
        let png: &[u8] = b"\x89PNG\r\n\x1a\nminihud";
        write_jar(
            &first,
            &[
                ("assets/minihud/textures/misc/light_level_numbers.png", png),
                ("assets/malilib/textures/gui/gui_widgets.png", b"gui"),
                ("assets/minihud/lang/en_us.json", b"{\"a\":1}"),
                ("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\n"),
                ("../evil.png", b"evil"),
                ("assets/../evil.png", b"evil"),
                ("assets/minihud/../evil.png", b"evil"),
            ],
        );
        // Later jars overwrite earlier ones.
        write_jar(
            &javamods.join("b.jar"),
            &[("assets/minihud/lang/en_us.json", b"{\"b\":2}")],
        );

        let pack = assets_pack(&dir).expect("a pack");
        assert_eq!(pack.id, "javamods");
        assert!(pack.compatible);
        assert!(matches!(pack.compatibility, Compat::Compatible));
        let Source::Dir(cache) = &pack.source else {
            panic!("expected a directory pack, got {:?}", pack.source);
        };
        assert_eq!(cache, &dir.join(".horizon-cache/javamods-assets"));
        let light = cache.join("assets/minihud/textures/misc/light_level_numbers.png");
        assert_eq!(fs::read(&light).unwrap(), png);
        assert_eq!(
            fs::read(cache.join("assets/malilib/textures/gui/gui_widgets.png")).unwrap(),
            b"gui"
        );
        assert_eq!(
            fs::read(cache.join("assets/minihud/lang/en_us.json")).unwrap(),
            b"{\"b\":2}"
        );
        assert!(!cache.join("assets/evil.png").exists());
        assert!(!cache.join("evil.png").exists());
        assert!(!dir.join("evil.png").exists());
        assert!(!dir.join(".horizon-cache/evil.png").exists());

        // A matching stamp reuses the cache without extracting again.
        fs::write(cache.join("assets/minihud/lang/en_us.json"), b"kept").unwrap();
        let again = assets_pack(&dir).expect("the reused pack");
        let Source::Dir(again_cache) = &again.source else {
            panic!("expected a directory pack");
        };
        assert_eq!(again_cache, cache);
        assert_eq!(
            fs::read(cache.join("assets/minihud/lang/en_us.json")).unwrap(),
            b"kept"
        );

        // A changed jar extracts again, replacing the old cache.
        write_jar(
            &javamods.join("b.jar"),
            &[("assets/minihud/lang/en_us.json", b"{\"changed\":true}")],
        );
        let changed = assets_pack(&dir).expect("the changed pack");
        assert!(matches!(&changed.source, Source::Dir(_)));
        assert_eq!(
            fs::read(cache.join("assets/minihud/lang/en_us.json")).unwrap(),
            b"{\"changed\":true}"
        );
        assert_eq!(fs::read(&light).unwrap(), png);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_javamods_folder_gives_no_pack() {
        let dir = scratch("none");
        assert!(assets_pack(&dir).is_none());
        fs::create_dir_all(dir.join("javamods")).unwrap();
        assert!(assets_pack(&dir).is_none());
        fs::write(dir.join("javamods/readme.txt"), b"not a jar").unwrap();
        assert!(assets_pack(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_jar_leaves_no_stamp() {
        let dir = scratch("broken");
        let javamods = dir.join("javamods");
        fs::create_dir_all(&javamods).unwrap();
        fs::write(javamods.join("bad.jar"), b"not a zip").unwrap();
        assert!(assets_pack(&dir).is_none());
        let cache = dir.join(".horizon-cache/javamods-assets");
        assert!(!cache.join(STAMP).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
