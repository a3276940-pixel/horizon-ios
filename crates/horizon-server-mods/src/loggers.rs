//! Carpet's `/log` logger registry (`carpet.logging.LoggerRegistry`), its chat command
//! (`carpet.commands.LogCommand`) and the HUD lines `carpet.logging.HUDController` builds,
//! ported as pure state and logic.
//!
//! The built-in loggers are registered in Carpet 1.4.169's order. A player's subscription is
//! a logger name plus an option (the logger's default when none is given; the empty string
//! for the optionless loggers `tps` and `packets`). Disconnecting keeps a player's
//! subscriptions, as Carpet's `subscribedOfflinePlayers` does.

use std::collections::{BTreeMap, BTreeSet};

use crate::counters::{Counters, color_index, format_brief};
use crate::messenger::{Click, Field, Message, Piece, Style, c, parse_style};

/// Where a logger's output goes: an overlay line or chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoggerKind {
    Hud,
    Chat,
}

/// One registered logger (`carpet.logging.Logger` metadata).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggerDef {
    /// The `/log` name, case-sensitive.
    pub name: &'static str,
    pub kind: LoggerKind,
    /// The option used when subscribing without one (`None` for optionless loggers).
    pub default_option: Option<&'static str>,
    /// The suggested options; empty for optionless loggers.
    pub options: &'static [&'static str],
    /// Whether an option must be one of `options` (`isOptionValid` with `strictOptions`).
    pub strict_options: bool,
}

const NO_OPTIONS: &[&str] = &[];
const MOBCAP_OPTIONS: &[&str] = &["dynamic", "overworld", "nether", "end"];
const BRIEF_FULL_OPTIONS: &[&str] = &["brief", "full"];
const PATHFINDING_OPTIONS: &[&str] = &["2", "5", "10"];

/// `DyeColor` names: the options of the `counter` HUD logger.
const COUNTER_OPTIONS: &[&str] = &[
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// Carpet 1.4.169's built-in loggers in registration order.
pub const LOGGERS: &[LoggerDef] = &[
    LoggerDef {
        name: "tps",
        kind: LoggerKind::Hud,
        default_option: None,
        options: NO_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "packets",
        kind: LoggerKind::Hud,
        default_option: None,
        options: NO_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "counter",
        kind: LoggerKind::Hud,
        default_option: Some("white"),
        options: COUNTER_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "mobcaps",
        kind: LoggerKind::Hud,
        default_option: Some("dynamic"),
        options: MOBCAP_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "tnt",
        kind: LoggerKind::Chat,
        default_option: Some("brief"),
        options: BRIEF_FULL_OPTIONS,
        strict_options: true,
    },
    LoggerDef {
        name: "projectiles",
        kind: LoggerKind::Chat,
        default_option: Some("brief"),
        options: BRIEF_FULL_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "fallingBlocks",
        kind: LoggerKind::Chat,
        default_option: Some("brief"),
        options: BRIEF_FULL_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "pathfinding",
        kind: LoggerKind::Chat,
        default_option: Some("20"),
        options: PATHFINDING_OPTIONS,
        strict_options: false,
    },
    LoggerDef {
        name: "explosions",
        kind: LoggerKind::Chat,
        default_option: Some("brief"),
        options: BRIEF_FULL_OPTIONS,
        strict_options: true,
    },
];

/// The logger named `name` (case-sensitive), if any.
pub fn def(name: &str) -> Option<&'static LoggerDef> {
    LOGGERS.iter().find(|logger| logger.name == name)
}

/// Every logger name, sorted alphabetically (`LogCommand.listLogs`).
pub fn logger_names_sorted() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = LOGGERS.iter().map(|logger| logger.name).collect();
    names.sort_unstable();
    names
}

/// `Logger.isOptionValid(option)`: strict loggers take only a listed option; non-strict
/// loggers take any option.
pub fn is_option_valid(def: &LoggerDef, option: &str) -> bool {
    !def.strict_options || def.options.contains(&option)
}

/// The logger registry: who is online (by scoreboard name) and each player's subscriptions
/// (player -> logger -> option), including offline players' retained subscriptions.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    pub online: BTreeSet<String>,
    pub subscriptions: BTreeMap<String, BTreeMap<String, String>>,
}

impl Registry {
    /// `onPlayerConnect`: the player is online; on a first join, `default_loggers` (comma
    /// separated `name` or `name option` entries) subscribes them to each known logger with a
    /// valid option. Unknown loggers and invalid options are ignored.
    pub fn on_player_connect(&mut self, name: &str, first_time: bool, default_loggers: &str) {
        self.online.insert(name.to_owned());
        if !first_time {
            return;
        }
        for entry in default_loggers.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let (log, option) = match entry.split_once(' ') {
                Some((log, option)) => (log.trim(), Some(option.trim())),
                None => (entry, None),
            };
            let Some(logger) = def(log) else {
                continue;
            };
            let option = option.filter(|option| !option.is_empty());
            if let Some(option) = option
                && !is_option_valid(logger, option)
            {
                continue;
            }
            let _ = self.subscribe(name, log, option);
        }
    }

    /// `onPlayerDisconnect`: the player goes offline; subscriptions are kept.
    pub fn on_player_disconnect(&mut self, name: &str) {
        self.online.remove(name);
    }

    /// `subscribePlayer`: subscribes `player` to `log`. With `None` the logger's default
    /// option is stored (empty for loggers without one); a supplied option is checked against
    /// strict loggers and rejected with `Invalid option: ..` otherwise.
    pub fn subscribe(
        &mut self,
        player: &str,
        log: &str,
        option: Option<&str>,
    ) -> Result<(), String> {
        let Some(logger) = def(log) else {
            return Err(format!("Unknown logger: {log}"));
        };
        if let Some(option) = option
            && !is_option_valid(logger, option)
        {
            return Err(format!("Invalid option: {option}"));
        }
        let option = option.or(logger.default_option).unwrap_or("").to_owned();
        self.subscriptions
            .entry(player.to_owned())
            .or_default()
            .insert(log.to_owned(), option);
        Ok(())
    }

    /// `unsubscribePlayer`: drops one subscription; true if one was there. A player's map is
    /// removed once empty.
    pub fn unsubscribe(&mut self, player: &str, log: &str) -> bool {
        let Some(subs) = self.subscriptions.get_mut(player) else {
            return false;
        };
        let removed = subs.remove(log).is_some();
        if subs.is_empty() {
            self.subscriptions.remove(player);
        }
        removed
    }

    /// `unsubFromAll`: drops every subscription of `player`.
    pub fn unsubscribe_all(&mut self, player: &str) {
        self.subscriptions.remove(player);
    }

    /// `toggleSubscription`: subscribes with the logger's default option, or unsubscribes
    /// when already subscribed. Returns whether the player is subscribed afterwards.
    pub fn toggle(&mut self, player: &str, log: &str) -> Result<bool, String> {
        if def(log).is_none() {
            return Err(format!("Unknown logger: {log}"));
        }
        if self.is_subscribed(player, log) {
            self.unsubscribe(player, log);
            Ok(false)
        } else {
            self.subscribe(player, log, None)?;
            Ok(true)
        }
    }

    /// Every subscription of `player` (online or offline), logger -> option.
    pub fn subscriptions(&self, player: &str) -> Option<&BTreeMap<String, String>> {
        self.subscriptions.get(player)
    }

    /// Whether `player` is subscribed to `log`.
    pub fn is_subscribed(&self, player: &str, log: &str) -> bool {
        self.subscriptions
            .get(player)
            .is_some_and(|subs| subs.contains_key(log))
    }

    /// The option stored for `player`'s subscription to `log`, if subscribed.
    pub fn subscribed_option(&self, player: &str, log: &str) -> Option<&str> {
        self.subscriptions
            .get(player)
            .and_then(|subs| subs.get(log))
            .map(String::as_str)
    }

    /// Online players subscribed to `log`, sorted by name.
    pub fn online_subscribers(&self, log: &str) -> Vec<&str> {
        self.online
            .iter()
            .filter(|player| self.is_subscribed(player.as_str(), log))
            .map(String::as_str)
            .collect()
    }

    /// The `(player, option)` pairs of the online subscribers of `log`, sorted by player
    /// name. Offline players' retained subscriptions are left out, as Carpet's chat loggers
    /// only send to online subscribers.
    pub fn subscriber_options(&self, log: &str) -> Vec<(String, String)> {
        self.online_subscribers(log)
            .into_iter()
            .map(|player| {
                let option = self.subscribed_option(player, log).unwrap_or("").to_owned();
                (player.to_owned(), option)
            })
            .collect()
    }
}

/// The result of a `/log` command: chat lines for the source, and the players whose HUD
/// overlay should be cleared (they unsubscribed from a HUD logger or from all loggers).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub lines: Vec<Message>,
    pub clear_hud: Vec<String>,
}

/// Runs `/log` (`carpet.commands.LogCommand`): `source` is the executing player's name, or
/// `None` for the console, and `args` is the text after `log`.
///
/// Command shapes, as in Carpet's Brigadier tree (logger names are case-sensitive; an option
/// may be quoted to keep spaces):
/// - `""`: list the loggers (players only);
/// - `clear [player]`: unsubscribe `player` (or the source) from every logger;
/// - `<log>`: toggle `<log>` for the source;
/// - `<log> clear`: unsubscribe the source from `<log>`;
/// - `<log> <option> [player]`: subscribe the source (or `player`) to `<log>` with `option`.
///
/// Anything else is the red `Incorrect argument for command` line. As in Carpet, toggling
/// checks the player before the logger name; subscribing checks the logger, then the player,
/// then the option.
pub fn execute(registry: &mut Registry, source: Option<&str>, args: &str) -> Outcome {
    let tokens = split_args(args);
    match tokens.as_slice() {
        [] => list(registry, source),
        [first, rest @ ..] if first.as_str() == "clear" => match rest {
            [] => clear_all(registry, source, source),
            [player] => clear_all(registry, source, Some(player.as_str())),
            _ => syntax_error(),
        },
        [log, rest @ ..] => match rest {
            [] => toggle(registry, source, log),
            [command] if command.as_str() == "clear" => unsub_from_logger(registry, source, log),
            [option] => subscribe(registry, source, log, option, None),
            [option, player] => subscribe(registry, source, log, option, Some(player.as_str())),
            _ => syntax_error(),
        },
    }
}

