//! `/carpet` and `/alternatecurrent`: their entries in the players' command tree, completions,
//! and running them (the replies are Carpet's and AC's own: `horizon_server_mods`).
//!
//! They are Horizon's own commands next to the native-mod ones: the tree packet carries them
//! as `command_tree` usages (so a vanilla client completes and colours them; the nodes whose
//! values the server completes are marked `ask_server`), and the game runs them in
//! `perform_native_command` / `perform_native_console_command` before any mod sees the line.
use super::{FileConf, State, text::to_text, with_state};
use crate::game::Game;
use horizon_client::{mod_api::NativeCommand, text::Text};
use horizon_server_mods::{alternate_current, carpet::Source, messenger::Message};
use serde_json::Value;

/// One line of a command's answer.
pub(in crate::game) enum Line {
    /// `sendSuccess(.., true)`: the operators are told too.
    Success(Text),
    /// `sendSuccess(.., false)`.
    Quiet(Text),
    /// A failure.
    Failure(Text),
    /// The command is not there for this source (vanilla's unknown command).
    Unknown,
}

pub(in crate::game) struct Outcome {
    pub lines: Vec<Line>,
    /// The new view and simulation distances, when the command changed them.
    pub distances: Option<(i32, i32)>,
    /// The command tree players see may have changed (`/carpet` rules).
    pub commands_changed: bool,
}

/// Sends `lines` as the reply of a command of the game glue (backups, counters, loggers,
/// lifetime, players), without changing distances or the command tree.
pub(in crate::game) fn answer(game: &mut Game, lines: Vec<Line>) {
    apply(
        game,
        Outcome {
            lines,
            distances: None,
            commands_changed: false,
        },
    );
}

/// Whether `word` (a command's first word) is one of these commands, with its module on.
pub(in crate::game) fn handles(word: &str) -> bool {
    with_state(|s| match word {
        "carpet" => s.carpet.is_some(),
        "alternatecurrent" => s.ac.is_some(),
        "backup" => s.fastback.is_some(),
        "counter" => s.carpet.as_ref().is_some_and(|c| c.hopper_counters()),
        "log" => s
            .carpet
            .as_ref()
            .is_some_and(|c| c.get("commandLog") != Some("false")),
        "player" => s
            .carpet
            .as_ref()
            .is_some_and(|c| c.get("commandPlayer") != Some("false")),
        "lifetime" => s.carpet.as_ref().is_some_and(|c| {
            c.def("commandLifeTime").is_some() && c.get("commandLifeTime") != Some("false")
        }),
        "speedtest" => s.carpet.as_ref().is_some_and(|c| {
            c.def("commandSpeedTest").is_some() && c.get("commandSpeedTest") != Some("false")
        }),
        "servux" => s.servux.is_some(),
        _ => false,
    })
    .unwrap_or(false)
}

/// The permission level a Carpet command rule allows: `true` anyone, `false` nobody,
/// `ops` level 2, a digit 0..=4 that level; `None` when the rule allows nobody or is absent.
fn rule_level(rule: &str, state: &State) -> Option<u8> {
    let value = state.carpet.as_ref()?.get(rule)?;
    match value {
        "true" => Some(0),
        "false" => None,
        "ops" => Some(2),
        n if n.len() == 1 && matches!(n.as_bytes()[0], b'0'..=b'4') => Some(n.as_bytes()[0] - b'0'),
        _ => None,
    }
}

/// Whether a source of `permission` may use the Carpet command rule `rule`.
fn rule_allows(rule: &str, permission: u8, state: &State) -> bool {
    state
        .carpet
        .as_ref()
        .is_some_and(|carpet| carpet.command_rule_allows(rule, permission))
}

/// The usages to add to the players' command tree (`command_tree`), each with the operator
/// level that sees it.
pub(in crate::game) fn command_usages() -> Vec<NativeCommand> {
    with_state(|s| usages(s)).unwrap_or_default()
}

