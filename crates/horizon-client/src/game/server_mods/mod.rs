//! Horizon's built-in server mods in the dedicated server (docs/server-mods.md): which are on
//! (`horizon-server-mods` in server.properties), their config files, the rules the game reads
//! (`horizon_server_mods::active`) and the commands they add (`commands`). With the key
//! missing or empty nothing here runs and the server is vanilla.
//!
//! The state is per process (one dedicated server), like Carpet's static rules.
mod commands;
mod text;

use super::dedicated::log;
use horizon_server_mods::{
    active,
    alternate_current::Config as AcConfig,
    carpet::{Carpet, ConfIo, Log, Modules},
};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(super) use commands::{
    command_usages, complete, handles, mark_suggestions, run_console, run_guest,
};

/// The `server.properties` key that switches modules on (a comma list).
pub(super) const PROPERTY: &str = "horizon-server-mods";

/// Names in the list that are known but have no module yet.
const PLANNED: [&str; 5] = [
    "worldedit",
    "servux",
    "distant-horizons",
    "axiom",
    "fastback",
];

/// The modules the list switches on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Enabled {
    pub carpet: bool,
    pub carpet_tis: bool,
    pub shulkerfix: bool,
    pub alternate_current: bool,
}

impl Enabled {
    fn any(self) -> bool {
        self.carpet || self.carpet_tis || self.shulkerfix || self.alternate_current
    }
    fn carpet_rules(self) -> bool {
        self.carpet || self.carpet_tis || self.shulkerfix
    }
}

/// Reads the comma list. Returns the modules and what to warn about.
pub(super) fn parse_modules(value: Option<&str>) -> (Enabled, Vec<String>) {
    let mut enabled = Enabled::default();
    let mut warnings = Vec::new();
    for name in value.unwrap_or("").split(',') {
        let name = name.trim().to_ascii_lowercase();
        match name.as_str() {
            "" => {}
            "carpet" => enabled.carpet = true,
            "carpet-tis" => enabled.carpet_tis = true,
            "shulkerfix" => enabled.shulkerfix = true,
            "alternate-current" => enabled.alternate_current = true,
            n if PLANNED.contains(&n) => {
                warnings.push(format!("Server mod '{n}' is not available yet; ignored"));
            }
            n => warnings.push(format!("Unknown server mod '{n}' in {PROPERTY}; ignored")),
        }
    }
    (enabled, warnings)
}

/// A file on disk as a `ConfIo`.
struct FileConf(PathBuf);

