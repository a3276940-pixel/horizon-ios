//! Horizon's built-in server mods in the dedicated server (docs/server-mods.md): which are on
//! (`horizon-server-mods` in server.properties), their config files, the rules the game reads
//! (`horizon_server_mods::active`) and the commands they add (`commands`). With the key
//! missing or empty nothing here runs and the server is vanilla.
//!
//! The state is per process (one dedicated server), like Carpet's static rules.
pub(super) mod backups;
mod commands;
pub(super) mod counters;
pub(super) mod lifetime;
pub(super) mod loggers;
mod network;
pub(super) mod player;
pub(super) mod servux;
mod text;
pub(super) mod tiscm;

use super::Game;
use super::dedicated::log;
use crate::game::lan::LanHost;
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
pub(super) use network::{next_query_request, next_rcon_request, start_network, stop_network};
pub(super) use tiscm::{
    record_full_tick as tiscm_record_full_tick,
    record_idle as tiscm_record_idle,
    record_scheduled_tasks as tiscm_record_scheduled_tasks,
    record_tick_server_method as tiscm_record_tick_server_method,
};

/// The `server.properties` key that switches modules on (a comma list).
pub(super) const PROPERTY: &str = "horizon-server-mods";

/// The modules the list switches on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Enabled {
    pub carpet: bool,
    pub carpet_tis: bool,
    pub shulkerfix: bool,
    pub alternate_current: bool,
    pub servux: bool,
    pub fastback: bool,
}