fn usages(state: &State) -> Vec<NativeCommand> {
    let mut out = Vec::new();
    if let Some(carpet) = &state.carpet {
        // `CommandHelper.canUseCommand(source, carpetCommandPermissionLevel)`, and not locked.
        let level = match carpet.get("carpetCommandPermissionLevel").unwrap_or("ops") {
            _ if carpet.locked() => None,
            "true" => Some(0),
            "false" => None,
            "ops" => Some(2),
            n => n.parse::<u8>().ok(),
        };
        if let Some(level) = level {
            for usage in [
                "carpet",
                "carpet list",
                "carpet list defaults",
                "carpet list <tag:word>",
                "carpet removeDefault <rule:word>",
                "carpet setDefault <rule:word> <value:text>",
                "carpet <rule:word> [value:text]",
            ] {
                out.push(NativeCommand::op(usage, level));
            }
        }
    }
    if state.fastback.is_some() {
        for usage in [
            "backup",
            "backup help",
            "backup list",
            "backup info",
            "backup create",
            "backup create <label:word>",
            "backup local",
            "backup local <label:word>",
        ] {
            out.push(NativeCommand::op(usage, 2));
        }
        for usage in [
            "backup restore <snapshot:word>",
            "backup delete <snapshot:word>",
            "backup prune",
        ] {
            out.push(NativeCommand::op(usage, 4));
        }
    }
    if state.ac.is_some() {
        for usage in [
            "alternatecurrent",
            "alternatecurrent on",
            "alternatecurrent off",
            "alternatecurrent updateOrder",
            "alternatecurrent updateOrder <updateOrder:word>",
        ] {
            out.push(NativeCommand::op(usage, 2));
        }
    }
    if let Some(carpet) = &state.carpet {
        if carpet.hopper_counters() {
            for usage in [
                "counter",
                "counter reset",
                "counter <color:word>",
                "counter <color:word> reset",
                "counter <color:word> realtime",
            ] {
                out.push(NativeCommand::op(usage, 0));
            }
        }
        if let Some(level) = rule_level("commandLog", state) {
            for usage in [
                "log",
                "log clear",
                "log clear <player:player>",
                "log <log:word>",
                "log <log:word> clear",
                "log <log:word> <option:word>",
                "log <log:word> <option:word> <player:player>",
            ] {
                out.push(NativeCommand::op(usage, level));
            }
        }
        if let Some(level) = rule_level("commandPlayer", state) {
            for usage in [
                "player <player:word> stop",
                "player <player:word> remove",
                "player <player:word> drop all",
                "player <player:word> drop mainhand",
                "player <player:word> drop offhand",
                "player <player:word> drop <slot:integer>",
                "player <player:word> dropStack all",
                "player <player:word> dropStack mainhand",
                "player <player:word> dropStack offhand",
                "player <player:word> dropStack <slot:integer>",
                "player <player:word> hotbar <slot:integer>",
                "player <player:word> kill",
                "player <player:word> shadow",
                "player <player:word> mount",
                "player <player:word> mount anything",
                "player <player:word> dismount",
                "player <player:word> sneak",
                "player <player:word> unsneak",
                "player <player:word> sprint",
                "player <player:word> unsprint",
                "player <player:word> look north",
                "player <player:word> look south",
                "player <player:word> look east",
                "player <player:word> look west",
                "player <player:word> look up",
                "player <player:word> look down",
                "player <player:word> look at <x:number> <y:number> <z:number>",
                "player <player:word> look <yaw:number> <pitch:number>",
                "player <player:word> turn left",
                "player <player:word> turn right",
                "player <player:word> turn back",
                "player <player:word> turn <yaw:number> <pitch:number>",
                "player <player:word> move",
                "player <player:word> move forward",
                "player <player:word> move backward",
                "player <player:word> move left",
                "player <player:word> move right",
                "player <player:word> spawn",
                "player <player:word> spawn in <gamemode:word>",
                "player <player:word> spawn in <dimension:word>",
                "player <player:word> spawn in <dimension:word> facing <yaw:number> <pitch:number>",
                "player <player:word> spawn in <dimension:word> at <x:number> <y:number> <z:number>",
                "player <player:word> spawn in <dimension:word> at <x:number> <y:number> <z:number> facing <yaw:number> <pitch:number>",
                "player <player:word> spawn in <dimension:word> in <gamemode:word>",
                "player <player:word> spawn in <gamemode:word> in <dimension:word>",
                "player <player:word> spawn in <dimension:word> in <gamemode:word> at <x:number> <y:number> <z:number> facing <yaw:number> <pitch:number>",
                "player <player:word> spawn in <gamemode:word> in <dimension:word> at <x:number> <y:number> <z:number> facing <yaw:number> <pitch:number>",
                "player <player:word> spawn at <x:number> <y:number> <z:number>",
                "player <player:word> spawn at <x:number> <y:number> <z:number> facing <yaw:number> <pitch:number>",
                "player <player:word> spawn in <gamemode:word> at <x:number> <y:number> <z:number> facing <yaw:number> <pitch:number>",
            ] {
                out.push(NativeCommand::op(usage, level));
            }
            for action in ["use", "attack", "jump", "drop", "dropStack", "swapHands"] {
                for suffix in [
                    String::new(),
                    " once".to_owned(),
                    " continuous".to_owned(),
                    " interval <ticks:integer>".to_owned(),
                ] {
                    out.push(NativeCommand::op(
                        &format!("player <player:word> {action}{suffix}"),
                        level,
                    ));
                }
            }
        }
        if carpet.def("commandLifeTime").is_some()
            && let Some(level) = rule_level("commandLifeTime", state)
        {
            for usage in [
                "lifetime",
                "lifetime help",
                "lifetime tracking",
                "lifetime tracking start",
                "lifetime tracking stop",
                "lifetime tracking restart",
                "lifetime tracking realtime",
                "lifetime filter",
                "lifetime filter global",
                "lifetime filter global clear",
                "lifetime filter global set <selectors:text>",
                "lifetime filter <entity_type:word>",
                "lifetime filter <entity_type:word> clear",
                "lifetime filter <entity_type:word> set <selectors:text>",
                "lifetime <entity_type:word>",
                "lifetime <entity_type:word> lifetime",
                "lifetime <entity_type:word> spawning",
                "lifetime <entity_type:word> removal",
                "lifetime <entity_type:word> realtime",
                "lifetime <entity_type:word> lifetime realtime",
                "lifetime <entity_type:word> spawning realtime",
                "lifetime <entity_type:word> removal realtime",
            ] {
                out.push(NativeCommand::op(usage, level));
            }
        }
        if carpet.def("commandSpeedTest").is_some()
            && let Some(level) = rule_level("commandSpeedTest", state)
        {
            for usage in [
                "speedtest",
                "speedtest help",
                "speedtest download",
                "speedtest download <size:integer>",
                "speedtest upload",
                "speedtest upload <size:integer>",
                "speedtest ping",
                "speedtest ping <count:integer>",
                "speedtest ping <count:integer> <interval:integer>",
                "speedtest abort",
            ] {
                out.push(NativeCommand::op(usage, level));
            }
        }
    }
    if let Some(servux) = &state.servux {
        let admin = servux.config.servux_main.permission_level_admin.clamp(0, 4) as u8;
        for usage in ["servux", "servux status", "servux sendmeta"] {
            out.push(NativeCommand::op(usage, admin));
        }
        for usage in [
            "servux list",
            "servux list <provider:word>",
            "servux info <setting:word>",
            "servux set <setting:word> <value:text>",
            "servux set <setting:word>",
            "servux reload",
            "servux save",
            "servux search <query:text>",
        ] {
            out.push(NativeCommand::op(usage, 4));
        }
    }
    out
}