impl ConfIo for FileConf {
    fn read(&mut self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }
    fn write(&mut self, text: &str) {
        if let Err(e) = std::fs::write(&self.0, text) {
            log(
                "ERROR",
                &format!("[CM]: failed write {} config file: {e}", file_name(&self.0)),
            );
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) struct State {
    pub carpet: Option<Carpet>,
    pub carpet_conf: PathBuf,
    pub ac: Option<AcConfig>,
    pub ac_conf: PathBuf,
    /// `view-distance` and `simulation-distance` of server.properties.
    pub properties_distance: (i32, i32),
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub(super) fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut().map(f)
}

fn log_carpet(lines: &[Log]) {
    for line in lines {
        log(line.level, &line.text);
    }
}

impl State {
    /// Puts the rule values where the game reads them.
    pub fn publish(&self) {
        let mut rules = self
            .carpet
            .as_ref()
            .map(Carpet::active_rules)
            .unwrap_or_default();
        rules.alternate_current = self.ac.as_ref().and_then(AcConfig::active);
        active::set(rules);
    }

    /// The distances the server runs with: the rules when set (2 and up), else
    /// server.properties' (`ViewDistanceValidator`: below 2 means the property).
    pub fn distances(&self) -> (i32, i32) {
        let (view, simulation) = self.properties_distance;
        let rule = |n: Option<i32>, default: i32| match n {
            Some(n) if n >= 2 => n,
            _ => default,
        };
        (
            rule(self.carpet.as_ref().map(Carpet::view_distance), view),
            rule(
                self.carpet.as_ref().map(Carpet::simulation_distance),
                simulation,
            ),
        )
    }

    /// Writes `alternate-current.conf` when it changed (or was missing).
    pub fn save_alternate_current(&mut self) {
        if let Some(config) = &mut self.ac
            && config.modified
        {
            FileConf(self.ac_conf.clone()).write(&config.text());
            config.modified = false;
        }
    }
}

/// The state for the modules `value` (server.properties' key) names, reading their config
/// from the world folder; `None` for an empty list. Touches nothing global.
fn build(value: Option<&str>, world_dir: &Path, view: i32, simulation: i32) -> Option<State> {
    let (enabled, warnings) = parse_modules(value);
    for w in warnings {
        log("WARN", &w);
    }
    if !enabled.any() {
        return None;
    }
    let mut state = State {
        carpet: None,
        carpet_conf: world_dir.join("carpet.conf"),
        ac: None,
        ac_conf: world_dir.join("alternate-current.conf"),
        properties_distance: (view, simulation),
    };
    if enabled.carpet_rules() {
        let mut carpet = Carpet::new(Modules {
            carpet: enabled.carpet,
            carpet_tis: enabled.carpet_tis,
            shulkerfix: enabled.shulkerfix,
        });
        let conf = std::fs::read_to_string(&state.carpet_conf).ok();
        log_carpet(&carpet.load_conf(conf.as_deref()));
        state.carpet = Some(carpet);
    }
    if enabled.alternate_current {
        let text = std::fs::read_to_string(&state.ac_conf).ok();
        let (config, lines) = AcConfig::load(text.as_deref());
        for line in lines {
            log("INFO", &line);
        }
        state.ac = Some(config);
    }
    let names: Vec<&str> = [
        (enabled.carpet, "carpet"),
        (enabled.carpet_tis, "carpet-tis"),
        (enabled.shulkerfix, "shulkerfix"),
        (enabled.alternate_current, "alternate-current"),
    ]
    .into_iter()
    .filter(|m| m.0)
    .map(|m| m.1)
    .collect();
    log("INFO", &format!("Server mods on: {}", names.join(", ")));
    Some(state)
}

/// Starts the modules `value` names: their rules in force, their commands registered.
pub(super) fn start(value: Option<&str>, world_dir: &Path, view: i32, simulation: i32) {
    if let Some(state) = build(value, world_dir, view, simulation) {
        state.publish();
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(state);
    }
}

/// The view and simulation distance to run with: server.properties' values, or the Carpet
/// rules' when they are set.
pub(super) fn distances(view: i32, simulation: i32) -> (i32, i32) {
    with_state(|s| s.distances()).unwrap_or((view, simulation))
}

/// The world closes: configs saved, the rules back to vanilla.
pub(super) fn stop() {
    let state = STATE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(mut state) = state {
        state.save_alternate_current();
        active::reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list() {
        let (e, w) = parse_modules(Some(
            " carpet, Carpet-TIS ,alternate-current,shulkerfix,worldedit,bogus,",
        ));
        assert_eq!(
            e,
            Enabled {
                carpet: true,
                carpet_tis: true,
                shulkerfix: true,
                alternate_current: true
            }
        );
        assert_eq!(w.len(), 2);
        assert_eq!(parse_modules(None).0, Enabled::default());
        assert!(!parse_modules(Some("")).0.any());
    }

    #[test]
    fn start_reads_the_users_files() {
        let dir =
            std::env::temp_dir().join(format!("horizon-server-mods-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("carpet.conf"),
            "fastRedstoneDust true\ndustTrapdoorReintroduced true\nstackableShulkerBoxes 64\nviewDistance 16\nsimulationDistance 12\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("alternate-current.conf"),
            "enabled=true\nupdate-order=horizontal_first_outward\n",
        )
        .unwrap();
        let state = build(
            Some("carpet,carpet-tis,shulkerfix,alternate-current"),
            &dir,
            10,
            10,
        )
        .unwrap();
        let mut rules = state.carpet.as_ref().unwrap().active_rules();
        rules.alternate_current = state.ac.as_ref().and_then(AcConfig::active);
        assert_eq!(rules.shulker.shulker_box_stack_size, 64);
        assert!(rules.fast_redstone_dust && rules.wire_ignores_trapdoors);
        assert!(rules.alternate_current.is_some());
        assert_eq!(state.distances(), (16, 12));
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// The usages' tree and what `command_tree` says is wrong with them (tests).
#[cfg(test)]
pub(super) fn native_tree_problems(
    commands: &[horizon_client::mod_api::NativeCommand],
) -> (serde_json::Value, Vec<String>) {
    let (tree, _levels, problems) = super::native_server::command_tree(commands, |_| false);
    (tree, problems)
}