impl Enabled {
    fn any(self) -> bool {
        self.carpet
            || self.carpet_tis
            || self.shulkerfix
            || self.alternate_current
            || self.servux
            || self.fastback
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
            "servux" => enabled.servux = true,
            "fastback" => enabled.fastback = true,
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
    pub servux: Option<servux::Servux>,
    /// Private to `server_mods`, like `backups::Fastback`.
    fastback: Option<backups::Fastback>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub(super) fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut().map(f)
}

/// Re-publishes the active rules and channels after a module changed its config in place
/// (a Servux tweaks paste): a no-op while the server mods are not running.
pub(super) fn republish() {
    with_state(|s| s.publish());
}

fn log_carpet(lines: &[Log]) {
    for line in lines {
        log(line.level, &line.text);
    }
}

/// Copies Servux's stackable-shulker tweaks into `rules` (`None`: Servux is off, so vanilla's
/// defaults stay). The provider's `tweaks_data` toggle only gates its channel, not these
/// settings: upstream's mixins read the raw config values.
fn apply_servux_shulker_rules(
    rules: &mut active::ActiveRules,
    tweaks: Option<&servux::TweaksConfig>,
) {
    if let Some(t) = tweaks {
        rules.servux_stackable_shulkers = t.stackable_shulkers;
        rules.servux_stackable_shulkers_count = t.stackable_shulkers_count;
        rules.servux_stackable_shulkers_fix = t.stackable_shulkers_fix;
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
        apply_servux_shulker_rules(
            &mut rules,
            self.servux.as_ref().map(|s| &s.config.tweaks_data),
        );
        active::set(rules);
        horizon_client::lan::plugin_channels::set_server_channels(
            self.servux
                .as_ref()
                .map(|s| servux::enabled_channels(&s.config))
                .unwrap_or_default(),
        );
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
        servux: None,
        fastback: None,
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
    if enabled.servux {
        state.servux = Some(servux::Servux::load(world_dir));
    }
    if enabled.fastback {
        let fb = backups::load(world_dir);
        if fb.is_none() {
            log("INFO", "Fastback backups are off");
        }
        state.fastback = fb;
    }
    let names: Vec<&str> = [
        (enabled.carpet, "carpet"),
        (enabled.carpet_tis, "carpet-tis"),
        (enabled.shulkerfix, "shulkerfix"),
        (enabled.alternate_current, "alternate-current"),
        (enabled.servux, "servux"),
        (enabled.fastback, "fastback"),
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
        counters::init();
        loggers::init();
        lifetime::init();
        player::init();
        tiscm::init();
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
        if let Some(fb) = state.fastback.take() {
            backups::shutdown(fb);
        }
        active::reset();
        if let Some(mut servux) = state.servux.take() {
            servux.save_if_dirty();
            servux.clear();
        }
    }
    counters::stop();
    loggers::stop();
    lifetime::stop();
    player::stop();
    tiscm::stop();
    horizon_client::lan::plugin_channels::set_server_channels(Vec::new());
}

/// One server tick: Fastback's schedule, the HUD loggers and the player-list module.
pub(super) fn tick(game: &mut Game, running: bool) {
    if with_state(|_| ()).is_none() {
        return;
    }
    if let Some(mut fb) = with_state(|s| s.fastback.take()).flatten() {
        backups::tick(game, &mut fb);
        let mut fb = Some(fb);
        with_state(|s| {
            if s.fastback.is_none() {
                s.fastback = fb.take();
            }
        });
        if let Some(fb) = fb {
            backups::shutdown(fb);
        }
    }
    loggers::tick(game);
    player::tick(game);
    tiscm::tick(game);
    let _ = running;
}

/// Takes the Servux state out of [`STATE`] for one operation, so no lock is
/// held while the game and the hub are called.
fn take_servux() -> Option<servux::Servux> {
    with_state(|s| s.servux.take()).flatten()
}

fn put_servux(state: servux::Servux) {
    with_state(|s| s.servux = Some(state));
}

/// Servux hooks for the game's LAN/server code: each returns early when the
/// module is off.
pub(super) fn servux_player_joined(game: &mut Game, host: &mut LanHost, conn: u32) {
    let Some(mut state) = take_servux() else {
        return;
    };
    state.player_joined(game, host, conn);
    put_servux(state);
}

pub(super) fn servux_player_left(uuid: u128) {
    let Some(mut state) = take_servux() else {
        return;
    };
    state.player_left(uuid);
    put_servux(state);
}

pub(super) fn servux_tick(game: &mut Game, host: &mut LanHost) {
    let Some(mut state) = take_servux() else {
        return;
    };
    state.tick(game, host);
    put_servux(state);
}

pub(super) fn servux_channels_changed(game: &mut Game, host: &mut LanHost, conn: u32) {
    let Some(mut state) = take_servux() else {
        return;
    };
    state.channels_changed(game, host, conn);
    put_servux(state);
}

pub(super) fn servux_packet(
    game: &mut Game,
    host: &mut LanHost,
    gi: usize,
    channel: &str,
    data: &[u8],
) {
    let Some(mut state) = take_servux() else {
        return;
    };
    state.packet(game, host, gi, channel, data);
    put_servux(state);
    // A `servux:tweaks` paste can change the stackable-shulker settings.
    republish();
}

/// TISCM protocol hooks for the game's LAN/server code.
pub(super) fn tiscm_player_left(uuid: u128) {
    tiscm::player_left(uuid);
}

pub(super) fn tiscm_packet(game: &mut Game, host: &mut LanHost, conn: u32, data: &[u8]) {
    tiscm::packet(game, host, conn, data);
}

/// Hooks for the game's other modules (sibling modules in `game`), each
/// returning early when its module is off.
pub(in crate::game) fn counters_add_items(
    color: usize,
    items: &[(String, i64)],
    game_time: i64,
    now_millis: u128,
) {
    counters::add_items(color, items, game_time, now_millis);
}

/// The current time in Unix epoch milliseconds for the hopper counters, reachable from
/// `game::machines`.
pub(in crate::game) fn counters_now_millis() -> u128 {
    counters::now_millis()
}

pub(in crate::game) fn lifetime_spawn_stage(dimension: &str) {
    lifetime::increase_spawn_stage(dimension);
}

pub(in crate::game) fn lifetime_on_spawn(
    id: u32,
    entity_type: &str,
    dimension: &str,
    reason: horizon_server_mods::tis_lifetime::SpawnReason,
    pos: Option<[f64; 3]>,
) {
    lifetime::on_spawn(id, entity_type, dimension, reason, pos);
}

pub(in crate::game) fn lifetime_on_remove(
    id: u32,
    dimension: &str,
    reason: horizon_server_mods::tis_lifetime::RemovalReason,
    pos: Option<[f64; 3]>,
) {
    lifetime::on_remove(id, dimension, reason, pos);
}

pub(super) fn loggers_player_connected(name: &str) {
    loggers::player_connected(name);
}

pub(super) fn loggers_player_disconnected(name: &str) {
    loggers::player_disconnected(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list() {
        let (e, w) = parse_modules(Some(
            " carpet, Carpet-TIS ,alternate-current,shulkerfix,servux,fastback,bogus,",
        ));
        assert_eq!(
            e,
            Enabled {
                carpet: true,
                carpet_tis: true,
                shulkerfix: true,
                alternate_current: true,
                servux: true,
                fastback: true,
            }
        );
        assert_eq!(w.len(), 1);
        assert_eq!(
            w,
            ["Unknown server mod 'bogus' in horizon-server-mods; ignored".to_owned()]
        );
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

    #[test]
    fn servux_stackable_shulker_tweaks_feed_the_active_rules() {
        let mut rules = active::ActiveRules::default();
        assert!(!rules.servux_stackable_shulkers);
        assert_eq!(rules.servux_stackable_shulkers_count, 0);
        assert!(!rules.servux_stackable_shulkers_fix);
        apply_servux_shulker_rules(&mut rules, None);
        assert_eq!(rules, active::ActiveRules::default());

        let tweaks = servux::TweaksConfig {
            stackable_shulkers: true,
            stackable_shulkers_count: 32,
            stackable_shulkers_fix: false,
            ..servux::TweaksConfig::default()
        };
        apply_servux_shulker_rules(&mut rules, Some(&tweaks));
        assert!(rules.servux_stackable_shulkers);
        assert_eq!(rules.servux_stackable_shulkers_count, 32);
        assert!(!rules.servux_stackable_shulkers_fix);

        let defaults = servux::TweaksConfig::default();
        apply_servux_shulker_rules(&mut rules, Some(&defaults));
        assert!(!rules.servux_stackable_shulkers);
        assert_eq!(rules.servux_stackable_shulkers_count, 64);
        assert!(rules.servux_stackable_shulkers_fix);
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