/// Marks the argument nodes whose completions come from the server (`SuggestionProviders.
/// ASK_SERVER`) in the tree `command_tree` made.
pub(in crate::game) fn mark_suggestions(tree: &mut Value) {
    const PATHS: &[&[&str]] = &[
        &["carpet", "list", "tag"],
        &["carpet", "removeDefault", "rule"],
        &["carpet", "setDefault", "rule"],
        &["carpet", "setDefault", "rule", "value"],
        &["carpet", "rule"],
        &["carpet", "rule", "value"],
        &["alternatecurrent", "updateOrder", "updateOrder"],
        &["backup", "restore", "snapshot"],
        &["backup", "delete", "snapshot"],
        &["counter", "color"],
        &["log", "log"],
        &["log", "log", "option"],
        &["lifetime", "entity_type"],
        &["lifetime", "filter", "entity_type"],
        &["player", "player"],
        &["player", "player", "spawn", "in", "dimension"],
        &["servux", "list", "provider"],
        &["servux", "info", "setting"],
        &["servux", "set", "setting"],
        &["servux", "set", "setting", "value"],
        &["servux", "search", "query"],
    ];
    for path in PATHS {
        let mut node = Some(&mut *tree);
        for name in *path {
            node = node.and_then(|n| n.get_mut("children").and_then(|c| c.get_mut(*name)));
        }
        if let Some(node) = node {
            node["ask_server"] = true.into();
        }
    }
}

