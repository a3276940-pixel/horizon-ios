//! What the launcher remembers (`horizon-launcher.txt` in the app's own folder), what it
//! finds in a game folder, and the command line it starts the game with, as Horizon's
//! desktop launcher builds one for the program it runs. Plain Rust, the same everywhere.

use std::path::{Path, PathBuf};

/// The launcher's choices.
#[derive(Clone, Debug, PartialEq)]
pub struct LauncherSettings {
    /// Offline name; empty: the game's generated one.
    pub username: String,
    /// A Pojav control layout's file name in a `controlmap` folder; empty: `default.json`
    /// when there is one, else Pojav's built-in default.
    pub layout: String,
    /// Button size, percent (`control.button_scale`).
    pub button_scale: u32,
    /// Hold time to break or drop, milliseconds (`control.press_duration`).
    pub press_ms: u32,
    pub haptics: bool,
    /// options.txt values the launcher sets before the game reads them.
    pub render_distance: u32,
    /// 0: unlimited (vanilla's 260).
    pub max_fps: u32,
    /// 0: automatic.
    pub gui_scale: u32,
    /// Open this world or join this server at start (vanilla's quick play).
    pub quick_world: String,
    pub quick_server: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        LauncherSettings {
            username: String::new(),
            layout: String::new(),
            button_scale: 100,
            press_ms: 400,
            haptics: true,
            render_distance: 8,
            max_fps: 60,
            gui_scale: 0,
            quick_world: String::new(),
            quick_server: String::new(),
        }
    }
}

impl LauncherSettings {
    pub fn file(documents: &Path) -> PathBuf {
        documents.join("horizon-launcher.txt")
    }

    pub fn load(documents: &Path) -> LauncherSettings {
        let mut s = LauncherSettings::default();
        let text = std::fs::read_to_string(Self::file(documents)).unwrap_or_default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let n = |d: u32| v.trim().parse().unwrap_or(d);
            match k.trim() {
                "username" => s.username = v.to_owned(),
                "layout" => s.layout = v.to_owned(),
                "buttonScale" => s.button_scale = n(s.button_scale).clamp(25, 300),
                "pressMs" => s.press_ms = n(s.press_ms).clamp(100, 2000),
                "haptics" => s.haptics = v.trim() == "true",
                "renderDistance" => s.render_distance = n(s.render_distance).clamp(2, 32),
                "maxFps" => s.max_fps = n(s.max_fps),
                "guiScale" => s.gui_scale = n(s.gui_scale).min(8),
                "quickWorld" => s.quick_world = v.to_owned(),
                "quickServer" => s.quick_server = v.to_owned(),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self, documents: &Path) {
        let text = format!(
            "username={}\nlayout={}\nbuttonScale={}\npressMs={}\nhaptics={}\nrenderDistance={}\n\
             maxFps={}\nguiScale={}\nquickWorld={}\nquickServer={}\n",
            one_line(&self.username),
            one_line(&self.layout),
            self.button_scale,
            self.press_ms,
            self.haptics,
            self.render_distance,
            self.max_fps,
            self.gui_scale,
            one_line(&self.quick_world),
            one_line(&self.quick_server),
        );
        let _ = std::fs::create_dir_all(documents);
        let _ = std::fs::write(Self::file(documents), text);
    }

    /// The command line for the game playing from `game` with `resources`.
    pub fn args(&self, resources: &Path) -> Vec<String> {
        let mut a = vec!["--resources".to_owned(), resources.display().to_string()];
        if !self.username.trim().is_empty() {
            a.extend(["--name".to_owned(), self.username.trim().to_owned()]);
        }
        if !self.quick_world.is_empty() {
            a.extend([
                "--quickPlaySingleplayer".to_owned(),
                self.quick_world.clone(),
            ]);
        } else if !self.quick_server.trim().is_empty() {
            a.extend(["--server".to_owned(), self.quick_server.trim().to_owned()]);
        }
        a
    }

    /// Put the launcher's game settings into the game folder's `options.txt`, keeping
    /// everything else in it.
    pub fn write_options(&self, game: &Path) {
        let fps = if self.max_fps == 0 { 260 } else { self.max_fps };
        set_options(
            &game.join("options.txt"),
            &[
                ("renderDistance", self.render_distance.to_string()),
                ("maxFps", fps.to_string()),
                ("guiScale", self.gui_scale.to_string()),
            ],
        );
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ")
}

/// Set `key:value` lines of a vanilla `options.txt`, adding missing ones.
pub fn set_options(path: &Path, values: &[(&str, String)]) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (k, v) in values {
        let line = format!("{k}:{v}");
        match lines
            .iter_mut()
            .find(|l| l.split_once(':').is_some_and(|(lk, _)| lk == *k))
        {
            Some(l) => *l = line,
            None => lines.push(line),
        }
    }
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}

/// What a game folder holds, for the launcher to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderInfo {
    /// Prepared resources for the game (in the folder, else the app's own).
    pub resources: Option<PathBuf>,
    pub saves: Vec<String>,
    /// A launcher's asset store with objects (sounds come from it).
    pub asset_objects: bool,
    /// Control layouts found, by file name, with their paths.
    pub layouts: Vec<(String, PathBuf)>,
}