/// Splits command arguments on whitespace; a double-quoted token keeps its spaces and the
/// quotes are dropped (`StringArgumentType.string()`).
fn split_args(args: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quoted = false;
    for ch in args.chars() {
        if quoted {
            if ch == '"' {
                quoted = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            quoted = true;
            in_token = true;
        } else if ch.is_whitespace() {
            if in_token {
                tokens.push(std::mem::take(&mut current));
                in_token = false;
            }
        } else {
            current.push(ch);
            in_token = true;
        }
    }
    if in_token || quoted {
        tokens.push(current);
    }
    tokens
}

fn no_player() -> Outcome {
    Outcome {
        lines: vec![c(["r No player specified"])],
        clear_hud: Vec::new(),
    }
}

fn unknown_logger(log: &str) -> Outcome {
    Outcome {
        lines: vec![c(["r Unknown logger: ".to_owned(), format!("rb {log}")])],
        clear_hud: Vec::new(),
    }
}

fn invalid_option(option: &str) -> Outcome {
    Outcome {
        lines: vec![c(["r Invalid option: ".to_owned(), format!("rb {option}")])],
        clear_hud: Vec::new(),
    }
}

fn syntax_error() -> Outcome {
    Outcome {
        lines: vec![c(["r Incorrect argument for command"])],
        clear_hud: Vec::new(),
    }
}

fn list(registry: &Registry, source: Option<&str>) -> Outcome {
    let Some(player) = source else {
        return Outcome {
            lines: vec![c(["w For players only"])],
            clear_hud: Vec::new(),
        };
    };
    let subs = registry.subscriptions(player);
    let mut lines = vec![
        c(["w _____________________"]),
        c(["w Available logging options:"]),
    ];
    for lname in logger_names_sorted() {
        let Some(logger) = def(lname) else {
            continue;
        };
        let subscribed = subs.is_some_and(|map| map.contains_key(lname));
        let color = if subscribed { "w" } else { "g" };
        let mut fields: Vec<Field> = vec![format!("w  - {lname}: ").into()];
        if logger.options.is_empty() {
            if subscribed {
                fields.push("l Subscribed ".into());
            } else {
                fields.push(format!("{color} [Subscribe] ").into());
                fields.push(format!("^w subscribe to {lname}").into());
                fields.push(format!("!/log {lname}").into());
            }
        } else {
            let option = subs.and_then(|map| map.get(lname));
            for &opt in logger.options {
                let matched = option.is_some_and(|option| option.eq_ignore_ascii_case(opt));
                if matched {
                    fields.push(format!("l [{opt}] ").into());
                } else {
                    fields.push(format!("{color} [{opt}] ").into());
                    fields.push(format!("^w subscribe to {lname} {opt}").into());
                    fields.push(format!("!/log {lname} {opt}").into());
                }
            }
        }
        if subscribed {
            fields.push("nb [X]".into());
            fields.push("^w Click to unsubscribe".into());
            fields.push(format!("!/log {lname}").into());
        }
        lines.push(c(fields));
    }
    Outcome {
        lines,
        clear_hud: Vec::new(),
    }
}

fn clear_all(registry: &mut Registry, source: Option<&str>, player: Option<&str>) -> Outcome {
    let Some(target) = player.or(source) else {
        return no_player();
    };
    if !registry.online.contains(target) {
        return no_player();
    }
    registry.unsubscribe_all(target);
    Outcome {
        lines: vec![c(["gi Unsubscribed from all logs"])],
        clear_hud: vec![target.to_owned()],
    }
}

fn unsub_from_logger(registry: &mut Registry, source: Option<&str>, log: &str) -> Outcome {
    let Some(target) = source else {
        return no_player();
    };
    let Some(logger) = def(log) else {
        return unknown_logger(log);
    };
    if !registry.online.contains(target) {
        return no_player();
    }
    registry.unsubscribe(target, log);
    let clear_hud = if logger.kind == LoggerKind::Hud {
        vec![target.to_owned()]
    } else {
        Vec::new()
    };
    Outcome {
        lines: vec![c([format!("gi Unsubscribed from {log}")])],
        clear_hud,
    }
}

fn toggle(registry: &mut Registry, source: Option<&str>, log: &str) -> Outcome {
    let Some(target) = source else {
        return no_player();
    };
    if !registry.online.contains(target) {
        return no_player();
    }
    let Some(logger) = def(log) else {
        return unknown_logger(log);
    };
    let Ok(now_subscribed) = registry.toggle(target, log) else {
        return unknown_logger(log);
    };
    let clear_hud = if !now_subscribed && logger.kind == LoggerKind::Hud {
        vec![target.to_owned()]
    } else {
        Vec::new()
    };
    let verb = if now_subscribed {
        "subscribed to"
    } else {
        "unsubscribed from"
    };
    let line = c([format!("gi {target} {verb} {log}.")]);
    Outcome {
        lines: vec![line],
        clear_hud,
    }
}

fn subscribe(
    registry: &mut Registry,
    source: Option<&str>,
    log: &str,
    option: &str,
    player: Option<&str>,
) -> Outcome {
    let Some(logger) = def(log) else {
        return unknown_logger(log);
    };
    let Some(target) = player.or(source) else {
        return no_player();
    };
    if !registry.online.contains(target) {
        return no_player();
    }
    if !is_option_valid(logger, option) {
        return invalid_option(option);
    }
    if let Err(message) = registry.subscribe(target, log, Some(option)) {
        return Outcome {
            lines: vec![c([format!("r {message}")])],
            clear_hud: Vec::new(),
        };
    }
    Outcome {
        lines: vec![c([format!("gi Subscribed to {log}({option})")])],
        clear_hud: Vec::new(),
    }
}

/// Carpet's HUD heatmap colour letter for `actual` against `reference`: gray `g` below zero,
/// then dark green `e`, yellow `y`, red `r` and light purple `m` at 0, 50%, 80% and 100%.
pub fn heatmap_color(actual: f64, reference: f64) -> &'static str {
    let mut color = "g";
    if actual >= 0.0 {
        color = "e";
    }
    if actual > 0.5 * reference {
        color = "y";
    }
    if actual > 0.8 * reference {
        color = "r";
    }
    if actual > reference {
        color = "m";
    }
    color
}

/// The `tps` HUD logger's line: TPS and MSPT, coloured by the MSPT heatmap against
/// `mspt_reference`.
pub fn tps_message(tps: f64, mspt: f64, mspt_reference: f64) -> Message {
    let color = heatmap_color(mspt, mspt_reference);
    c([
        "g TPS: ".to_owned(),
        format!("{color} {tps:.1}"),
        "g  MSPT: ".to_owned(),
        format!("{color} {mspt:.1}"),
    ])
}

/// The `counter` HUD logger's lines: `colors` is its comma-separated option (Carpet's
/// default is `white`), each name a dye colour; unknown names are skipped.
pub fn counter_hud_messages(
    counters: &Counters,
    colors: &str,
    game_time: i64,
    now_millis: u128,
) -> Vec<Message> {
    let mut messages = Vec::new();
    for name in colors.split(',') {
        if let Some(color) = color_index(name) {
            messages.extend(format_brief(
                &counters.channels[color],
                color,
                game_time,
                now_millis,
                false,
            ));
        }
    }
    messages
}

/// The `packets` HUD logger's line: network totals in and out.
pub fn packets_message(total_in: u64, total_out: u64) -> Message {
    c([format!("w I/{total_in} O/{total_out}")])
}

/// The `mobcaps` HUD line for an already-built compact mob-cap string (Carpet/MiniHUD's
/// comma-separated `count/cap` list) as a white HUD piece.
pub fn mobcaps_message(text: &str) -> Message {
    c([format!("w {text}")])
}

/// Joins HUD/log lines with literal newlines, as `HUDController.addMessage` does: Carpet's
/// `Messenger.c(components)` with an unstyled `Component.literal("\n")` between lines.
pub fn footer_message(messages: &[Message]) -> Message {
    let mut out = Message::default();
    for (i, message) in messages.iter().enumerate() {
        if i > 0 {
            out.0.push(Piece {
                text: "\n".to_owned(),
                style: Style::default(),
                click: None,
                hover: None,
            });
        }
        out.0.extend_from_slice(&message.0);
    }
    out
}

/// Another name for [`footer_message`].
pub fn footer_join(messages: &[Message]) -> Message {
    footer_message(messages)
}

/// Whether the HUD should refresh on this tick (`HUDController.tick` updates every
/// `interval` ticks; an interval of 0 never updates).
pub fn should_update_hud(tick_count: u64, interval: u64) -> bool {
    interval != 0 && tick_count % interval == 0
}

/// A styled piece with no click or hover event. `style` uses the [`c`] style letters.
fn label_piece(style: &str, text: impl Into<String>) -> Piece {
    Piece {
        text: text.into(),
        style: parse_style(style),
        click: None,
        hover: None,
    }
}

/// One coordinate vector as `[ x, y, z ]`, with `decimals` fixed decimal places (1 for brief
/// lines, 6 for full lines). Each coordinate piece carries an `x`/`y`/`z` hover label.
fn dbl_pieces(style: &str, p: [f64; 3], decimals: usize) -> Vec<Piece> {
    const AXES: [&str; 3] = ["x", "y", "z"];
    let mut pieces = vec![label_piece(style, "[ ")];
    for (axis, &value) in p.iter().enumerate() {
        if axis > 0 {
            pieces.push(label_piece(style, ", "));
        }
        let text = match decimals {
            1 => format!("{value:.1}"),
            _ => format!("{value:.6}"),
        };
        let mut piece = label_piece(style, text);
        let axis_name = AXES[axis];
        piece.hover = Some(c([format!("w {axis_name}")]));
        pieces.push(piece);
    }
    pieces.push(label_piece(style, " ]"));
    pieces
}

/// `dblt`: a coordinate vector with one decimal (`TNTLogHelper` brief lines, trajectory
/// `full` lines, explosion impacts).
fn dblt_pieces(style: &str, p: [f64; 3]) -> Vec<Piece> {
    dbl_pieces(style, p, 1)
}

/// `dblf`: a coordinate vector with six decimals (`TNTLogHelper` full lines).
fn dblf_pieces(style: &str, p: [f64; 3]) -> Vec<Piece> {
    dbl_pieces(style, p, 6)
}