/// Completions for `command` (the text typed, without its slash) from a source of
/// `permission`: the byte offset they replace from, and the candidates.
pub(in crate::game) fn complete(command: &str, permission: u8) -> Option<(usize, Vec<String>)> {
    let word_end = command.find(' ').unwrap_or(command.len());
    let (word, args) = command.split_at(word_end);
    // `servux::complete` reads the config for the admin level through
    // `with_state`; calling it outside this `with_state` avoids locking the
    // state mutex twice.
    let completion = if word == "servux" {
        super::servux::complete(args, permission)
    } else {
        with_state(|s| match word {
            "carpet" => {
                let carpet = s.carpet.as_ref()?;
                if !carpet.can_use(permission) {
                    return None;
                }
                let c = carpet.complete(args)?;
                Some((c.start, c.suggestions))
            }
            "alternatecurrent" if s.ac.is_some() && permission >= 2 => {
                alternate_current::complete(args)
            }
            "backup" if permission >= 2 => {
                let fb = s.fastback.as_ref()?;
                let text = args.strip_prefix(' ')?;
                let base = 1;
                let words: Vec<&str> = text.split(' ').collect();
                let prefix = |items: &[String], start: usize, typed: &str| {
                    let t = typed.to_lowercase();
                    Some((
                        start,
                        items
                            .iter()
                            .filter(|i| i.to_lowercase().starts_with(&t))
                            .cloned()
                            .collect(),
                    ))
                };
                match words.as_slice() {
                    [typed] => {
                        let items: Vec<String> = [
                            "create", "delete", "help", "info", "list", "local", "prune", "restore",
                        ]
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect();
                        prefix(&items, base, typed)
                    }
                    ["restore" | "delete", typed] if permission >= 4 => {
                        let ids = super::backups::snapshot_ids(fb);
                        let start = base + words[0].len() + 1;
                        prefix(&ids, start, typed)
                    }
                    ["create" | "local", _] => Some((base + words[0].len() + 1, Vec::new())),
                    _ => None,
                }
            }
            "counter" if s.carpet.as_ref().is_some_and(|c| c.hopper_counters()) => {
                super::counters::complete(args)
            }
            "log" if rule_allows("commandLog", permission, s) => super::loggers::complete(args),
            "lifetime" if rule_allows("commandLifeTime", permission, s) => {
                super::lifetime::complete(args)
            }
            "player" if rule_allows("commandPlayer", permission, s) => {
                super::player::complete(args)
            }
            _ => None,
        })?
    };
    let (start, mut list) = completion?;
    list.sort_by_key(|s| s.to_lowercase());
    list.dedup();
    Some((word_end + start, list))
}

