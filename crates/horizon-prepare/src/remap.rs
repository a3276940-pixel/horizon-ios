//! Obfuscated releases (1.21.5 and older ship `client_mappings` / `server_mappings`): the
//! client and server game jars are renamed to Mojang's names before anything reads them, so
//! the exporters compile and run against the same names as on an unobfuscated release. The
//! verified obfuscated jars stay where they are; the named copies go to `jars/named/`, with a
//! stamp of what they were made from, and are remade only when that changes.
//!
//! The renaming is remap/Remap.java on ASM (BSD-3-Clause), both fetched once: the
//! mappings from Mojang (sha1 from the version JSON), ASM from Maven Central (sha1 pinned).

use crate::artifacts::{Artifacts, Lock};
use crate::java::Jdk;
use crate::pyjson::Value;
use crate::{digest, mkdir, Log};
use std::fs;
use std::path::{Path, PathBuf};

const ASM_VERSION: &str = "9.8";
/// (artifact, sha1) of the ASM jars the remapper needs.
const ASM: [(&str, &str); 3] = [
    ("asm", "dc19ecb3f7889b7860697215cae99c0f9b6f6b4b"),
    ("asm-commons", "36e4d212970388e5bd2c5180292012502df461bb"),
    ("asm-tree", "018419ca5b77a2f81097c741e7872e6ab8d2f40d"),
];
/// javax.annotation (JSR 305): 1.21.5's classes are annotated with it but the server bundle
/// leaves it out, and javac stops on the missing annotation class.
const JSR305: (&str, &str) = (
    "https://repo1.maven.org/maven2/com/google/code/findbugs/jsr305/3.0.2/jsr305-3.0.2.jar",
    "25ea2e8b0c338a877313bd4672d3fe056ea78f0d",
);
const REMAP_SOURCE: &str = include_str!("../remap/Remap.java");

fn sep() -> &'static str {
    if cfg!(windows) {
        ";"
    } else {
        ":"
    }
}

/// `url` into `path` unless it is already there with `sha1`.
fn fetch(url: &str, path: &Path, sha1: &str, log: Log) -> Result<(), String> {
    if path.is_file() && digest(path, "sha1")? == sha1 {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        mkdir(parent)?;
    }
    log(&format!("Downloading {url}"));
    let part = path.with_extension("part");
    let status = crate::java::command("curl")
        .args(["-sSfL", "--retry", "3", "-o"])
        .arg(&part)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e} (curl is needed to download {url})"))?;
    if !status.success() {
        return Err(format!("Downloading {url} failed ({status})"));
    }
    let got = digest(&part, "sha1")?;
    if got != sha1 {
        let _ = fs::remove_file(&part);
        return Err(format!("{url}: sha1 {got}, expected {sha1}"));
    }
    fs::rename(&part, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn mappings(manifest: &Value, side: &str) -> Option<(String, String)> {
    let d = manifest
        .get("downloads")?
        .get(&format!("{side}_mappings"))?;
    Some((
        d.get("url")?.as_str()?.to_string(),
        d.get("sha1")?.as_str()?.to_string(),
    ))
}

/// Whether the pinned release is obfuscated.
pub fn obfuscated(manifest: &Value) -> bool {
    mappings(manifest, "client").is_some()
}

/// Replaces `found.jars` with named copies when the release is obfuscated; returns the
/// libraries the exporters need besides the game's own.
pub(crate) fn named(
    lock: &Lock,
    found: &mut Artifacts,
    java_homes: &[PathBuf],
    log: Log,
) -> Result<Vec<PathBuf>, String> {
    if !obfuscated(&found.manifest) {
        return Ok(Vec::new());
    }
    let tools = lock.directory.join("remap");
    let jsr305 = tools.join("jsr305-3.0.2.jar");
    fetch(JSR305.0, &jsr305, JSR305.1, log)?;
    let mut classpath = Vec::new();
    for (name, sha1) in ASM {
        let jar = tools.join(format!("{name}-{ASM_VERSION}.jar"));
        let url = format!(
            "https://repo1.maven.org/maven2/org/ow2/asm/{name}/{ASM_VERSION}/{name}-{ASM_VERSION}.jar"
        );
        fetch(&url, &jar, sha1, log)?;
        classpath.push(jar.display().to_string());
    }
    let classpath = classpath.join(sep());
    let mut jdk: Option<Jdk> = None;
    let classes = tools.join("classes");
    let source = tools.join("Remap.java");
    let source_hash = {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(REMAP_SOURCE.as_bytes()))
    };
    let named_dir = lock.directory.join("jars/named");
    for (side, file) in [("client", "client.jar"), ("server", "server-game.jar")] {
        let (url, sha1) = mappings(&found.manifest, side)
            .ok_or_else(|| format!("The version JSON has no {side}_mappings"))?;
        let txt = lock.directory.join(format!("mappings/{side}.txt"));
        fetch(&url, &txt, &sha1, log)?;
        let input = &found.jars[side];
        let output = named_dir.join(file);
        let stamp_path = named_dir.join(format!("{side}.stamp"));
        let stamp = format!("{} {sha1} {source_hash}", digest(input, "sha256")?);
        let fresh =
            output.is_file() && fs::read_to_string(&stamp_path).is_ok_and(|s| s.trim() == stamp);
        if !fresh {
            let jdk = match &mut jdk {
                Some(j) => &*j,
                None => {
                    let j = crate::java::find(lock.java_major, java_homes)?;
                    mkdir(&classes)?;
                    fs::write(&source, REMAP_SOURCE).map_err(|e| e.to_string())?;
                    let log_file =
                        fs::File::create(tools.join("javac.log")).map_err(|e| e.to_string())?;
                    j.javac(
                        lock.java_major,
                        &[
                            "-encoding".into(),
                            "UTF-8".into(),
                            "-cp".into(),
                            classpath.clone(),
                            "-d".into(),
                            classes.display().to_string(),
                            source.display().to_string(),
                        ],
                        &log_file,
                    )
                    .map_err(|e| format!("{e}; see {}", tools.join("javac.log").display()))?;
                    &*jdk.insert(j)
                }
            };
            mkdir(&named_dir)?;
            log(&format!("Renaming the {side} jar to Mojang's names"));
            let log_path = named_dir.join(format!("{side}.log"));
            let log_file = fs::File::create(&log_path).map_err(|e| e.to_string())?;
            jdk.java(
                &[
                    "-cp".into(),
                    format!("{classpath}{}{}", sep(), classes.display()),
                    "Remap".into(),
                    input.display().to_string(),
                    txt.display().to_string(),
                    output.display().to_string(),
                ],
                None,
                &log_file,
            )
            .map_err(|e| format!("{e}; see {}", log_path.display()))?;
            fs::write(&stamp_path, &stamp).map_err(|e| e.to_string())?;
        }
        found.jars.insert(side, output);
    }
    Ok(vec![jsr305])
}