/// Carpet's `tnt` logger (`TNTLogHelper`): `brief` prints the primed position, primed motion
/// and explosion position with one decimal (`P [ .. ]  [ .. ]  E [ .. ]`); any other option
/// (`full`) prefixes the event count and game tick (`#1 @100 : `) and prints six decimals.
pub fn tnt_messages(
    option: &str,
    count: u32,
    game_time: i64,
    primed_pos: [f64; 3],
    primed_motion: [f64; 3],
    explode_pos: [f64; 3],
) -> Vec<Message> {
    let (mut pieces, pos, motion, explode): (Vec<Piece>, Vec<Piece>, Vec<Piece>, Vec<Piece>) =
        if option == "brief" {
            (
                vec![label_piece("l", "P ")],
                dblt_pieces("l", primed_pos),
                dblt_pieces("l", primed_motion),
                dblt_pieces("r", explode_pos),
            )
        } else {
            (
                vec![
                    label_piece("r", format!("#{count} ")),
                    label_piece("m", format!("@{game_time} ")),
                    label_piece("g", ": "),
                    label_piece("l", "P "),
                ],
                dblf_pieces("l", primed_pos),
                dblf_pieces("l", primed_motion),
                dblf_pieces("r", explode_pos),
            )
        };
    pieces.extend(pos);
    pieces.push(label_piece("w", "  "));
    pieces.extend(motion);
    pieces.push(label_piece("w", "  "));
    pieces.push(label_piece("r", "E "));
    pieces.extend(explode);
    vec![Message(pieces)]
}

/// One sample of a projectile or falling block trajectory (`TrajectoryLogHelper`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrajectoryPoint {
    pub pos: [f64; 3],
    pub motion: [f64; 3],
}

/// Carpet's `projectiles` / `fallingBlocks` logger (`TrajectoryLogHelper`).
///
/// `brief` starts with an empty chat line, then sends the points in chunks of at most 20:
/// each point is two white pieces, `"  "` and a clickable `"x"` whose hover shows `Tick`,
/// the six-decimal position and motion, and whose click suggests `/tp @s x y z`.
///
/// `full` starts with `---------`, then has one line per point (index is the tick within the
/// trajectory, starting at 0):
/// `tick:   0 pos [ 0.0, 64.0, 0.0 ]   mot [ 0.0, 0.0, 0.0 ]`.
pub fn trajectory_messages(option: &str, points: &[TrajectoryPoint]) -> Vec<Message> {
    if option == "brief" {
        let mut messages = vec![Message::default()];
        for (chunk_index, chunk) in points.chunks(20).enumerate() {
            let mut pieces = Vec::new();
            for (offset, point) in chunk.iter().enumerate() {
                let index = chunk_index * 20 + offset;
                pieces.push(label_piece("w", "  "));
                let mut mark = label_piece("w", "x");
                mark.hover = Some(c([format!(
                    "w Tick: {index}\nx: {:.6}\ny: {:.6}\nz: {:.6}\n------------\nmx: {:.6}\nmy: {:.6}\nmz: {:.6}",
                    point.pos[0],
                    point.pos[1],
                    point.pos[2],
                    point.motion[0],
                    point.motion[1],
                    point.motion[2],
                )]));
                mark.click = Some(Click::Suggest(format!(
                    "/tp @s {:.1} {:.1} {:.1}",
                    point.pos[0], point.pos[1], point.pos[2]
                )));
                pieces.push(mark);
            }
            messages.push(Message(pieces));
        }
        messages
    } else {
        let mut messages = vec![c(["w ---------"])];
        for (index, point) in points.iter().enumerate() {
            let mut pieces = vec![
                label_piece("w", "tick: "),
                label_piece("w", format!("{index:3}")),
                label_piece("w", " pos "),
            ];
            pieces.extend(dblt_pieces("w", point.pos));
            pieces.push(label_piece("w", "   mot "));
            pieces.extend(dblt_pieces("w", point.motion));
            messages.push(Message(pieces));
        }
        messages
    }
}

/// The particle line the `pathfinding` logger draws for one path (`PathfindingVisualizer`):
/// the points along the path, the dust colour, and whether the path succeeded.
#[derive(Clone, Debug, PartialEq)]
pub struct PathParticleLine {
    pub points: Vec<[f64; 3]>,
    pub dust: [f32; 3],
    pub happy: bool,
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// The `pathfinding` logger's minimum path duration in milliseconds (`option` is an unsigned
/// integer; unparseable options produce no particle line).
///
/// A line is skipped when the path took less than the minimum, or when the viewer is more
/// than `sqrt(1000)` blocks from both the entity and the target. The dust colour is yellow
/// for `elapsed / max(min, 1) < 2`, orange below `4`, and red otherwise. Points run along the
/// straight line from `entity_pos` to `target_pos` in steps of at most 5 blocks, including
/// both endpoints; an entity already at the target yields one point.
pub fn pathfinding_line(
    option: &str,
    elapsed_ms: f64,
    successful: bool,
    entity_pos: [f64; 3],
    target_pos: [f64; 3],
    viewer_pos: [f64; 3],
) -> Option<PathParticleLine> {
    let min_ms: u64 = option.parse().ok()?;
    let min_ms = min_ms as f64;
    if elapsed_ms < min_ms {
        return None;
    }
    if distance_sq(viewer_pos, entity_pos) > 1000.0
        && distance_sq(viewer_pos, target_pos) > 1000.0
    {
        return None;
    }
    let ratio = elapsed_ms / min_ms.max(1.0);
    let dust: [f32; 3] = if ratio < 2.0 {
        [1.0, 1.0, 0.0]
    } else if ratio < 4.0 {
        [1.0, 0.65, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let points = if entity_pos == target_pos {
        vec![entity_pos]
    } else {
        let length = distance_sq(entity_pos, target_pos).sqrt();
        let segments = ((length / 5.0).ceil() as usize).max(1);
        (0..=segments)
            .map(|i| {
                let t = i as f64 / segments as f64;
                [
                    entity_pos[0] + (target_pos[0] - entity_pos[0]) * t,
                    entity_pos[1] + (target_pos[1] - entity_pos[1]) * t,
                    entity_pos[2] + (target_pos[2] - entity_pos[2]) * t,
                ]
            })
            .collect()
    };
    Some(PathParticleLine {
        points,
        dust,
        happy: successful,
    })
}

/// One entity pushed by an explosion (`ExplosionLogHelper`). Identical impacts (same
/// entity, position and push) are grouped by [`explosion_messages`].
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionImpact {
    pub entity: String,
    pub pos: [f64; 3],
    pub push: [f64; 3],
    pub is_tnt: bool,
}

/// One explosion event for the `explosions` logger. `count` numbers the event within the
/// current game tick's log; `new_game_tick` marks the first event of a tick and adds the
/// `tick : <game_time>` line.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionEvent {
    pub game_time: i64,
    pub center: [f64; 3],
    pub power: f32,
    pub fire: bool,
    pub interaction: String,
    pub affects_blocks: bool,
    pub new_game_tick: bool,
    pub count: u32,
    pub impacts: Vec<ExplosionImpact>,
}

fn explosion_header(event: &ExplosionEvent) -> Vec<Piece> {
    let mut pieces = vec![
        label_piece("d", format!("#{}", event.count)),
        label_piece("gb", " -> "),
    ];
    pieces.extend(dblt_pieces("l", event.center));
    pieces
}

fn format_power(power: f32) -> String {
    if power.fract() == 0.0 {
        format!("{power:.1}")
    } else {
        power.to_string()
    }
}

/// Carpet's `explosions` logger (`ExplosionLogHelper`).
///
/// A new game tick starts with a bold `tick : <game_time>` line. `brief` follows with one
/// line, `#<count> -> [ x, y, z ]  (affects blocks)` (or `(doesn't affect blocks)`). `full`
/// prints the header without the suffix, then the block/fire flags, `power <power>`,
/// `destruction <interaction>`, `affected entities`, and either `None` or one line per
/// impact: `  - [ x, y, z ]  dV [ dx, dy, dz ]  <entity>` (a TNT entity at the centre gets a
/// red `  - TNT ` prefix and red position instead). Impacts identical in `(pos, entity,
/// push)` are grouped in order of first appearance, as Carpet's
/// `EntityChangedStatusWithCount`; a group of more than one gets a ` (<count>)` suffix after
/// the entity name.
pub fn explosion_messages(option: &str, event: &ExplosionEvent) -> Vec<Message> {
    let mut messages = Vec::new();
    if event.new_game_tick {
        let game_time = event.game_time;
        messages.push(c(["wb tick : ".to_owned(), format!("d {game_time}")]));
    }
    if option == "brief" {
        let mut pieces = explosion_header(event);
        pieces.push(label_piece(
            "m",
            if event.affects_blocks {
                "  (affects blocks)"
            } else {
                "  (doesn't affect blocks)"
            },
        ));
        messages.push(Message(pieces));
        return messages;
    }
    messages.push(Message(explosion_header(event)));
    messages.push(c([if event.affects_blocks {
        "w affects blocks"
    } else {
        "w doesn't affect blocks"
    }]));
    messages.push(c([if event.fire {
        "w creates fire"
    } else {
        "w doesn't create fire"
    }]));
    let power = format_power(event.power);
    messages.push(c([format!("w power {power}")]));
    let interaction = &event.interaction;
    messages.push(c([format!("w destruction {interaction}")]));
    messages.push(c(["w affected entities"]));
    if event.impacts.is_empty() {
        messages.push(c(["w None"]));
    } else {
        let mut grouped: Vec<(&ExplosionImpact, usize)> = Vec::new();
        for impact in &event.impacts {
            // Carpet's `EntityChangedStatusWithCount` key: `(pos, type, accel)`.
            if let Some(index) = grouped.iter().position(|(seen, _)| {
                seen.entity == impact.entity && seen.pos == impact.pos && seen.push == impact.push
            }) {
                grouped[index].1 += 1;
            } else {
                grouped.push((impact, 1));
            }
        }
        for (impact, count) in grouped {
            let tnt_at_center = impact.pos == event.center && impact.is_tnt;
            let mut pieces = vec![label_piece(
                if tnt_at_center { "r" } else { "w" },
                if tnt_at_center { "  - TNT " } else { "  - " },
            )];
            pieces.extend(dblt_pieces(
                if tnt_at_center { "r" } else { "w" },
                impact.pos,
            ));
            pieces.push(label_piece("w", "  dV "));
            pieces.extend(dblt_pieces("d", impact.push));
            let entity = impact.entity.as_str();
            let suffix = if count > 1 {
                format!(" ({count})")
            } else {
                String::new()
            };
            pieces.push(label_piece("w", format!("  {entity}{suffix}")));
            messages.push(Message(pieces));
        }
    }
    messages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messenger::{Click, color};

    fn plains(lines: &[Message]) -> Vec<String> {
        lines.iter().map(|m| m.plain()).collect()
    }

    fn find<'a>(message: &'a Message, text: &str) -> &'a Piece {
        message
            .0
            .iter()
            .find(|piece| piece.text == text)
            .unwrap_or_else(|| panic!("no piece {text:?} in {:?}", message.plain()))
    }