/// The `controlmap` folders for a game folder: its own, its launcher home's (Amethyst keeps
/// layouts above `instances/`), and the app's.
pub fn controlmap_dirs(game: &Path, documents: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![game.join("controlmap")];
    if let Some(home) = game.parent().and_then(Path::parent) {
        dirs.push(home.join("controlmap"));
    }
    dirs.push(documents.join("controlmap"));
    dirs.dedup();
    dirs
}

pub fn scan(game: &Path, documents: &Path) -> FolderInfo {
    let resources = [game.join("resources"), documents.join("resources")]
        .into_iter()
        .find(|r| r.join("horizon-resources.json").is_file());
    let mut saves: Vec<String> = std::fs::read_dir(game.join("saves"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().join("level.dat").is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    saves.sort();
    let asset_objects = std::fs::read_dir(game.join("assets").join("objects"))
        .is_ok_and(|mut rd| rd.next().is_some());
    let mut layouts: Vec<(String, PathBuf)> = Vec::new();
    for dir in controlmap_dirs(game, documents) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<(String, PathBuf)> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("json"))
            })
            .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), p)))
            .collect();
        found.sort();
        for (name, path) in found {
            if !layouts.iter().any(|(n, _)| *n == name) {
                layouts.push((name, path));
            }
        }
    }
    FolderInfo {
        resources,
        saves,
        asset_objects,
        layouts,
    }
}

/// The layout file the settings name for a game folder (`default.json` when none is named).
pub fn layout_path(s: &LauncherSettings, game: &Path, documents: &Path) -> Option<PathBuf> {
    let name = if s.layout.is_empty() {
        "default.json"
    } else {
        s.layout.as_str()
    };
    controlmap_dirs(game, documents)
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_command_line() {
        let dir = std::env::temp_dir().join(format!("horizon-launcher-{}", std::process::id()));
        let s = LauncherSettings {
            username: "Alex".into(),
            layout: "mine.json".into(),
            button_scale: 120,
            quick_server: "192.168.1.5:25565".into(),
            ..Default::default()
        };
        s.save(&dir);
        assert_eq!(LauncherSettings::load(&dir), s);
        let args = s.args(Path::new("/r"));
        assert_eq!(
            args,
            [
                "--resources",
                "/r",
                "--name",
                "Alex",
                "--server",
                "192.168.1.5:25565"
            ]
        );
        std::fs::write(dir.join("options.txt"), "version:4000\nrenderDistance:12\n").unwrap();
        s.write_options(&dir);
        let text = std::fs::read_to_string(dir.join("options.txt")).unwrap();
        assert!(
            text.starts_with("version:4000\nrenderDistance:8\n"),
            "{text}"
        );
        assert!(text.contains("maxFps:60") && text.contains("guiScale:0"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scans_a_game_folder() {
        let root = std::env::temp_dir().join(format!("horizon-scan-{}", std::process::id()));
        let game = root.join("instances").join("default");
        let docs = root.join("docs");
        for f in [
            game.join("saves/World/level.dat"),
            game.join("assets/objects/ab/abcd"),
            root.join("controlmap/default.json"),
            docs.join("controlmap/extra.json"),
            docs.join("resources/horizon-resources.json"),
        ] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, b"{}").unwrap();
        }
        let info = scan(&game, &docs);
        assert_eq!(info.saves, ["World"]);
        assert!(info.asset_objects);
        assert_eq!(info.resources, Some(docs.join("resources")));
        let names: Vec<&str> = info.layouts.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["default.json", "extra.json"]);
        let s = LauncherSettings::default();
        assert_eq!(
            layout_path(&s, &game, &docs),
            Some(root.join("controlmap/default.json"))
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