fn texts(lines: &[Message]) -> impl Iterator<Item = Text> + '_ {
    lines.iter().map(to_text)
}

/// Runs `word args` (`args`: the text after the word, empty or starting with a space) for a
/// source of `permission` on `state`.
fn execute(state: &mut State, word: &str, args: &str, permission: u8) -> Option<Outcome> {
    let before = state.distances();
    let mut lines = Vec::new();
    match word {
        "carpet" => {
            let conf = state.carpet_conf.clone();
            let carpet = state.carpet.as_mut()?;
            if !carpet.can_use(permission) {
                lines.push(Line::Unknown);
            } else {
                match carpet.command(args, Source { permission }, &mut FileConf(conf)) {
                    Ok(out) => lines.extend(texts(&out).map(Line::Success)),
                    Err(out) => lines.extend(texts(&out).map(Line::Failure)),
                }
            }
        }
        "alternatecurrent" => {
            let config = state.ac.as_mut()?;
            if permission < 2 {
                lines.push(Line::Unknown);
            } else {
                match alternate_current::command(config, args) {
                    Ok(reply) => {
                        let text = to_text(&reply.message);
                        lines.push(if reply.broadcast {
                            Line::Success(text)
                        } else {
                            Line::Quiet(text)
                        });
                    }
                    Err(out) => lines.extend(texts(&out).map(Line::Failure)),
                }
                state.save_alternate_current();
            }
        }
        _ => return None,
    }
    state.publish();
    let after = state.distances();
    Some(Outcome {
        lines,
        distances: (after != before).then_some(after),
        commands_changed: word == "carpet",
    })
}

fn split(line: &str) -> (&str, &str) {
    let line = line.strip_prefix('/').unwrap_or(line).trim_end();
    line.split_at(line.find(' ').unwrap_or(line.len()))
}

fn apply(game: &mut Game, outcome: Outcome) {
    for line in outcome.lines {
        match line {
            Line::Success(t) => game.feedback(t),
            Line::Quiet(t) => game.feedback_unbroadcast(t),
            Line::Failure(t) => game.native_feedback(t),
            Line::Unknown => game.native_feedback(
                Text::translate("command.unknown.command", &[])
                    .with_color(horizon_client::text::RED),
            ),
        }
    }
    // The validators change the running server's distances (`PlayerList.setViewDistance`).
    if let Some((view, simulation)) = outcome.distances {
        game.settings.render_distance = view.clamp(2, 32);
        game.settings.simulation_distance = simulation.clamp(2, 32);
        game.set_view_distance(view.clamp(2, 32));
        game.set_simulation_distance(simulation.clamp(2, 32));
    }
    // A rule that changes which commands exist tells the players the new tree.
    if outcome.commands_changed {
        game.resend_commands_filtered();
    }
}