    fn registry_with_alice() -> Registry {
        let mut registry = Registry::default();
        registry.on_player_connect("alice", false, "");
        registry
    }

    #[test]
    fn logger_defs_in_registration_order() {
        let names: Vec<&str> = LOGGERS.iter().map(|logger| logger.name).collect();
        assert_eq!(
            names,
            vec![
                "tps",
                "packets",
                "counter",
                "mobcaps",
                "tnt",
                "projectiles",
                "fallingBlocks",
                "pathfinding",
                "explosions",
            ]
        );
        let tps = def("tps").unwrap();
        assert_eq!(tps.kind, LoggerKind::Hud);
        assert_eq!(tps.default_option, None);
        assert!(tps.options.is_empty());
        assert!(!tps.strict_options);
        let packets = def("packets").unwrap();
        assert_eq!(packets.kind, LoggerKind::Hud);
        assert_eq!(packets.default_option, None);
        assert!(packets.options.is_empty());
        assert!(!packets.strict_options);
        let counter = def("counter").unwrap();
        assert_eq!(counter.kind, LoggerKind::Hud);
        assert_eq!(counter.default_option, Some("white"));
        assert_eq!(counter.options, &crate::counters::COLORS[..]);
        assert!(!counter.strict_options);
        let mobcaps = def("mobcaps").unwrap();
        assert_eq!(mobcaps.kind, LoggerKind::Hud);
        assert_eq!(mobcaps.default_option, Some("dynamic"));
        assert_eq!(mobcaps.options, &["dynamic", "overworld", "nether", "end"]);
        assert!(!mobcaps.strict_options);
        let tnt = def("tnt").unwrap();
        assert_eq!(tnt.kind, LoggerKind::Chat);
        assert_eq!(tnt.default_option, Some("brief"));
        assert_eq!(tnt.options, &["brief", "full"]);
        assert!(tnt.strict_options);
        let projectiles = def("projectiles").unwrap();
        assert_eq!(projectiles.kind, LoggerKind::Chat);
        assert_eq!(projectiles.default_option, Some("brief"));
        assert_eq!(projectiles.options, &["brief", "full"]);
        assert!(!projectiles.strict_options);
        let falling = def("fallingBlocks").unwrap();
        assert_eq!(falling.kind, LoggerKind::Chat);
        assert_eq!(falling.default_option, Some("brief"));
        assert_eq!(falling.options, &["brief", "full"]);
        assert!(!falling.strict_options);
        let pathfinding = def("pathfinding").unwrap();
        assert_eq!(pathfinding.kind, LoggerKind::Chat);
        assert_eq!(pathfinding.default_option, Some("20"));
        assert_eq!(pathfinding.options, &["2", "5", "10"]);
        assert!(!pathfinding.strict_options);
        let explosions = def("explosions").unwrap();
        assert_eq!(explosions.kind, LoggerKind::Chat);
        assert_eq!(explosions.default_option, Some("brief"));
        assert_eq!(explosions.options, &["brief", "full"]);
        assert!(explosions.strict_options);
        assert!(def("unknown").is_none());
        assert!(def("TNT").is_none());
        assert!(def("").is_none());
    }

    #[test]
    fn strict_and_non_strict_options() {
        let tnt = def("tnt").unwrap();
        assert!(is_option_valid(tnt, "brief"));
        assert!(is_option_valid(tnt, "full"));
        assert!(!is_option_valid(tnt, "Brief"));
        assert!(!is_option_valid(tnt, "bogus"));
        assert!(!is_option_valid(tnt, ""));
        let explosions = def("explosions").unwrap();
        assert!(is_option_valid(explosions, "brief"));
        assert!(!is_option_valid(explosions, "loud"));
        let projectiles = def("projectiles").unwrap();
        assert!(is_option_valid(projectiles, "brief"));
        assert!(is_option_valid(projectiles, "anything"));
        let tps = def("tps").unwrap();
        assert!(is_option_valid(tps, "anything"));
    }

    #[test]
    fn logger_names_sorted_alphabetically() {
        assert_eq!(
            logger_names_sorted(),
            vec![
                "counter",
                "explosions",
                "fallingBlocks",
                "mobcaps",
                "packets",
                "pathfinding",
                "projectiles",
                "tnt",
                "tps",
            ]
        );
    }

    #[test]
    fn connect_first_time_subscribes_defaults() {
        let mut registry = Registry::default();
        registry.on_player_connect(
            "alice",
            true,
            "tps, mobcaps dynamic,counter red, unknown, tnt bogus, pathfinding 20",
        );
        assert!(registry.online.contains("alice"));
        assert!(registry.is_subscribed("alice", "tps"));
        assert_eq!(registry.subscribed_option("alice", "tps"), Some(""));
        assert!(registry.is_subscribed("alice", "mobcaps"));
        assert_eq!(
            registry.subscribed_option("alice", "mobcaps"),
            Some("dynamic")
        );
        assert_eq!(registry.subscribed_option("alice", "counter"), Some("red"));
        assert_eq!(
            registry.subscribed_option("alice", "pathfinding"),
            Some("20")
        );
        // A strict logger's invalid option is ignored.
        assert!(!registry.is_subscribed("alice", "tnt"));
        assert_eq!(registry.subscriptions("alice").map(|s| s.len()), Some(4));

        let mut registry = Registry::default();
        registry.on_player_connect("bob", true, "counter,tps,mobcaps");
        assert_eq!(registry.subscribed_option("bob", "counter"), Some("white"));
        assert_eq!(
            registry.subscribed_option("bob", "mobcaps"),
            Some("dynamic")
        );
        assert!(registry.is_subscribed("bob", "tps"));
        assert_eq!(registry.subscriptions("bob").map(|s| s.len()), Some(3));

        let mut registry = Registry::default();
        registry.on_player_connect("carol", true, "tnt,explosions full");
        assert_eq!(registry.subscribed_option("carol", "tnt"), Some("brief"));
        assert_eq!(
            registry.subscribed_option("carol", "explosions"),
            Some("full")
        );
    }

    #[test]
    fn connect_not_first_time_and_empty_defaults() {
        let mut registry = Registry::default();
        registry.on_player_connect("alice", false, "tps,mobcaps");
        assert!(registry.online.contains("alice"));
        assert!(registry.subscriptions("alice").is_none());
        assert!(!registry.is_subscribed("alice", "tps"));
        let mut registry = Registry::default();
        registry.on_player_connect("bob", true, "");
        assert!(registry.online.contains("bob"));
        assert!(registry.subscriptions("bob").is_none());
        registry.on_player_connect("bob", true, " , ");
        assert!(registry.subscriptions("bob").is_none());
    }

