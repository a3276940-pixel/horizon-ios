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
}

/// Whether `word` (a command's first word) is one of these commands, with its module on.
pub(in crate::game) fn handles(word: &str) -> bool {
    with_state(|s| match word {
        "carpet" => s.carpet.is_some(),
        "alternatecurrent" => s.ac.is_some(),
        _ => false,
    })
    .unwrap_or(false)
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
    out
}

/// Marks the argument nodes whose completions come from the server (`SuggestionProviders.
/// ASK_SERVER`) in the tree `command_tree` made.
pub(in crate::game) fn mark_suggestions(tree: &mut Value) {
    const PATHS: [&[&str]; 7] = [
        &["carpet", "list", "tag"],
        &["carpet", "removeDefault", "rule"],
        &["carpet", "setDefault", "rule"],
        &["carpet", "setDefault", "rule", "value"],
        &["carpet", "rule"],
        &["carpet", "rule", "value"],
        &["alternatecurrent", "updateOrder", "updateOrder"],
    ];
    for path in PATHS {
        let mut node = Some(&mut *tree);
        for name in path {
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
    let (start, mut list) = with_state(|s| match word {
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
        _ => None,
    })??;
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
}

fn run(game: &mut Game, line: &str, permission: u8) -> bool {
    let (word, args) = split(line);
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
            Some("carpet,carpet-tis,shulkerfix,alternate-current"),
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
        std::fs::remove_dir_all(&dir).ok();
    }
}