fn run(game: &mut Game, line: &str, permission: u8) -> bool {
    let (word, args) = split(line);
    match word {
        "backup" => {
            let Some(mut fb) = with_state(|s| s.fastback.take()).flatten() else {
                return false;
            };
            let ran = super::backups::run_command(game, &mut fb, args, permission);
            let mut fb = Some(fb);
            let restored = with_state(|s| {
                if s.fastback.is_none() {
                    s.fastback = fb.take();
                    true
                } else {
                    false
                }
            });
            if restored != Some(true)
                && let Some(fb) = fb
            {
                super::backups::shutdown(fb);
            }
            return ran;
        }
        "counter"
            if with_state(|s| s.carpet.as_ref().is_some_and(|c| c.hopper_counters()))
                .unwrap_or(false) =>
        {
            return super::counters::run_command(game, args, permission);
        }
        "log"
            if with_state(|s| {
                s.carpet
                    .as_ref()
                    .is_some_and(|c| c.get("commandLog") != Some("false"))
            })
            .unwrap_or(false) =>
        {
            return super::loggers::run_command(game, args, permission);
        }
        "lifetime"
            if with_state(|s| {
                s.carpet.as_ref().is_some_and(|c| {
                    c.def("commandLifeTime").is_some() && c.get("commandLifeTime") != Some("false")
                })
            })
            .unwrap_or(false) =>
        {
            return super::lifetime::run_command(game, args, permission);
        }
        "player"
            if with_state(|s| {
                s.carpet
                    .as_ref()
                    .is_some_and(|c| c.get("commandPlayer") != Some("false"))
            })
            .unwrap_or(false) =>
        {
            return super::player::run_command(game, args, permission);
        }
        "servux" if with_state(|s| s.servux.is_some()).unwrap_or(false) => {
            let Some(mut sx) = with_state(|s| s.servux.take()).flatten() else {
                return false;
            };
            let ran = super::servux::run_command(game, &mut sx, args, permission);
            // `publish` updates the advertised plugin channels when a config
            // reload or `/servux set` toggled providers.
            let _ = with_state(|s| {
                s.servux = Some(sx);
                s.publish();
            });
            return ran;
        }
        "speedtest"
            if with_state(|s| {
                s.carpet.as_ref().is_some_and(|c| {
                    c.def("commandSpeedTest").is_some()
                        && c.get("commandSpeedTest") != Some("false")
                })
            })
            .unwrap_or(false) =>
        {
            return super::tiscm::run_speedtest(game, args, permission);
        }
        _ => {}
    }
    let Some(outcome) = with_state(|s| execute(s, word, args, permission)).flatten() else {
        return false;
    };
    apply(game, outcome);
    true
}

/// A player's command (`line`, without its slash), already known to be one of these: true
/// when it ran.
pub(in crate::game) fn run_guest(game: &mut Game, permission: u8, line: &str) -> bool {
    run(game, line, permission)
}