    #[test]
    fn subscribe_validates_and_uses_default() {
        let mut registry = registry_with_alice();
        assert_eq!(
            registry.subscribe("alice", "nope", None),
            Err("Unknown logger: nope".to_owned())
        );
        assert_eq!(
            registry.subscribe("alice", "tnt", Some("bogus")),
            Err("Invalid option: bogus".to_owned())
        );
        assert_eq!(
            registry.subscribe("alice", "tnt", Some("Brief")),
            Err("Invalid option: Brief".to_owned())
        );
        assert!(registry.subscriptions("alice").is_none());
        assert!(registry.subscribe("alice", "tnt", Some("full")).is_ok());
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("full"));
        // Non-strict loggers accept any option.
        assert!(
            registry
                .subscribe("alice", "projectiles", Some("weird value"))
                .is_ok()
        );
        assert_eq!(
            registry.subscribed_option("alice", "projectiles"),
            Some("weird value")
        );
        // None stores the logger's default without validation.
        assert!(registry.subscribe("alice", "explosions", None).is_ok());
        assert_eq!(
            registry.subscribed_option("alice", "explosions"),
            Some("brief")
        );
        assert!(registry.subscribe("alice", "tps", None).is_ok());
        assert_eq!(registry.subscribed_option("alice", "tps"), Some(""));
        // Subscribing again replaces the option.
        assert!(registry.subscribe("alice", "tnt", Some("brief")).is_ok());
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("brief"));
        assert!(registry.is_subscribed("alice", "tnt"));
        assert_eq!(registry.subscribed_option("alice", "mobcaps"), None);
    }

    #[test]
    fn toggle_subscribes_and_unsubscribes() {
        let mut registry = registry_with_alice();
        assert_eq!(
            registry.toggle("alice", "nope"),
            Err("Unknown logger: nope".to_owned())
        );
        assert_eq!(registry.toggle("alice", "tnt"), Ok(true));
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("brief"));
        assert_eq!(registry.toggle("alice", "tnt"), Ok(false));
        assert!(!registry.is_subscribed("alice", "tnt"));
        assert!(registry.subscriptions("alice").is_none());
        assert_eq!(registry.toggle("alice", "counter"), Ok(true));
        assert_eq!(
            registry.subscribed_option("alice", "counter"),
            Some("white")
        );
        assert_eq!(registry.toggle("alice", "counter"), Ok(false));
        assert!(registry.subscriptions("alice").is_none());
    }

    #[test]
    fn unsubscribe_removes_empty_player_map() {
        let mut registry = registry_with_alice();
        registry.subscribe("alice", "tps", None).unwrap();
        registry.subscribe("alice", "tnt", Some("full")).unwrap();
        assert_eq!(registry.subscriptions("alice").map(|s| s.len()), Some(2));
        assert!(registry.unsubscribe("alice", "tps"));
        assert!(!registry.unsubscribe("alice", "tps"));
        assert!(!registry.unsubscribe("carol", "tps"));
        assert!(!registry.is_subscribed("alice", "tps"));
        assert_eq!(registry.subscribed_option("alice", "tps"), None);
        assert_eq!(registry.subscriptions("alice").map(|s| s.len()), Some(1));
        assert!(registry.unsubscribe("alice", "tnt"));
        assert!(registry.subscriptions("alice").is_none());
        registry.subscribe("alice", "tnt", None).unwrap();
        registry.unsubscribe_all("alice");
        assert!(registry.subscriptions("alice").is_none());
        assert!(!registry.unsubscribe("alice", "tnt"));
        assert!(!registry.is_subscribed("nobody", "tnt"));
        assert_eq!(registry.subscribed_option("nobody", "tnt"), None);
    }

    #[test]
    fn disconnect_keeps_subscriptions_but_hides_from_online_subscribers() {
        let mut registry = Registry::default();
        registry.on_player_connect("bob", false, "");
        registry.on_player_connect("alice", false, "");
        registry.subscribe("alice", "tps", None).unwrap();
        registry.subscribe("alice", "tnt", Some("full")).unwrap();
        registry.subscribe("bob", "tps", None).unwrap();
        assert_eq!(registry.online_subscribers("tps"), vec!["alice", "bob"]);
        assert_eq!(registry.online_subscribers("tnt"), vec!["alice"]);
        assert!(registry.online_subscribers("counter").is_empty());
        registry.on_player_disconnect("alice");
        assert!(!registry.online.contains("alice"));
        assert!(registry.is_subscribed("alice", "tps"));
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("full"));
        assert_eq!(registry.online_subscribers("tps"), vec!["bob"]);
        assert!(registry.online_subscribers("tnt").is_empty());
        assert_eq!(registry.subscriptions("alice").map(|s| s.len()), Some(2));
        registry.on_player_connect("alice", false, "");
        assert_eq!(registry.online_subscribers("tps"), vec!["alice", "bob"]);
    }

    #[test]
    fn list_console_only_for_players() {
        let mut registry = registry_with_alice();
        let out = execute(&mut registry, None, "");
        assert_eq!(plains(&out.lines), vec!["For players only".to_owned()]);
        assert!(out.clear_hud.is_empty());
        assert_eq!(out.lines[0].0[0].style.color, Some(color::WHITE));
        let out = execute(&mut registry, None, "   ");
        assert_eq!(plains(&out.lines), vec!["For players only".to_owned()]);
    }

    #[test]
    fn list_command_shows_loggers_and_buttons() {
        let mut registry = registry_with_alice();
        registry.subscribe("alice", "tps", None).unwrap();
        registry.subscribe("alice", "counter", Some("red")).unwrap();
        registry.subscribe("alice", "tnt", Some("full")).unwrap();
        let out = execute(&mut registry, Some("alice"), "");
        assert!(out.clear_hud.is_empty());
        assert_eq!(
            plains(&out.lines),
            vec![
                "_____________________".to_owned(),
                "Available logging options:".to_owned(),
                " - counter: [white] [orange] [magenta] [light_blue] [yellow] [lime] [pink] [gray] [light_gray] [cyan] [purple] [blue] [brown] [green] [red] [black] [X]".to_owned(),
                " - explosions: [brief] [full] ".to_owned(),
                " - fallingBlocks: [brief] [full] ".to_owned(),
                " - mobcaps: [dynamic] [overworld] [nether] [end] ".to_owned(),
                " - packets: [Subscribe] ".to_owned(),
                " - pathfinding: [2] [5] [10] ".to_owned(),
                " - projectiles: [brief] [full] ".to_owned(),
                " - tnt: [brief] [full] [X]".to_owned(),
                " - tps: Subscribed [X]".to_owned(),
            ]
        );
        // Counter: matched "red" is green and inert; the others stay white with buttons.
        let counter = &out.lines[2];
        assert_eq!(counter.0.len(), 18);
        assert_eq!(counter.0[0].text, " - counter: ");
        assert_eq!(counter.0[0].style.color, Some(color::WHITE));
        let red = find(counter, "[red] ");
        assert_eq!(red.style.color, Some(color::GREEN));
        assert_eq!(red.click, None);
        assert_eq!(red.hover, None);
        let white = find(counter, "[white] ");
        assert_eq!(white.style.color, Some(color::WHITE));
        assert_eq!(
            white.hover.as_ref().unwrap().plain(),
            "subscribe to counter white"
        );
        assert_eq!(
            white.click,
            Some(Click::Run("/log counter white".to_owned()))
        );
        let counter_x = counter.0.last().unwrap();
        assert_eq!(counter_x.text, "[X]");
        assert!(counter_x.style.bold);
        assert_eq!(counter_x.style.color, Some(color::DARK_RED));
        assert_eq!(
            counter_x.hover.as_ref().unwrap().plain(),
            "Click to unsubscribe"
        );
        assert_eq!(counter_x.click, Some(Click::Run("/log counter".to_owned())));
        // Tnt: subscribed to "full"; "brief" is white with a button.
        let tnt = &out.lines[9];
        let brief = find(tnt, "[brief] ");
        assert_eq!(brief.style.color, Some(color::WHITE));
        assert_eq!(
            brief.hover.as_ref().unwrap().plain(),
            "subscribe to tnt brief"
        );
        assert_eq!(brief.click, Some(Click::Run("/log tnt brief".to_owned())));
        let full = find(tnt, "[full] ");
        assert_eq!(full.style.color, Some(color::GREEN));
        assert_eq!(full.click, None);
        assert_eq!(
            find(tnt, "[X]").click,
            Some(Click::Run("/log tnt".to_owned()))
        );
        // Unsubscribed chat logger: gray button that subscribes.
        let explosions = &out.lines[3];
        let explosions_brief = find(explosions, "[brief] ");
        assert_eq!(explosions_brief.style.color, Some(color::GRAY));
        assert_eq!(
            explosions_brief.hover.as_ref().unwrap().plain(),
            "subscribe to explosions brief"
        );
        assert_eq!(
            explosions_brief.click,
            Some(Click::Run("/log explosions brief".to_owned()))
        );
        // Optionless logger: subscribed shows "Subscribed " and an X, otherwise a Subscribe
        // button.
        let tps = &out.lines[10];
        assert_eq!(tps.0.len(), 3);
        assert_eq!(find(tps, "Subscribed ").style.color, Some(color::GREEN));
        assert_eq!(
            find(tps, "[X]").hover.as_ref().unwrap().plain(),
            "Click to unsubscribe"
        );
        assert_eq!(
            find(tps, "[X]").click,
            Some(Click::Run("/log tps".to_owned()))
        );
        let packets = &out.lines[6];
        let subscribe = find(packets, "[Subscribe] ");
        assert_eq!(subscribe.style.color, Some(color::GRAY));
        assert_eq!(
            subscribe.hover.as_ref().unwrap().plain(),
            "subscribe to packets"
        );
        assert_eq!(subscribe.click, Some(Click::Run("/log packets".to_owned())));
    }

    #[test]
    fn list_without_subscriptions_has_no_unsubscribe_buttons() {
        let mut registry = Registry::default();
        registry.on_player_connect("bob", false, "");
        let out = execute(&mut registry, Some("bob"), "");
        assert_eq!(out.lines.len(), 11);
        assert_eq!(
            out.lines[2].plain(),
            " - counter: [white] [orange] [magenta] [light_blue] [yellow] [lime] [pink] [gray] [light_gray] [cyan] [purple] [blue] [brown] [green] [red] [black] "
        );
        assert_eq!(out.lines[2].0.len(), 17);
        let white = find(&out.lines[2], "[white] ");
        assert_eq!(white.style.color, Some(color::GRAY));
        assert_eq!(
            white.hover.as_ref().unwrap().plain(),
            "subscribe to counter white"
        );
        assert_eq!(
            white.click,
            Some(Click::Run("/log counter white".to_owned()))
        );
        assert_eq!(out.lines[10].plain(), " - tps: [Subscribe] ");
        assert_eq!(out.lines[6].plain(), " - packets: [Subscribe] ");
        assert_eq!(out.lines[9].plain(), " - tnt: [brief] [full] ");
        assert!(
            !out.lines
                .iter()
                .any(|m| m.0.iter().any(|p| p.text == "[X]"))
        );
    }

    #[test]
    fn toggle_command_subscribes_and_unsubscribes() {
        let mut registry = registry_with_alice();
        let out = execute(&mut registry, Some("alice"), "tps");
        assert_eq!(
            plains(&out.lines),
            vec!["alice subscribed to tps.".to_owned()]
        );
        assert!(out.clear_hud.is_empty());
        assert!(out.lines[0].0[0].style.italic);
        assert_eq!(out.lines[0].0[0].style.color, Some(color::GRAY));
        assert!(registry.is_subscribed("alice", "tps"));
        let out = execute(&mut registry, Some("alice"), "tps");
        assert_eq!(
            plains(&out.lines),
            vec!["alice unsubscribed from tps.".to_owned()]
        );
        assert_eq!(out.clear_hud, vec!["alice".to_owned()]);
        assert!(!registry.is_subscribed("alice", "tps"));
        // A chat logger toggles without touching the HUD.
        let out = execute(&mut registry, Some("alice"), "tnt");
        assert_eq!(
            plains(&out.lines),
            vec!["alice subscribed to tnt.".to_owned()]
        );
        assert!(out.clear_hud.is_empty());
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("brief"));
        let out = execute(&mut registry, Some("alice"), "tnt");
        assert_eq!(
            plains(&out.lines),
            vec!["alice unsubscribed from tnt.".to_owned()]
        );
        assert!(out.clear_hud.is_empty());
        assert!(!registry.is_subscribed("alice", "tnt"));
    }

    #[test]
    fn toggle_command_errors() {
        let mut registry = registry_with_alice();
        let out = execute(&mut registry, None, "tps");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        assert_eq!(out.lines[0].0[0].style.color, Some(color::RED));
        assert!(out.clear_hud.is_empty());
        let out = execute(&mut registry, Some("alice"), "bogus");
        assert_eq!(plains(&out.lines), vec!["Unknown logger: bogus".to_owned()]);
        assert_eq!(out.lines[0].0[1].text, "bogus");
        assert!(out.lines[0].0[1].style.bold);
        assert_eq!(out.lines[0].0[1].style.color, Some(color::RED));
        let out = execute(&mut registry, Some("ghost"), "tps");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        // Console gets the player error before the logger error.
        let out = execute(&mut registry, None, "bogus");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        // A disconnected player cannot toggle, and their subscription stays.
        registry.subscribe("alice", "tps", None).unwrap();
        registry.on_player_disconnect("alice");
        let out = execute(&mut registry, Some("alice"), "tps");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        assert!(registry.is_subscribed("alice", "tps"));
    }

    #[test]
    fn unsub_from_logger_command() {
        let mut registry = registry_with_alice();
        registry.subscribe("alice", "tps", None).unwrap();
        registry.subscribe("alice", "tnt", Some("full")).unwrap();
        let out = execute(&mut registry, Some("alice"), "tps clear");
        assert_eq!(plains(&out.lines), vec!["Unsubscribed from tps".to_owned()]);
        assert_eq!(out.clear_hud, vec!["alice".to_owned()]);
        assert!(!registry.is_subscribed("alice", "tps"));
        assert!(registry.is_subscribed("alice", "tnt"));
        let out = execute(&mut registry, Some("alice"), "tnt clear");
        assert_eq!(plains(&out.lines), vec!["Unsubscribed from tnt".to_owned()]);
        assert!(out.clear_hud.is_empty());
        assert!(!registry.is_subscribed("alice", "tnt"));
        let out = execute(&mut registry, Some("alice"), "counter clear");
        assert_eq!(
            plains(&out.lines),
            vec!["Unsubscribed from counter".to_owned()]
        );
        assert_eq!(out.clear_hud, vec!["alice".to_owned()]);
        let out = execute(&mut registry, Some("alice"), "bogus clear");
        assert_eq!(plains(&out.lines), vec!["Unknown logger: bogus".to_owned()]);
        assert!(out.clear_hud.is_empty());
        let out = execute(&mut registry, None, "tps clear");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        let out = execute(&mut registry, Some("ghost"), "tps clear");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
    }

    #[test]
    fn clear_all_command() {
        let mut registry = registry_with_alice();
        registry.on_player_connect("bob", false, "");
        registry.subscribe("alice", "tps", None).unwrap();
        registry.subscribe("alice", "tnt", Some("full")).unwrap();
        registry.subscribe("bob", "counter", Some("red")).unwrap();
        let out = execute(&mut registry, Some("alice"), "clear");
        assert_eq!(
            plains(&out.lines),
            vec!["Unsubscribed from all logs".to_owned()]
        );
        assert_eq!(out.clear_hud, vec!["alice".to_owned()]);
        assert!(registry.subscriptions("alice").is_none());
        assert!(registry.online.contains("alice"));
        assert!(registry.is_subscribed("bob", "counter"));
        let out = execute(&mut registry, Some("alice"), "clear bob");
        assert_eq!(
            plains(&out.lines),
            vec!["Unsubscribed from all logs".to_owned()]
        );
        assert_eq!(out.clear_hud, vec!["bob".to_owned()]);
        assert!(registry.subscriptions("bob").is_none());
        // The console may clear an online player.
        registry.subscribe("bob", "tps", None).unwrap();
        let out = execute(&mut registry, None, "clear bob");
        assert_eq!(
            plains(&out.lines),
            vec!["Unsubscribed from all logs".to_owned()]
        );
        assert_eq!(out.clear_hud, vec!["bob".to_owned()]);
        assert!(registry.subscriptions("bob").is_none());
        // Console without a player, and offline players.
        let out = execute(&mut registry, None, "clear");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        assert!(out.clear_hud.is_empty());
        let out = execute(&mut registry, Some("alice"), "clear ghost");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        assert!(out.clear_hud.is_empty());
        let out = execute(&mut registry, Some("ghost"), "clear");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
    }

    #[test]
    fn subscribe_command_with_option_and_player() {
        let mut registry = registry_with_alice();
        registry.on_player_connect("bob", false, "");
        let out = execute(&mut registry, Some("alice"), "tnt full");
        assert_eq!(
            plains(&out.lines),
            vec!["Subscribed to tnt(full)".to_owned()]
        );
        assert!(out.clear_hud.is_empty());
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("full"));
        assert_eq!(out.lines[0].0[0].style.color, Some(color::GRAY));
        assert!(out.lines[0].0[0].style.italic);
        let out = execute(&mut registry, Some("alice"), "counter red bob");
        assert_eq!(
            plains(&out.lines),
            vec!["Subscribed to counter(red)".to_owned()]
        );
        assert_eq!(registry.subscribed_option("bob", "counter"), Some("red"));
        assert!(out.clear_hud.is_empty());
        // Console may subscribe a named player.
        let out = execute(&mut registry, None, "mobcaps nether bob");
        assert_eq!(
            plains(&out.lines),
            vec!["Subscribed to mobcaps(nether)".to_owned()]
        );
        assert_eq!(registry.subscribed_option("bob", "mobcaps"), Some("nether"));
        let out = execute(&mut registry, Some("alice"), "pathfinding 20");
        assert_eq!(
            plains(&out.lines),
            vec!["Subscribed to pathfinding(20)".to_owned()]
        );
        assert_eq!(
            registry.subscribed_option("alice", "pathfinding"),
            Some("20")
        );
    }

    #[test]
    fn subscribe_command_errors_and_quoting() {
        let mut registry = registry_with_alice();
        let out = execute(&mut registry, Some("alice"), "projectiles \"two words\"");
        assert_eq!(
            plains(&out.lines),
            vec!["Subscribed to projectiles(two words)".to_owned()]
        );
        assert_eq!(
            registry.subscribed_option("alice", "projectiles"),
            Some("two words")
        );
        let out = execute(&mut registry, Some("alice"), "tnt \"two words\"");
        assert_eq!(
            plains(&out.lines),
            vec!["Invalid option: two words".to_owned()]
        );
        assert_eq!(out.lines[0].0[1].text, "two words");
        assert!(out.lines[0].0[1].style.bold);
        let out = execute(&mut registry, Some("alice"), "tnt bogus");
        assert_eq!(plains(&out.lines), vec!["Invalid option: bogus".to_owned()]);
        assert!(!registry.is_subscribed("alice", "tnt"));
        let out = execute(&mut registry, Some("alice"), "bogus full");
        assert_eq!(plains(&out.lines), vec!["Unknown logger: bogus".to_owned()]);
        let out = execute(&mut registry, None, "tnt brief");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        let out = execute(&mut registry, Some("alice"), "tnt brief ghost");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        let out = execute(&mut registry, Some("ghost"), "tnt brief");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        // A label with an invalid option and an offline target reports the player first.
        let out = execute(&mut registry, Some("alice"), "tnt bogus ghost");
        assert_eq!(plains(&out.lines), vec!["No player specified".to_owned()]);
        let out = execute(&mut registry, Some("alice"), "bogus full bob");
        assert_eq!(plains(&out.lines), vec!["Unknown logger: bogus".to_owned()]);
    }

    #[test]
    fn syntax_errors() {
        let mut registry = registry_with_alice();
        let out = execute(&mut registry, Some("alice"), "clear a b");
        assert_eq!(
            plains(&out.lines),
            vec!["Incorrect argument for command".to_owned()]
        );
        assert!(out.clear_hud.is_empty());
        let out = execute(&mut registry, Some("alice"), "tnt full bob extra");
        assert_eq!(
            plains(&out.lines),
            vec!["Incorrect argument for command".to_owned()]
        );
        let out = execute(&mut registry, None, "clear a b");
        assert_eq!(
            plains(&out.lines),
            vec!["Incorrect argument for command".to_owned()]
        );
        assert!(registry.subscriptions("alice").is_none());
        assert!(!registry.is_subscribed("alice", "tnt"));
    }

    #[test]
    fn heatmap_color_boundaries() {
        assert_eq!(heatmap_color(-1.0, 20.0), "g");
        assert_eq!(heatmap_color(0.0, 20.0), "e");
        assert_eq!(heatmap_color(10.0, 20.0), "e");
        assert_eq!(heatmap_color(10.1, 20.0), "y");
        assert_eq!(heatmap_color(16.0, 20.0), "y");
        assert_eq!(heatmap_color(16.1, 20.0), "r");
        assert_eq!(heatmap_color(20.0, 20.0), "r");
        assert_eq!(heatmap_color(20.1, 20.0), "m");
        assert_eq!(heatmap_color(-5.0, 0.0), "g");
        assert_eq!(heatmap_color(0.0, 0.0), "e");
        assert_eq!(heatmap_color(1.0, 0.0), "m");
    }

    #[test]
    fn tps_message_uses_mspt_heatmap() {
        let message = tps_message(20.0, 10.0, 50.0);
        assert_eq!(message.plain(), "TPS: 20.0 MSPT: 10.0");
        assert_eq!(message.0.len(), 4);
        assert_eq!(message.0[0].text, "TPS: ");
        assert_eq!(message.0[0].style.color, Some(color::GRAY));
        assert_eq!(message.0[1].text, "20.0");
        assert_eq!(message.0[1].style.color, Some(color::DARK_GREEN));
        assert_eq!(message.0[2].text, " MSPT: ");
        assert_eq!(message.0[2].style.color, Some(color::GRAY));
        assert_eq!(message.0[3].text, "10.0");
        assert_eq!(message.0[3].style.color, Some(color::DARK_GREEN));
        let slow = tps_message(15.0, 60.0, 50.0);
        assert_eq!(slow.plain(), "TPS: 15.0 MSPT: 60.0");
        assert_eq!(slow.0[1].style.color, Some(color::LIGHT_PURPLE));
        assert_eq!(slow.0[3].style.color, Some(color::LIGHT_PURPLE));
        let warm = tps_message(20.0, 45.0, 50.0);
        assert_eq!(warm.plain(), "TPS: 20.0 MSPT: 45.0");
        assert_eq!(warm.0[1].style.color, Some(color::RED));
        assert_eq!(warm.0[3].style.color, Some(color::RED));
    }

    #[test]
    fn counter_hud_messages_list_requested_colours() {
        let mut counters = Counters::default();
        counters.get_mut(0).reset(0, 0);
        counters.get_mut(0).add("minecraft:stone", 3, 0, 0);
        counters.get_mut(14).reset(0, 0);
        counters.get_mut(14).add("minecraft:tnt", 1, 0, 0);
        let lines = counter_hud_messages(&counters, "red, white, bogus", 600, 0);
        assert_eq!(
            plains(&lines),
            vec![
                "red: 1, 120/h, 0.5 min".to_owned(),
                "white: 3, 360/h, 0.5 min".to_owned(),
            ]
        );
        let lines = counter_hud_messages(&counters, "white", 600, 0);
        assert_eq!(lines.len(), 1);
        let lines = counter_hud_messages(&counters, "orange", 600, 0);
        assert_eq!(plains(&lines), vec!["orange: -, -/h, - min ".to_owned()]);
        assert!(counter_hud_messages(&counters, "", 600, 0).is_empty());
    }

    #[test]
    fn packets_mobcaps_and_footer_messages() {
        let packets = packets_message(12, 34);
        assert_eq!(packets.plain(), "I/12 O/34");
        assert_eq!(packets.0.len(), 1);
        assert_eq!(packets.0[0].style.color, Some(color::WHITE));
        let mobcaps = mobcaps_message("3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0");
        assert_eq!(mobcaps.plain(), "3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0");
        assert_eq!(mobcaps.0.len(), 1);
        assert_eq!(mobcaps.0[0].style.color, Some(color::WHITE));
        let a = c(["w first"]);
        let b = c(["g second"]);
        let joined = footer_message(&[a.clone(), b.clone()]);
        assert_eq!(joined.plain(), "first\nsecond");
        assert_eq!(joined.0.len(), 3);
        assert_eq!(joined.0[0], a.0[0]);
        assert_eq!(joined.0[1].text, "\n");
        assert_eq!(joined.0[1].style, Style::default());
        assert_eq!(joined.0[1].click, None);
        assert_eq!(joined.0[1].hover, None);
        assert_eq!(joined.0[2], b.0[0]);
        assert_eq!(footer_message(&[]), Message::default());
        assert_eq!(footer_message(&[a.clone()]), a);
        assert_eq!(footer_join(&[a.clone()]), a);
        let mixed = footer_message(&[tps_message(20.0, 10.0, 50.0), packets_message(3, 4)]);
        assert_eq!(mixed.plain(), "TPS: 20.0 MSPT: 10.0\nI/3 O/4");
        assert_eq!(mixed.0.len(), 6);
    }

    #[test]
    fn should_update_hud_every_interval() {
        assert!(should_update_hud(0, 20));
        assert!(!should_update_hud(1, 20));
        assert!(!should_update_hud(19, 20));
        assert!(should_update_hud(20, 20));
        assert!(should_update_hud(100, 5));
        assert!(!should_update_hud(101, 5));
        assert!(should_update_hud(7, 1));
        assert!(!should_update_hud(7, 0));
    }

    #[test]
    fn tnt_brief_and_full_messages() {
        let brief = tnt_messages(
            "brief",
            1,
            100,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 0.0],
            [4.0, 5.0, 6.0],
        );
        assert_eq!(
            plains(&brief),
            vec!["P [ 1.0, 2.0, 3.0 ]  [ 0.0, 0.0, 0.0 ]  E [ 4.0, 5.0, 6.0 ]".to_owned()]
        );
        let line = &brief[0];
        assert_eq!(line.0.len(), 25);
        assert_eq!(find(line, "P ").style.color, Some(color::GREEN));
        assert_eq!(find(line, "E ").style.color, Some(color::RED));
        let x = find(line, "1.0");
        assert_eq!(x.style.color, Some(color::GREEN));
        assert_eq!(x.click, None);
        assert_eq!(x.hover.as_ref().unwrap().plain(), "x");
        assert_eq!(find(line, "2.0").hover.as_ref().unwrap().plain(), "y");
        assert_eq!(find(line, "3.0").hover.as_ref().unwrap().plain(), "z");
        let ex = find(line, "4.0");
        assert_eq!(ex.style.color, Some(color::RED));
        assert_eq!(ex.hover.as_ref().unwrap().plain(), "x");
        assert_eq!(find(line, ", ").style.color, Some(color::GREEN));
        assert_eq!(find(line, "  ").style.color, Some(color::WHITE));

        let full = tnt_messages(
            "full",
            3,
            250,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 0.0],
            [4.0, 5.0, 6.0],
        );
        assert_eq!(
            full[0].plain(),
            "#3 @250 : P [ 1.000000, 2.000000, 3.000000 ]  [ 0.000000, 0.000000, 0.000000 ]  E [ 4.000000, 5.000000, 6.000000 ]"
        );
        assert_eq!(full[0].0.len(), 28);
        assert_eq!(find(&full[0], "#3 ").style.color, Some(color::RED));
        assert_eq!(
            find(&full[0], "@250 ").style.color,
            Some(color::LIGHT_PURPLE)
        );
        assert_eq!(find(&full[0], ": ").style.color, Some(color::GRAY));
        assert_eq!(find(&full[0], "P ").style.color, Some(color::GREEN));
        assert_eq!(find(&full[0], "E ").style.color, Some(color::RED));
        let x = find(&full[0], "1.000000");
        assert_eq!(x.style.color, Some(color::GREEN));
        assert_eq!(x.hover.as_ref().unwrap().plain(), "x");
        // Any option other than "brief" uses the full line.
        assert_eq!(
            tnt_messages(
                "other",
                3,
                250,
                [1.0, 2.0, 3.0],
                [0.0, 0.0, 0.0],
                [4.0, 5.0, 6.0]
            ),
            full
        );
    }

    fn trajectory_point(pos: [f64; 3], motion: [f64; 3]) -> TrajectoryPoint {
        TrajectoryPoint { pos, motion }
    }

    #[test]
    fn trajectory_brief_chunks_and_full_lines() {
        let points: Vec<TrajectoryPoint> = (0..21)
            .map(|i| trajectory_point([i as f64, 64.0, 0.0], [0.5, 0.0, -0.5]))
            .collect();
        let brief = trajectory_messages("brief", &points);
        assert_eq!(brief.len(), 3);
        assert_eq!(brief[0], Message::default());
        assert_eq!(brief[0].plain(), "");
        assert_eq!(brief[1].0.len(), 40);
        assert_eq!(brief[2].0.len(), 2);
        assert_eq!(brief[1].plain(), "  x".repeat(20));
        assert_eq!(brief[2].plain(), "  x");
        assert_eq!(brief[1].0[0].text, "  ");
        assert_eq!(brief[1].0[0].style.color, Some(color::WHITE));
        let first = find(&brief[1], "x");
        assert_eq!(first.style.color, Some(color::WHITE));
        assert_eq!(
            first.click,
            Some(Click::Suggest("/tp @s 0.0 64.0 0.0".to_owned()))
        );
        assert_eq!(
            first.hover.as_ref().unwrap().plain(),
            "Tick: 0\nx: 0.000000\ny: 64.000000\nz: 0.000000\n------------\nmx: 0.500000\nmy: 0.000000\nmz: -0.500000"
        );
        let second = brief[1].0.iter().filter(|p| p.text == "x").nth(1).unwrap();
        assert_eq!(
            second.click,
            Some(Click::Suggest("/tp @s 1.0 64.0 0.0".to_owned()))
        );
        assert!(
            second
                .hover
                .as_ref()
                .unwrap()
                .plain()
                .starts_with("Tick: 1\nx: 1.000000\n")
        );
        let last = find(&brief[2], "x");
        assert_eq!(
            last.click,
            Some(Click::Suggest("/tp @s 20.0 64.0 0.0".to_owned()))
        );
        assert!(
            last.hover
                .as_ref()
                .unwrap()
                .plain()
                .starts_with("Tick: 20\nx: 20.000000\n")
        );
        // An empty trajectory still sends the leading empty line.
        assert_eq!(trajectory_messages("brief", &[]), vec![Message::default()]);

        let two = vec![
            trajectory_point([0.0, 64.0, 0.0], [0.5, 0.0, -0.5]),
            trajectory_point([1.5, 64.0, 2.5], [0.0, 0.5, 0.0]),
        ];
        let full = trajectory_messages("full", &two);
        assert_eq!(
            plains(&full),
            vec![
                "---------".to_owned(),
                "tick:   0 pos [ 0.0, 64.0, 0.0 ]   mot [ 0.5, 0.0, -0.5 ]".to_owned(),
                "tick:   1 pos [ 1.5, 64.0, 2.5 ]   mot [ 0.0, 0.5, 0.0 ]".to_owned(),
            ]
        );
        assert_eq!(full[1].0.len(), 18);
        assert_eq!(full[1].0[0].text, "tick: ");
        assert_eq!(full[1].0[0].style.color, Some(color::WHITE));
        assert_eq!(full[1].0[1].text, "  0");
        assert_eq!(full[2].0[1].text, "  1");
        assert_eq!(
            find(&full[1], "0.0").hover.as_ref().unwrap().plain(),
            "x"
        );
        // Any option other than "brief" uses the full lines.
        assert_eq!(trajectory_messages("anything", &two), full);
    }

    #[test]
    fn pathfinding_line_thresholds_colours_and_spacing() {
        let entity = [0.0, 64.0, 0.0];
        let target = [10.0, 64.0, 0.0];
        let viewer = [0.0, 64.0, 0.0];
        // The option must parse as an unsigned integer; elapsed below it is skipped.
        assert!(pathfinding_line("brief", 100.0, true, entity, target, viewer).is_none());
        assert!(pathfinding_line("", 100.0, true, entity, target, viewer).is_none());
        assert!(pathfinding_line("20.0", 100.0, true, entity, target, viewer).is_none());
        assert!(pathfinding_line("-1", 100.0, true, entity, target, viewer).is_none());
        assert!(pathfinding_line("20", 19.9, true, entity, target, viewer).is_none());
        let line = pathfinding_line("20", 20.0, true, entity, target, viewer).unwrap();
        assert_eq!(line.dust, [1.0, 1.0, 0.0]);
        assert!(line.happy);
        assert_eq!(
            line.points,
            vec![
                [0.0, 64.0, 0.0],
                [5.0, 64.0, 0.0],
                [10.0, 64.0, 0.0],
            ]
        );
        // Colours: under 2x yellow, under 4x orange, otherwise red.
        assert_eq!(
            pathfinding_line("20", 39.9, false, entity, target, viewer)
                .unwrap()
                .dust,
            [1.0, 1.0, 0.0]
        );
        let orange = pathfinding_line("20", 40.0, false, entity, target, viewer).unwrap();
        assert_eq!(orange.dust, [1.0, 0.65, 0.0]);
        assert!(!orange.happy);
        assert_eq!(
            pathfinding_line("20", 79.9, false, entity, target, viewer)
                .unwrap()
                .dust,
            [1.0, 0.65, 0.0]
        );
        assert_eq!(
            pathfinding_line("20", 80.0, false, entity, target, viewer)
                .unwrap()
                .dust,
            [1.0, 0.0, 0.0]
        );
        // A zero minimum behaves as one millisecond for the ratio.
        assert_eq!(
            pathfinding_line("0", 0.0, true, entity, target, viewer)
                .unwrap()
                .dust,
            [1.0, 1.0, 0.0]
        );
        assert_eq!(
            pathfinding_line("0", 4.0, true, entity, target, viewer)
                .unwrap()
                .dust,
            [1.0, 0.0, 0.0]
        );
        // Viewer distance filter: skipped only when both ends are over sqrt(1000) away.
        let far_viewer = [50.0, 0.0, 0.0];
        let origin = [0.0, 0.0, 0.0];
        let near = [45.0, 0.0, 0.0];
        assert!(pathfinding_line("20", 20.0, true, origin, [10.0, 0.0, 0.0], far_viewer).is_none());
        assert!(pathfinding_line("20", 20.0, true, origin, near, far_viewer).is_some());
        assert!(pathfinding_line("20", 20.0, true, near, origin, far_viewer).is_some());
        // Exactly 1000 squared distance to the entity is not "far".
        assert!(
            pathfinding_line("20", 20.0, true, origin, [100.0, 0.0, 0.0], [10.0, 30.0, 0.0])
                .is_some()
        );
        assert!(
            pathfinding_line("20", 20.0, true, origin, [100.0, 0.0, 0.0], [11.0, 30.0, 0.0])
                .is_none()
        );
        // Entity already at the target: one point.
        let still = pathfinding_line(
            "20",
            20.0,
            false,
            [1.0, 2.0, 3.0],
            [1.0, 2.0, 3.0],
            origin,
        )
        .unwrap();
        assert_eq!(still.points, vec![[1.0, 2.0, 3.0]]);
        assert!(!still.happy);
        // 11 blocks: ceil(11 / 5) = 3 segments, 4 evenly spaced points.
        let long = pathfinding_line(
            "20",
            20.0,
            true,
            [0.0, 64.0, 0.0],
            [11.0, 64.0, 0.0],
            [0.0, 64.0, 0.0],
        )
        .unwrap();
        assert_eq!(long.points.len(), 4);
        assert_eq!(long.points[0], [0.0, 64.0, 0.0]);
        assert_eq!(long.points[3], [11.0, 64.0, 0.0]);
        assert!((long.points[1][0] - 11.0 / 3.0).abs() < 1e-9);
        assert!((long.points[2][0] - 22.0 / 3.0).abs() < 1e-9);
        assert_eq!(long.dust, [1.0, 1.0, 0.0]);
        // Interpolation works along every axis.
        let along_z = pathfinding_line(
            "20",
            20.0,
            true,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 6.0],
            [0.0, 0.0, 0.0],
        )
        .unwrap();
        assert_eq!(
            along_z.points,
            vec![[0.0, 0.0, 0.0], [0.0, 0.0, 3.0], [0.0, 0.0, 6.0]]
        );
    }

    fn sample_impact(entity: &str, pos: [f64; 3], push: [f64; 3], is_tnt: bool) -> ExplosionImpact {
        ExplosionImpact {
            entity: entity.to_owned(),
            pos,
            push,
            is_tnt,
        }
    }

    fn sample_explosion() -> ExplosionEvent {
        ExplosionEvent {
            game_time: 100,
            center: [0.0, 64.0, 0.0],
            power: 4.0,
            fire: false,
            interaction: "TNT".to_owned(),
            affects_blocks: true,
            new_game_tick: true,
            count: 1,
            impacts: Vec::new(),
        }
    }

    #[test]
    fn explosion_brief_full_new_tick_and_impacts() {
        let event = sample_explosion();
        let brief = explosion_messages("brief", &event);
        assert_eq!(
            plains(&brief),
            vec![
                "tick : 100".to_owned(),
                "#1 -> [ 0.0, 64.0, 0.0 ]  (affects blocks)".to_owned(),
            ]
        );
        assert_eq!(brief[0].0.len(), 2);
        assert!(brief[0].0[0].style.bold);
        assert_eq!(brief[0].0[0].style.color, Some(color::WHITE));
        assert_eq!(brief[0].0[1].style.color, Some(color::GOLD));
        let header = &brief[1];
        assert_eq!(header.0.len(), 10);
        assert_eq!(find(header, "#1").style.color, Some(color::GOLD));
        let arrow = find(header, " -> ");
        assert_eq!(arrow.style.color, Some(color::GRAY));
        assert!(arrow.style.bold);
        assert_eq!(
            find(header, "  (affects blocks)").style.color,
            Some(color::LIGHT_PURPLE)
        );
        let x = find(header, "0.0");
        assert_eq!(x.style.color, Some(color::GREEN));
        assert_eq!(x.hover.as_ref().unwrap().plain(), "x");

        let quiet = ExplosionEvent {
            new_game_tick: false,
            affects_blocks: false,
            ..sample_explosion()
        };
        assert_eq!(
            plains(&explosion_messages("brief", &quiet)),
            vec!["#1 -> [ 0.0, 64.0, 0.0 ]  (doesn't affect blocks)".to_owned()]
        );

        let full_empty = explosion_messages("full", &event);
        assert_eq!(
            plains(&full_empty),
            vec![
                "tick : 100".to_owned(),
                "#1 -> [ 0.0, 64.0, 0.0 ]".to_owned(),
                "affects blocks".to_owned(),
                "doesn't create fire".to_owned(),
                "power 4.0".to_owned(),
                "destruction TNT".to_owned(),
                "affected entities".to_owned(),
                "None".to_owned(),
            ]
        );

        let full_event = ExplosionEvent {
            game_time: 250,
            center: [0.0, 64.0, 0.0],
            power: 4.5,
            fire: true,
            interaction: "TNT".to_owned(),
            affects_blocks: false,
            new_game_tick: false,
            count: 2,
            impacts: vec![
                sample_impact("TNT", [0.0, 64.0, 0.0], [1.0, 2.0, 3.0], true),
                sample_impact("minecraft:zombie", [1.5, 64.0, -2.0], [0.0, 0.5, 0.0], false),
                sample_impact("TNT", [5.0, 64.0, 0.0], [0.0, 0.0, 0.0], true),
            ],
        };
        let full = explosion_messages("full", &full_event);
        assert_eq!(
            plains(&full),
            vec![
                "#2 -> [ 0.0, 64.0, 0.0 ]".to_owned(),
                "doesn't affect blocks".to_owned(),
                "creates fire".to_owned(),
                "power 4.5".to_owned(),
                "destruction TNT".to_owned(),
                "affected entities".to_owned(),
                "  - TNT [ 0.0, 64.0, 0.0 ]  dV [ 1.0, 2.0, 3.0 ]  TNT".to_owned(),
                "  - [ 1.5, 64.0, -2.0 ]  dV [ 0.0, 0.5, 0.0 ]  minecraft:zombie".to_owned(),
                "  - [ 5.0, 64.0, 0.0 ]  dV [ 0.0, 0.0, 0.0 ]  TNT".to_owned(),
            ]
        );
        // TNT at the centre is red; other impacts are white.
        let tnt_line = &full[6];
        assert_eq!(find(tnt_line, "  - TNT ").style.color, Some(color::RED));
        assert_eq!(find(tnt_line, "0.0").style.color, Some(color::RED));
        assert_eq!(find(tnt_line, "  dV ").style.color, Some(color::WHITE));
        assert_eq!(find(tnt_line, "1.0").style.color, Some(color::GOLD));
        let zombie_line = &full[7];
        assert_eq!(find(zombie_line, "  - ").style.color, Some(color::WHITE));
        assert_eq!(find(zombie_line, "1.5").style.color, Some(color::WHITE));
        assert_eq!(
            find(zombie_line, "  minecraft:zombie").style.color,
            Some(color::WHITE)
        );
        let other_tnt = &full[8];
        assert_eq!(find(other_tnt, "  - ").style.color, Some(color::WHITE));
        assert_eq!(find(other_tnt, "  TNT").style.color, Some(color::WHITE));
        // Any option other than "brief" uses the full lines.
        assert_eq!(explosion_messages("anything", &full_event), full);
    }

    #[test]
    fn explosion_full_groups_duplicate_impacts_in_first_seen_order() {
        let event = ExplosionEvent {
            game_time: 100,
            center: [0.0, 64.0, 0.0],
            power: 1.0,
            fire: false,
            interaction: "TNT".to_owned(),
            affects_blocks: false,
            new_game_tick: false,
            count: 1,
            impacts: vec![
                sample_impact("minecraft:item", [1.0, 64.0, 1.0], [0.0, 0.2, 0.0], false),
                sample_impact("minecraft:zombie", [2.0, 64.0, 2.0], [0.0, 0.0, 0.0], false),
                sample_impact("minecraft:item", [1.0, 64.0, 1.0], [0.0, 0.2, 0.0], false),
                sample_impact("minecraft:item", [1.0, 64.0, 1.0], [0.0, 0.2, 0.0], false),
                // Same entity and spot, different push: a separate group.
                sample_impact("minecraft:item", [1.0, 64.0, 1.0], [0.0, 0.3, 0.0], false),
            ],
        };
        let full = explosion_messages("full", &event);
        assert_eq!(
            plains(&full[6..]),
            vec![
                "  - [ 1.0, 64.0, 1.0 ]  dV [ 0.0, 0.2, 0.0 ]  minecraft:item (3)".to_owned(),
                "  - [ 2.0, 64.0, 2.0 ]  dV [ 0.0, 0.0, 0.0 ]  minecraft:zombie".to_owned(),
                "  - [ 1.0, 64.0, 1.0 ]  dV [ 0.0, 0.3, 0.0 ]  minecraft:item".to_owned(),
            ]
        );
        // A single impact has no count suffix.
        let single = ExplosionEvent {
            impacts: vec![sample_impact("minecraft:tnt", [0.0; 3], [0.0; 3], false)],
            ..event
        };
        let full = explosion_messages("full", &single);
        assert_eq!(
            full[6].plain(),
            "  - [ 0.0, 0.0, 0.0 ]  dV [ 0.0, 0.0, 0.0 ]  minecraft:tnt"
        );
    }

    #[test]
    fn subscriber_options_lists_online_subscribers_sorted() {
        let mut registry = Registry::default();
        registry.on_player_connect("bob", false, "");
        registry.on_player_connect("alice", false, "");
        registry.on_player_connect("carol", false, "");
        registry.subscribe("bob", "tnt", Some("full")).unwrap();
        registry.subscribe("alice", "tnt", Some("brief")).unwrap();
        registry.subscribe("carol", "explosions", None).unwrap();
        registry.subscribe("alice", "tps", None).unwrap();
        assert_eq!(
            registry.subscriber_options("tnt"),
            vec![
                ("alice".to_owned(), "brief".to_owned()),
                ("bob".to_owned(), "full".to_owned()),
            ]
        );
        assert_eq!(
            registry.subscriber_options("explosions"),
            vec![("carol".to_owned(), "brief".to_owned())]
        );
        assert_eq!(
            registry.subscriber_options("tps"),
            vec![("alice".to_owned(), String::new())]
        );
        assert!(registry.subscriber_options("pathfinding").is_empty());
        registry.on_player_disconnect("alice");
        assert_eq!(
            registry.subscriber_options("tnt"),
            vec![("bob".to_owned(), "full".to_owned())]
        );
        assert!(registry.subscriber_options("tps").is_empty());
        // Offline subscriptions are retained but not returned.
        assert_eq!(registry.subscribed_option("alice", "tnt"), Some("brief"));
        registry.on_player_disconnect("bob");
        registry.on_player_connect("dave", false, "");
        registry.subscribe("dave", "tnt", None).unwrap();
        assert_eq!(
            registry.subscriber_options("tnt"),
            vec![("dave".to_owned(), "brief".to_owned())]
        );
    }
}