/// The console's line: level 4.
pub(in crate::game) fn run_console(game: &mut Game, line: &str) -> bool {
    run(game, line, 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::server_mods::{build, native_tree_problems};

    fn state() -> (State, std::path::PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "horizon-server-mods-cmd-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let state = build(
            Some("carpet,carpet-tis,shulkerfix,alternate-current,servux"),
            &dir,
            10,
            10,
        )
        .unwrap();
        (state, dir)
    }

    fn plain(outcome: &Outcome) -> Vec<String> {
        outcome
            .lines
            .iter()
            .map(|l| match l {
                Line::Success(t) | Line::Quiet(t) | Line::Failure(t) => t.plain(),
                Line::Unknown => "<unknown>".into(),
            })
            .collect()
    }

    #[test]
    fn carpet_runs_and_saves() {
        let (mut state, dir) = state();
        let out = execute(&mut state, "carpet", " setDefault viewDistance 16", 4).unwrap();
        assert_eq!(plain(&out), ["Rule viewDistance will now default to 16"]);
        assert_eq!(out.distances, Some((16, 10)));
        assert_eq!(
            std::fs::read_to_string(dir.join("carpet.conf")).unwrap(),
            "viewDistance 16\n"
        );
        let out = execute(&mut state, "carpet", " stackableShulkerBoxes 64", 2).unwrap();
        assert_eq!(out.distances, None);
        assert_eq!(
            state
                .carpet
                .as_ref()
                .unwrap()
                .active_rules()
                .shulker
                .shulker_box_stack_size,
            64
        );
        // Below the permission level the command does not exist.
        let out = execute(&mut state, "carpet", "", 1).unwrap();
        assert_eq!(plain(&out), ["<unknown>"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn alternate_current_runs_and_saves() {
        let (mut state, dir) = state();
        let out = execute(&mut state, "alternatecurrent", " off", 2).unwrap();
        assert_eq!(plain(&out), ["Alternate Current has been disabled!"]);
        assert!(matches!(out.lines[0], Line::Success(_)));
        assert_eq!(
            std::fs::read_to_string(dir.join("alternate-current.conf")).unwrap(),
            "enabled=false\nupdate-order=horizontal_first_outward\n"
        );
        let out = execute(&mut state, "alternatecurrent", "", 2).unwrap();
        assert_eq!(plain(&out), ["Alternate Current is currently disabled"]);
        assert!(matches!(out.lines[0], Line::Quiet(_)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn usages_make_a_tree_without_problems() {
        let (state, dir) = state();
        let (tree, problems) = native_tree_problems(&usages(&state));
        assert!(problems.is_empty(), "{problems:?}");
        let mut tree = tree;
        mark_suggestions(&mut tree);
        assert_eq!(
            tree["children"]["carpet"]["children"]["rule"]["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["carpet"]["children"]["setDefault"]["children"]["rule"]["children"]["value"]
                ["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["alternatecurrent"]["children"]["updateOrder"]["children"]["updateOrder"]
                ["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["player"]["children"]["player"]["children"]["spawn"]["children"]["in"]
                ["children"]["dimension"]["ask_server"],
            true
        );
        assert!(tree["children"]["servux"].is_object());
        assert_eq!(
            tree["children"]["servux"]["children"]["list"]["children"]["provider"]["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["servux"]["children"]["info"]["children"]["setting"]["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["servux"]["children"]["set"]["children"]["setting"]["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["servux"]["children"]["set"]["children"]["setting"]["children"]["value"]
                ["ask_server"],
            true
        );
        assert_eq!(
            tree["children"]["servux"]["children"]["search"]["children"]["query"]["ask_server"],
            true
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn speedtest_command_tree_follows_command_speed_test_rule_level() {
        let (mut state, dir) = state();
        let set_rule = |state: &mut State, dir: &std::path::Path, value: &str| {
            let carpet = state.carpet.as_mut().unwrap();
            let mut io = super::super::FileConf(dir.join("carpet.conf"));
            let out = carpet
                .command(
                    &format!(" commandSpeedTest {value}"),
                    horizon_server_mods::carpet::Source { permission: 4 },
                    &mut io,
                )
                .unwrap();
            assert!(!out.is_empty());
        };

        // Default `false`: the command is unknown (no tree usages).
        assert!(
            !usages(&state)
                .iter()
                .any(|command| command.usage.starts_with("speedtest"))
        );

        set_rule(&mut state, &dir, "true");
        let speed_usages: Vec<_> = usages(&state)
            .into_iter()
            .filter(|command| command.usage.starts_with("speedtest"))
            .collect();
        assert_eq!(speed_usages.len(), 10);
        assert!(speed_usages.iter().all(|command| command.level == 0));
        let (tree, problems) = native_tree_problems(&usages(&state));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(tree["children"]["speedtest"]["executable"], true);
        assert_eq!(
            tree["children"]["speedtest"]["children"]["download"]["executable"],
            true
        );
        assert_eq!(
            tree["children"]["speedtest"]["children"]["download"]["children"]["size"]["executable"],
            true
        );
        assert_eq!(
            tree["children"]["speedtest"]["children"]["upload"]["children"]["size"]["executable"],
            true
        );
        assert_eq!(
            tree["children"]["speedtest"]["children"]["ping"]["children"]["count"]["children"]["interval"]
                ["executable"],
            true
        );
        assert_eq!(
            tree["children"]["speedtest"]["children"]["abort"]["executable"],
            true
        );

        // `ops` shows it to operators only; `false` removes it again.
        set_rule(&mut state, &dir, "ops");
        let speed_usages: Vec<_> = usages(&state)
            .into_iter()
            .filter(|command| command.usage.starts_with("speedtest"))
            .collect();
        assert_eq!(speed_usages.len(), 10);
        assert!(speed_usages.iter().all(|command| command.level == 2));

        set_rule(&mut state, &dir, "false");
        assert!(
            !usages(&state)
                .iter()
                .any(|command| command.usage.starts_with("speedtest"))
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
