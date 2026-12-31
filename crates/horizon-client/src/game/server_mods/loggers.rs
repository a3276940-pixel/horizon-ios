//! Carpet's `/log` command and loggers (`tps`, `packets`, `counter`, `mobcaps` HUD lines;
//! `tnt`, `projectiles`, `fallingBlocks`, `pathfinding`, `explosions` chat lines and the
//! pathfinding particles): the game's glue to `horizon_server_mods::loggers`, the
//! `commandLog` rule and the Tab list footer. The `mobcaps` HUD emits Carpet/MiniHUD's
//! compact comma-separated `count/cap` list; `projectiles` logs every projectile
//! (including `LlamaSpit`, a phase-4 extension over Carpet 1.4.169); `explosions`
//! includes destroyed entities, end crystals, dragon targets and decoration breaks. The
//! `packets` HUD reads the process-wide counters in `lan/mod.rs` (what counts is
//! documented on `lan::PACKETS_OUT`).
use super::commands::{Line, answer};
use super::text::to_text;
use crate::game::Game;
use horizon_client::lan::data::component_nbt;
use horizon_client::lan::{
    PathfindingEvent, reset_packet_counts, set_pathfinding_hook, take_packet_counts,
    take_pathfinding_events,
};
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_client::text::Text;
use horizon_protocol::packets::play::{self, Clientbound as C};
use horizon_server_mods::loggers::{self, ExplosionEvent, ExplosionImpact, TrajectoryPoint};
use horizon_server_mods::messenger::Message;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard};

/// The built-in loggers' `MobCategory` capacities in Carpet/MiniHUD order (289 spawnable
/// chunks = 17x17): Monster, Creature, Ambient, Axolotls, Underground Water Creature,
/// Water Creature, Water Ambient, Misc.
const MOBCAP_CAPACITIES: [i32; 8] = [70, 10, 15, 5, 5, 5, 20, 0];

/// Pending chat lines cap: a world without a LAN host yet keeps its lines bounded
/// (a Horizon memory guard; Carpet queues chat lines without a cap).
const MAX_PENDING_CHAT: usize = 1024;
/// Horizon memory guards (Carpet 1.4.169's `TrajectoryLogHelper` keeps an unbounded point
/// list and the pathfinding queue has no cap): pending pathfinding events and points per
/// trajectory.
const MAX_PENDING_PATHFINDING: usize = 64;
const MAX_TRAJECTORY_POINTS: usize = 2048;
/// Cap on live trajectory keys (projectiles and falling blocks that never got their finish
/// hook); when a new key arrives past this, one existing entry is dropped.
const MAX_TRAJECTORY_ENTRIES: usize = 4096;

#[derive(Default)]
struct LogState {
    registry: loggers::Registry,
    seen: HashSet<String>,
    ticks: u64,
    /// Chat lines queued for online subscribers, by player name, awaiting
    /// [`flush_chat`] (`game.lan` present).
    pending_chat: Vec<(String, Message)>,
    /// First-tick snapshot of each primed TNT (primed position and motion),
    /// waiting for its explosion.
    tnt_snapshots: HashMap<u32, ([f64; 3], [f64; 3])>,
    tnt_last_tick: i64,
    tnt_count: u32,
    /// Trajectory points by `(kind, entity id)`: 0 projectiles, 1 falling blocks, capped
    /// at [`MAX_TRAJECTORY_ENTRIES`] keys.
    trajectories: HashMap<(u8, u32), Vec<TrajectoryPoint>>,
    /// Impacts of the explosion being processed, for the `explosions` logger.
    current_impacts: Vec<ExplosionImpact>,
    explosion_last_tick: i64,
    explosion_count: u32,
    pending_pathfinding: Vec<PathfindingEvent>,
}

impl LogState {
    fn has_subscriber(&self, log: &str) -> bool {
        self.registry
            .online
            .iter()
            .any(|player| self.registry.is_subscribed(player, log))
    }
}

static STATE: LazyLock<Mutex<LogState>> = LazyLock::new(|| Mutex::new(LogState::default()));

fn lock() -> MutexGuard<'static, LogState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn reset() {
    let state = LogState {
        tnt_last_tick: i64::MIN,
        explosion_last_tick: i64::MIN,
        ..LogState::default()
    };
    *lock() = state;
    reset_packet_counts();
    set_pathfinding_hook(false);
    let _ = take_pathfinding_events();
}

/// A world loaded: no logger subscriptions or packet counts carry over.
pub(super) fn init() {
    reset();
}

/// The world closed: back to the starting state.
pub(super) fn stop() {
    reset();
}

/// A player joined: on their first join `defaultLoggers` subscribes them.
pub(super) fn player_connected(name: &str) {
    let default_loggers =
        super::with_state(|s| s.carpet.as_ref().map(|c| c.default_loggers().to_owned()))
            .flatten()
            .unwrap_or_else(|| "none".to_owned());
    let mut state = lock();
    let first_time = state.seen.insert(name.to_owned());
    state
        .registry
        .on_player_connect(name, first_time, &default_loggers);
}

/// A player left: offline, their subscriptions kept (`subscribedOfflinePlayers`).
pub(super) fn player_disconnected(name: &str) {
    lock().registry.on_player_disconnect(name);
}

/// `/log <args>` for a source of `permission`: `args` is the text after `log` (empty or
/// starting with a space). The reply goes to the source only, as Carpet's
/// `Messenger.m(source, ...)`.
pub(super) fn run_command(game: &mut Game, args: &str, permission: u8) -> bool {
    let allowed = super::with_state(|s| {
        s.carpet
            .as_ref()
            .map(|c| c.command_rule_allows("commandLog", permission))
    })
    .flatten();
    if allowed != Some(true) {
        answer(game, vec![Line::Unknown]);
        return true;
    }
    let source = game.lan_acting.and_then(|conn| {
        game.lan
            .as_ref()
            .and_then(|h| h.hub.guest(conn))
            .map(|g| g.name.clone())
    });
    let (out, pathfinding_active) = {
        let mut state = lock();
        let out = loggers::execute(&mut state.registry, source.as_deref(), args);
        let active = state.has_subscriber("pathfinding");
        (out, active)
    };
    set_pathfinding_hook(pathfinding_active);
    let lines: Vec<Line> = out.lines.iter().map(|m| Line::Quiet(to_text(m))).collect();
    answer(game, lines);
    for name in out.clear_hud {
        let conn = game.lan.as_ref().and_then(|h| {
            h.hub
                .guests
                .iter()
                .find(|g| g.placed && g.name == name)
                .map(|g| g.conn)
        });
        let Some(conn) = conn else { continue };
        let Some(host) = game.lan.as_mut() else {
            continue;
        };
        let header = component_nbt(&Text::empty().component());
        let footer = component_nbt(&Text::empty().component());
        host.hub
            .send_to(conn, &C::TabList(play::TabList { header, footer }));
    }
    true
}

/// One server tick: the chat loggers' queued lines and pathfinding particles
/// go out every tick; the HUD loggers update every `HUDLoggerUpdateInterval`
/// ticks (20 without the rule) and send their lines in the Tab list's footer to
/// each subscribed player.
pub(super) fn tick(game: &mut Game) {
    flush_chat(game);
    flush_pathfinding(game);
    let interval = super::with_state(|s| s.carpet.as_ref().map(|c| c.hud_logger_update_interval()))
        .flatten()
        .map_or(20, |n| n.max(1) as u64);
    let tick_count = {
        let mut state = lock();
        state.ticks = state.ticks.wrapping_add(1);
        state.ticks
    };
    if !tick_count.is_multiple_of(interval) {
        return;
    }
    let guests: Vec<(u32, String, String)> = game
        .lan
        .as_ref()
        .map(|h| {
            h.hub
                .guests
                .iter()
                .filter(|g| g.placed)
                .map(|g| (g.conn, g.name.clone(), g.dimension.clone()))
                .collect()
        })
        .unwrap_or_default();
    if guests.is_empty() {
        return;
    }
    let updates: Vec<(u32, String, Vec<(String, String)>)> = {
        let state = lock();
        guests
            .into_iter()
            .map(|(conn, name, dimension)| {
                let subs = state
                    .registry
                    .subscriptions(&name)
                    .map(|map| {
                        map.iter()
                            .filter(|(log, _)| {
                                loggers::def(log.as_str())
                                    .is_some_and(|d| d.kind == loggers::LoggerKind::Hud)
                            })
                            .map(|(log, option)| (log.clone(), option.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                (conn, dimension, subs)
            })
            .collect()
    };
    let any_packets = updates
        .iter()
        .any(|(_, _, subs)| subs.iter().any(|(log, _)| log.as_str() == "packets"));
    let (packets_in, packets_out) = if any_packets {
        take_packet_counts()
    } else {
        (0, 0)
    };
    let game_time = game.world.game_time;
    let now = super::counters::now_millis();
    let mut pending = Vec::new();
    for (conn, dimension, subs) in updates {
        let mut msgs = Vec::new();
        for (log, option) in &subs {
            match log.as_str() {
                "tps" => {
                    let mspt = game.clock.average_nanos() as f64 / 1e6;
                    let rate = game.clock.rate() as f64;
                    let millis_per_tick = if rate > 0.0 { 50.0 / rate } else { 50.0 };
                    let frozen = game.clock.frozen();
                    let sprinting = game.clock.sprinting();
                    let tps = if frozen {
                        0.0
                    } else {
                        1000.0 / mspt.max(if sprinting { 0.0 } else { millis_per_tick })
                    };
                    msgs.push(loggers::tps_message(tps, mspt, millis_per_tick));
                }
                "counter" => {
                    msgs.extend(super::counters::hud_messages(
                        option.as_str(),
                        game_time,
                        now,
                    ));
                }
                "mobcaps" => {
                    let dim = match option.as_str() {
                        "dynamic" => dimension.as_str(),
                        "overworld" => "minecraft:overworld",
                        "nether" => "minecraft:the_nether",
                        "end" => "minecraft:the_end",
                        _ => dimension.as_str(),
                    };
                    if let Some((spawnable, counts)) = game.levels.spawn_counts_for(dim) {
                        let line = mobcap_line(dim, spawnable, counts);
                        msgs.push(loggers::mobcaps_message(&line));
                    }
                }
                "packets" => {
                    msgs.push(loggers::packets_message(packets_in, packets_out));
                }
                _ => {}
            }
        }
        if !msgs.is_empty() {
            let footer = loggers::footer_message(&msgs);
            let text = to_text(&footer);
            let header = component_nbt(&Text::empty().component());
            let footer = component_nbt(&text.component());
            pending.push((conn, header, footer));
        }
    }
    if let Some(host) = game.lan.as_mut() {
        for (conn, header, footer) in pending {
            host.hub
                .send_to(conn, &C::TabList(play::TabList { header, footer }));
        }
    }
}

/// Completions for the text after `log`, as typed so far: the byte offset in `args` the
/// suggestions replace, and the candidates.
pub(super) fn complete(args: &str) -> Option<(usize, Vec<String>)> {
    let s = args.strip_prefix(' ')?;
    let base = 1;
    let words: Vec<&str> = s.split(' ').collect();
    let offset = |index: usize| base + words[..index].iter().map(|w| w.len() + 1).sum::<usize>();
    let prefix = |items: &[&str], start: usize, typed: &str| {
        let t = typed.to_lowercase();
        Some((
            start,
            items
                .iter()
                .filter(|i| i.to_lowercase().starts_with(&t))
                .map(|i| (*i).to_owned())
                .collect(),
        ))
    };
    match words.as_slice() {
        [typed] => {
            let mut items: Vec<&str> = loggers::logger_names_sorted();
            items.push("clear");
            prefix(&items, base, typed)
        }
        ["clear", _] => None,
        [log, typed] => {
            let def = loggers::def(log)?;
            let mut items: Vec<&str> = def.options.to_vec();
            items.push("clear");
            prefix(&items, offset(1), typed)
        }
        [log, _option, _] => {
            loggers::def(log)?;
            Some((offset(2), Vec::new()))
        }
        _ => None,
    }
}

/// Queues `messages` for `player`'s chat log, dropping the oldest lines past
/// [`MAX_PENDING_CHAT`].
fn push_pending_chat(pending: &mut Vec<(String, Message)>, player: &str, messages: Vec<Message>) {
    for message in messages {
        if pending.len() >= MAX_PENDING_CHAT {
            pending.remove(0);
        }
        pending.push((player.to_owned(), message));
    }
}

/// The `tnt` chat logger's `TNTLogHelper.onPrimed`: remembers a TNT's first-tick
/// position and motion until it explodes.
pub(in crate::game) fn tnt_primed(id: u32, position: [f64; 3], velocity: [f64; 3]) {
    let mut state = lock();
    if !state.has_subscriber("tnt") {
        return;
    }
    state
        .tnt_snapshots
        .entry(id)
        .or_insert((position, velocity));
}

/// The `tnt` chat logger: the TNT exploded (`TNTLogHelper.onExploded`).
pub(in crate::game) fn tnt_exploded(id: u32, explode_pos: [f64; 3], game_time: i64) {
    let mut state = lock();
    let (primed_pos, primed_motion) = state
        .tnt_snapshots
        .remove(&id)
        .unwrap_or((explode_pos, [0.0; 3]));
    let subscribers = state.registry.subscriber_options("tnt");
    if subscribers.is_empty() {
        return;
    }
    if game_time != state.tnt_last_tick {
        state.tnt_last_tick = game_time;
        state.tnt_count = 0;
    }
    state.tnt_count = state.tnt_count.saturating_add(1);
    let count = state.tnt_count;
    for (name, option) in subscribers {
        let messages = loggers::tnt_messages(
            &option,
            count,
            game_time,
            primed_pos,
            primed_motion,
            explode_pos,
        );
        push_pending_chat(&mut state.pending_chat, &name, messages);
    }
}

fn trajectory_tick(kind: u8, log: &str, id: u32, position: [f64; 3], velocity: [f64; 3]) {
    let mut state = lock();
    if !state.has_subscriber(log) {
        return;
    }
    let key = (kind, id);
    if !state.trajectories.contains_key(&key)
        && state.trajectories.len() >= MAX_TRAJECTORY_ENTRIES
        && let Some(victim) = state.trajectories.keys().next().copied()
    {
        state.trajectories.remove(&victim);
    }
    let points = state.trajectories.entry(key).or_default();
    if points.len() < MAX_TRAJECTORY_POINTS {
        points.push(TrajectoryPoint {
            pos: position,
            motion: velocity,
        });
    }
}

fn trajectory_finish(kind: u8, log: &str, id: u32) {
    let mut state = lock();
    let Some(points) = state.trajectories.remove(&(kind, id)) else {
        return;
    };
    if points.is_empty() {
        return;
    }
    let subscribers = state.registry.subscriber_options(log);
    if subscribers.is_empty() {
        return;
    }
    for (name, option) in subscribers {
        let messages = loggers::trajectory_messages(&option, &points);
        push_pending_chat(&mut state.pending_chat, &name, messages);
    }
}

/// The `projectiles` trajectory logger: one point per projectile tick (HEAD), for every
/// projectile (arrows, thrown items, tridents, hurting projectiles, wind charges,
/// shulker bullets, LlamaSpit, ...; Carpet 1.4.169 skipped LlamaSpit, logged here as a
/// phase-4 extension).
pub(in crate::game) fn projectile_tick(id: u32, position: [f64; 3], velocity: [f64; 3]) {
    trajectory_tick(0, "projectiles", id, position, velocity);
}

/// The `projectiles` trajectory logger: the projectile landed, was picked up,
/// hit an entity or was removed.
pub(in crate::game) fn projectile_finish(id: u32) {
    trajectory_finish(0, "projectiles", id);
}

/// The `fallingBlocks` trajectory logger: one point per falling-block tick (HEAD).
pub(in crate::game) fn falling_tick(id: u32, position: [f64; 3], velocity: [f64; 3]) {
    trajectory_tick(1, "fallingBlocks", id, position, velocity);
}

/// The `fallingBlocks` trajectory logger: the block landed, dropped or was removed.
pub(in crate::game) fn falling_finish(id: u32) {
    trajectory_finish(1, "fallingBlocks", id);
}

/// The `explosions` chat logger: one entity the blast pushed.
pub(in crate::game) fn explosion_impact(
    entity_type: &str,
    pos: [f64; 3],
    push: [f64; 3],
    is_tnt: bool,
) {
    let mut state = lock();
    if !state.has_subscriber("explosions") {
        return;
    }
    state.current_impacts.push(ExplosionImpact {
        entity: entity_type.to_owned(),
        pos,
        push,
        is_tnt,
    });
}

/// The `explosions` chat logger: one explosion finished hurting entities and
/// pushing them; its impacts were collected by [`explosion_impact`].
pub(in crate::game) fn explosion_done(
    center: [f64; 3],
    power: f32,
    fire: bool,
    interaction: &str,
    affects_blocks: bool,
    game_time: i64,
) {
    let mut state = lock();
    let impacts = std::mem::take(&mut state.current_impacts);
    let subscribers = state.registry.subscriber_options("explosions");
    if subscribers.is_empty() {
        return;
    }
    let new_game_tick = game_time != state.explosion_last_tick;
    if new_game_tick {
        state.explosion_last_tick = game_time;
        state.explosion_count = 0;
    }
    state.explosion_count = state.explosion_count.saturating_add(1);
    let count = state.explosion_count;
    let event = ExplosionEvent {
        game_time,
        center,
        power,
        fire,
        interaction: interaction.to_owned(),
        affects_blocks,
        new_game_tick,
        impacts,
        count,
    };
    for (name, option) in subscribers {
        let messages = loggers::explosion_messages(&option, &event);
        push_pending_chat(&mut state.pending_chat, &name, messages);
    }
}

/// The `pathfinding` chat logger: one `createPath` moved here from the
/// gameplay hook (or from `mobs/nav.rs` via `lan::take_pathfinding_events`).
pub(in crate::game) fn pathfinding_event(
    elapsed_ms: f64,
    successful: bool,
    entity_pos: [f64; 3],
    target_pos: [f64; 3],
) {
    let mut state = lock();
    if !state.has_subscriber("pathfinding") {
        return;
    }
    if state.pending_pathfinding.len() >= MAX_PENDING_PATHFINDING {
        state.pending_pathfinding.remove(0);
    }
    state.pending_pathfinding.push(PathfindingEvent {
        elapsed_ms,
        successful,
        entity_pos,
        target_pos,
    });
}

/// Sends queued chat-logger lines (`SystemChat`) to their online subscribers.
/// Runs every server tick; while `game.lan` is absent the lines stay queued
/// (bounded by [`MAX_PENDING_CHAT`]), and a subscriber who has gone offline is
/// skipped.
fn flush_chat(game: &mut Game) {
    let pending = {
        let mut state = lock();
        if state.pending_chat.is_empty() || game.lan.is_none() {
            return;
        }
        std::mem::take(&mut state.pending_chat)
    };
    let Some(host) = game.lan.as_ref() else {
        return;
    };
    for (name, message) in pending {
        let Some(conn) = host
            .hub
            .guests
            .iter()
            .find(|g| g.placed && g.name == name)
            .map(|g| g.conn)
        else {
            continue;
        };
        let text = to_text(&message);
        let content = component_nbt(&text.component());
        host.hub.send_to(
            conn,
            &C::SystemChat(play::SystemChat {
                content,
                overlay: false,
            }),
        );
    }
}

/// Sends the `pathfinding` logger's particle lines: every queued event (from
/// `lan::take_pathfinding_events`, which `mobs/nav.rs` fills) and every
/// `pathfinding_event` for each online subscriber, each viewer checked against
/// the 1000-block limit in [`loggers::pathfinding_line`].
fn flush_pathfinding(game: &mut Game) {
    let events = take_pathfinding_events();
    let subscribed = {
        let state = lock();
        let subscribed = state.has_subscriber("pathfinding");
        set_pathfinding_hook(subscribed);
        subscribed
    };
    for event in events {
        if subscribed {
            pathfinding_event(
                event.elapsed_ms,
                event.successful,
                event.entity_pos,
                event.target_pos,
            );
        }
    }
    let (pending, subscribers) = {
        let mut state = lock();
        if !subscribed {
            state.pending_pathfinding.clear();
            return;
        }
        if game.lan.is_none() {
            return;
        }
        let subscribers = state.registry.subscriber_options("pathfinding");
        let pending = std::mem::take(&mut state.pending_pathfinding);
        (pending, subscribers)
    };
    if pending.is_empty() || subscribers.is_empty() {
        return;
    }
    let Some(host) = game.lan.as_ref() else {
        return;
    };
    for event in pending {
        for (name, option) in &subscribers {
            let Some((conn, viewer_pos)) = host
                .hub
                .guests
                .iter()
                .find(|g| g.placed && g.name.as_str() == name.as_str())
                .map(|g| (g.conn, g.position))
            else {
                continue;
            };
            let Some(line) = loggers::pathfinding_line(
                option,
                event.elapsed_ms,
                event.successful,
                event.entity_pos,
                event.target_pos,
                viewer_pos,
            ) else {
                continue;
            };
            let dust = ParticleOptions::dust(line.dust, 0.5);
            let happy = line.happy;
            for point in line.points {
                if let Some(packet) =
                    super::super::lan_particles::single_particle_packet(&host.hub, &dust, point)
                {
                    host.hub.send_to(conn, &packet);
                }
            }
            let marker = if happy {
                ParticleType::HappyVillager
            } else {
                ParticleType::AngryVillager
            };
            let marker = ParticleOptions::simple(marker);
            if let Some(packet) = super::super::lan_particles::single_particle_packet(
                &host.hub,
                &marker,
                event.target_pos,
            ) {
                host.hub.send_to(conn, &packet);
            }
        }
    }
}

/// The `mobcaps` HUD line for `_dim`: its `spawnable` chunks and per-category counts against
/// the caps `capacity * spawnable / 289`, in Carpet/MiniHUD's compact comma-separated form:
/// eight `count/cap` values in category order (Monster, Creature, Ambient, Axolotls,
/// Underground Water Creature, Water Creature, Water Ambient, Misc), no dimension prefix, no
/// names and no spaces. MiniHUD's `PATTERN_CARPET_MOBCAPS` matches the whole line; Misc has
/// capacity 0 and so a cap of 0, and negative counts of spawnable chunks clamp caps to 0.
fn mobcap_line(_dim: &str, spawnable: i32, counts: [i32; 8]) -> String {
    let parts: Vec<String> = MOBCAP_CAPACITIES
        .iter()
        .zip(counts)
        .map(|(capacity, count)| {
            let cap = (i64::from(*capacity) * i64::from(spawnable) / 289).max(0);
            format!("{count}/{cap}")
        })
        .collect();
    parts.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggestions(args: &str) -> (usize, Vec<String>) {
        complete(args).unwrap()
    }

    #[test]
    fn complete_first_word_lists_loggers_and_clear() {
        assert!(complete("").is_none());
        let (start, list) = suggestions(" ");
        assert_eq!(start, 1);
        let mut expected: Vec<String> = loggers::logger_names_sorted()
            .into_iter()
            .map(str::to_owned)
            .collect();
        expected.push("clear".to_owned());
        assert_eq!(list, expected);
        let (start, list) = suggestions(" c");
        assert_eq!(start, 1);
        assert_eq!(list, vec!["counter".to_owned(), "clear".to_owned()]);
        let (start, list) = suggestions(" T");
        assert_eq!(start, 1);
        assert_eq!(list, vec!["tnt".to_owned(), "tps".to_owned()]);
    }

    #[test]
    fn complete_options_and_clear_after_a_logger() {
        let (start, list) = suggestions(" tnt ");
        assert_eq!(start, 5);
        assert_eq!(
            list,
            vec!["brief".to_owned(), "full".to_owned(), "clear".to_owned()]
        );
        let (start, list) = suggestions(" tnt f");
        assert_eq!(start, 5);
        assert_eq!(list, vec!["full".to_owned()]);
        let (start, list) = suggestions(" tps ");
        assert_eq!(start, 5);
        assert_eq!(list, vec!["clear".to_owned()]);
        assert_eq!(complete(" tnt full "), Some((10, Vec::new())));
        assert!(complete(" clear ").is_none());
        assert!(complete(" bogus ").is_none());
        assert!(complete(" tnt full bob ").is_none());
    }

    #[test]
    fn mobcap_line_emits_compact_carpet_minihud_format() {
        let line = mobcap_line("minecraft:overworld", 289, [3, 1, 0, 0, 0, 0, 0, 5]);
        assert_eq!(line, "3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0");
        let line = mobcap_line("minecraft:the_nether", 0, [0; 8]);
        assert_eq!(line, "0/0,0/0,0/0,0/0,0/0,0/0,0/0,0/0");
        let line = mobcap_line("minecraft:the_end", 144, [2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(line, "2/34,3/4,4/7,5/2,6/2,7/2,8/9,9/0");
        let line = mobcap_line("custom:dim", -289, [0; 8]);
        assert_eq!(line, "0/0,0/0,0/0,0/0,0/0,0/0,0/0,0/0");
    }

    fn locked_state() -> std::sync::MutexGuard<'static, ()> {
        static TEST_STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = TEST_STATE.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        guard
    }

    fn take_pending() -> Vec<(String, Message)> {
        let mut state = lock();
        std::mem::take(&mut state.pending_chat)
    }

    #[test]
    fn tnt_hooks_queue_brief_and_full_lines() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "tnt", Some("brief"))
                .unwrap();
            state.registry.on_player_connect("carol", false, "");
            state
                .registry
                .subscribe("carol", "tnt", Some("full"))
                .unwrap();
            state.registry.on_player_connect("bob", false, "");
            state
                .registry
                .subscribe("bob", "tnt", Some("brief"))
                .unwrap();
            state.registry.on_player_disconnect("bob");
        }
        tnt_primed(7, [1.0, 2.0, 3.0], [0.0, 0.2, 0.0]);
        // Later ticks keep the first snapshot.
        tnt_primed(7, [9.0, 9.0, 9.0], [9.0, 9.0, 9.0]);
        tnt_exploded(7, [1.5, 2.25, 3.5], 100);
        let pending = take_pending();
        assert_eq!(pending.len(), 2, "{pending:?}");
        assert!(pending.iter().all(|(name, _)| name != "bob"));
        let alice = pending.iter().find(|(name, _)| name == "alice").unwrap();
        let carol = pending.iter().find(|(name, _)| name == "carol").unwrap();
        let alice_text = alice.1.plain();
        assert!(alice_text.starts_with("P ["), "{alice_text}");
        assert!(alice_text.contains("1.0, 2.0, 3.0"), "{alice_text}");
        assert!(alice_text.contains(" 0.0, 0.2, 0.0"), "{alice_text}");
        assert!(alice_text.contains("E ["), "{alice_text}");
        let carol_text = carol.1.plain();
        assert!(carol_text.contains("#1 @100 : P ["), "{carol_text}");
        assert!(
            carol_text.contains("1.000000, 2.000000, 3.000000"),
            "{carol_text}"
        );

        // Same tick: the count increments; a new game tick resets it.
        tnt_exploded(8, [0.0, 0.0, 0.0], 100);
        tnt_exploded(9, [0.0, 0.0, 0.0], 101);
        let pending = take_pending();
        let carol_lines: Vec<String> = pending
            .iter()
            .filter(|(name, _)| name == "carol")
            .map(|(_, message)| message.plain())
            .collect();
        assert_eq!(carol_lines.len(), 2, "{carol_lines:?}");
        assert!(carol_lines[0].contains("#2 @100 : P ["), "{carol_lines:?}");
        assert!(carol_lines[1].contains("#1 @101 : P ["), "{carol_lines:?}");
        reset();
    }

    #[test]
    fn trajectory_hooks_queue_brief_and_full_lines() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "projectiles", Some("brief"))
                .unwrap();
            state.registry.on_player_connect("carol", false, "");
            state
                .registry
                .subscribe("carol", "fallingBlocks", Some("full"))
                .unwrap();
        }
        projectile_tick(9, [0.0, 64.0, 0.0], [1.0, 0.0, 0.0]);
        projectile_tick(9, [1.0, 64.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(lock().pending_chat.is_empty(), "nothing until finish");
        projectile_finish(9);
        let pending = take_pending();
        assert_eq!(pending.len(), 2, "{pending:?}");
        assert!(pending.iter().all(|(name, _)| name == "alice"));
        assert_eq!(pending[0].1.plain(), "");
        assert_eq!(pending[1].1.plain(), "  x  x");

        falling_tick(3, [0.5, 70.0, 0.5], [0.0, 0.5, 0.0]);
        falling_finish(3);
        let pending = take_pending();
        assert_eq!(pending.len(), 2, "{pending:?}");
        assert!(pending.iter().all(|(name, _)| name == "carol"));
        assert_eq!(pending[0].1.plain(), "---------");
        let line = pending[1].1.plain();
        assert!(
            line.starts_with("tick:   0 pos [ 0.5, 70.0, 0.5 ]"),
            "{line}"
        );
        assert!(line.contains("mot [ 0.0, 0.5, 0.0 ]"), "{line}");

        // The loggers do not cross, and an unknown id finishes nothing.
        projectile_finish(9);
        falling_finish(3);
        assert!(lock().pending_chat.is_empty());
        reset();
    }

    #[test]
    fn pending_chat_is_capped_at_1024_lines() {
        let _guard = locked_state();
        let mut pending = Vec::new();
        for i in 0..(MAX_PENDING_CHAT + 5) {
            push_pending_chat(
                &mut pending,
                "alice",
                vec![loggers::packets_message(i as u64, 0)],
            );
        }
        assert_eq!(pending.len(), MAX_PENDING_CHAT);
        assert_eq!(pending[0].0, "alice");
        assert_eq!(pending[0].1.plain(), "I/5 O/0");
        assert_eq!(
            pending.last().unwrap().1.plain(),
            format!("I/{} O/0", MAX_PENDING_CHAT + 4)
        );
        reset();
    }

    #[test]
    fn trajectory_points_are_capped_at_2048() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "projectiles", Some("brief"))
                .unwrap();
        }
        for i in 0..(MAX_TRAJECTORY_POINTS + 5) {
            projectile_tick(7, [i as f64, 64.0, 0.0], [0.0; 3]);
        }
        {
            let state = lock();
            let points = state.trajectories.get(&(0, 7)).expect("trajectory");
            assert_eq!(points.len(), MAX_TRAJECTORY_POINTS);
            assert_eq!(points[0].pos, [0.0, 64.0, 0.0]);
            assert_eq!(
                points.last().unwrap().pos,
                [(MAX_TRAJECTORY_POINTS - 1) as f64, 64.0, 0.0]
            );
        }
        projectile_finish(7);
        let pending = take_pending();
        // Brief: the leading empty line plus ceil(2048 / 20) = 103 lines of `x` marks.
        assert_eq!(pending.len(), 1 + MAX_TRAJECTORY_POINTS.div_ceil(20));
        assert_eq!(pending[0].1.plain(), "");
        assert_eq!(
            pending.last().unwrap().1.plain(),
            "  x".repeat(MAX_TRAJECTORY_POINTS % 20)
        );
        assert!(lock().trajectories.is_empty());
        reset();
    }

    #[test]
    fn trajectory_entries_are_capped_at_4096_keys() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "projectiles", Some("brief"))
                .unwrap();
        }
        for id in 0..=(MAX_TRAJECTORY_ENTRIES as u32) {
            projectile_tick(id, [0.0; 3], [0.0; 3]);
        }
        {
            let state = lock();
            assert_eq!(state.trajectories.len(), MAX_TRAJECTORY_ENTRIES);
            assert!(
                state
                    .trajectories
                    .contains_key(&(0, MAX_TRAJECTORY_ENTRIES as u32))
            );
        }
        reset();
        assert!(lock().trajectories.is_empty());
    }

    #[test]
    fn reset_clears_logger_state_and_pending_queues() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "projectiles", Some("brief"))
                .unwrap();
            state
                .registry
                .subscribe("alice", "pathfinding", Some("20"))
                .unwrap();
            state
                .registry
                .subscribe("alice", "explosions", Some("brief"))
                .unwrap();
        }
        projectile_tick(1, [1.0, 2.0, 3.0], [0.0; 3]);
        pathfinding_event(25.0, true, [0.0; 3], [1.0; 3]);
        explosion_impact("minecraft:zombie", [0.0; 3], [0.0; 3], false);
        {
            let mut state = lock();
            push_pending_chat(
                &mut state.pending_chat,
                "alice",
                vec![loggers::packets_message(1, 2)],
            );
        }
        reset();
        let state = lock();
        assert!(state.trajectories.is_empty());
        assert!(state.pending_chat.is_empty());
        assert!(state.pending_pathfinding.is_empty());
        assert!(state.current_impacts.is_empty());
        assert!(state.registry.subscriptions.is_empty());
    }

    #[test]
    fn explosion_hooks_queue_brief_and_full_messages() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "explosions", Some("brief"))
                .unwrap();
            state.registry.on_player_connect("carol", false, "");
            state
                .registry
                .subscribe("carol", "explosions", Some("full"))
                .unwrap();
        }
        explosion_impact("minecraft:tnt", [1.0, 2.0, 3.0], [0.0, 0.2, 0.0], true);
        explosion_done([1.0, 2.0, 3.0], 4.0, false, "DESTROY", true, 200);
        let pending = take_pending();
        let alice: Vec<String> = pending
            .iter()
            .filter(|(name, _)| name == "alice")
            .map(|(_, message)| message.plain())
            .collect();
        let carol: Vec<String> = pending
            .iter()
            .filter(|(name, _)| name == "carol")
            .map(|(_, message)| message.plain())
            .collect();
        assert_eq!(alice.len(), 2, "{alice:?}");
        assert_eq!(alice[0], "tick : 200");
        assert_eq!(alice[1], "#1 -> [ 1.0, 2.0, 3.0 ]  (affects blocks)");
        assert_eq!(carol.len(), 8, "{carol:?}");
        assert_eq!(carol[0], "tick : 200");
        assert_eq!(carol[1], "#1 -> [ 1.0, 2.0, 3.0 ]");
        assert_eq!(carol[2], "affects blocks");
        assert_eq!(carol[3], "doesn't create fire");
        assert_eq!(carol[4], "power 4.0");
        assert_eq!(carol[5], "destruction DESTROY");
        assert_eq!(carol[6], "affected entities");
        assert_eq!(
            carol[7],
            "  - TNT [ 1.0, 2.0, 3.0 ]  dV [ 0.0, 0.2, 0.0 ]  minecraft:tnt"
        );

        // Another blast in the same tick counts up; one on the next tick starts again.
        explosion_done([0.0, 0.0, 0.0], 4.0, true, "KEEP", false, 200);
        explosion_done(
            [0.0, 0.0, 0.0],
            4.0,
            false,
            "DESTROY_WITH_DECAY",
            false,
            201,
        );
        let pending = take_pending();
        let carol: Vec<String> = pending
            .iter()
            .filter(|(name, _)| name == "carol")
            .map(|(_, message)| message.plain())
            .collect();
        assert!(
            carol
                .iter()
                .any(|line| line.starts_with("#2 -> [ 0.0, 0.0, 0.0 ]")),
            "{carol:?}"
        );
        assert!(
            carol
                .iter()
                .any(|line| line.starts_with("#1 -> [ 0.0, 0.0, 0.0 ]")),
            "{carol:?}"
        );
        assert_eq!(
            carol
                .iter()
                .filter(|line| line.as_str() == "tick : 201")
                .count(),
            1
        );
        assert_eq!(
            carol
                .iter()
                .filter(|line| line.as_str() == "w None")
                .count(),
            0
        );
        assert!(
            carol.iter().any(|line| line.as_str() == "None"),
            "{carol:?}"
        );

        // Without a subscriber, impacts are dropped when the blast finishes.
        reset();
        explosion_impact("minecraft:zombie", [0.0; 3], [0.0; 3], false);
        explosion_done([0.0; 3], 1.0, false, "KEEP", false, 300);
        assert!(lock().pending_chat.is_empty());
        assert!(lock().current_impacts.is_empty());
        reset();
    }

    #[test]
    fn explosion_hooks_group_destroyed_and_decoration_impacts() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "explosions", Some("full"))
                .unwrap();
        }
        for _ in 0..2 {
            explosion_impact("minecraft:item", [1.0, 64.0, 1.0], [0.0, 0.5, 0.0], false);
        }
        explosion_impact("minecraft:armor_stand", [2.0, 64.0, 2.0], [0.0; 3], false);
        explosion_impact("minecraft:painting", [3.0, 64.0, 3.0], [0.0; 3], false);
        explosion_impact(
            "minecraft:glow_item_frame",
            [4.0, 64.0, 4.0],
            [0.0; 3],
            false,
        );
        explosion_done([0.0, 64.0, 0.0], 4.0, false, "DESTROY", true, 400);
        let pending = take_pending();
        let lines: Vec<String> = pending.iter().map(|(_, m)| m.plain()).collect();
        assert!(
            lines
                .iter()
                .any(|l| l == "  - [ 1.0, 64.0, 1.0 ]  dV [ 0.0, 0.5, 0.0 ]  minecraft:item (2)"),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("minecraft:armor_stand")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("minecraft:painting")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("minecraft:glow_item_frame")),
            "{lines:?}"
        );
        reset();
    }

    /// Explosion impacts of an end crystal destroyed by the blast and of the
    /// dragon's body/parts and whole-dragon push are grouped and serialized like
    /// every other affected entity.
    #[test]
    fn end_crystal_and_dragon_impacts_keep_grouping_and_order() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("carol", false, "");
            state
                .registry
                .subscribe("carol", "explosions", Some("full"))
                .unwrap();
        }
        explosion_impact(
            "minecraft:end_crystal",
            [1.0, 64.0, 2.0],
            [1.0, 0.5, 0.0],
            false,
        );
        explosion_impact(
            "minecraft:ender_dragon",
            [3.0, 70.0, -1.0],
            [0.5, 0.0, 1.0],
            false,
        );
        explosion_impact("minecraft:ender_dragon", [4.0, 70.0, -1.0], [0.0; 3], false);
        explosion_impact(
            "minecraft:ender_dragon",
            [3.0, 70.0, -1.0],
            [0.5, 0.0, 1.0],
            false,
        );
        explosion_done([0.0, 64.0, 0.0], 6.0, false, "DESTROY", true, 500);
        let pending = take_pending();
        let lines: Vec<String> = pending.iter().map(|(_, m)| m.plain()).collect();
        // 6 header lines (tick + 5 explosion fields) + "affected entities" + 3 impacts.
        assert_eq!(lines.len(), 10, "{lines:?}");
        assert_eq!(
            lines[7],
            "  - [ 1.0, 64.0, 2.0 ]  dV [ 1.0, 0.5, 0.0 ]  minecraft:end_crystal"
        );
        assert_eq!(
            lines[8],
            "  - [ 3.0, 70.0, -1.0 ]  dV [ 0.5, 0.0, 1.0 ]  minecraft:ender_dragon (2)"
        );
        assert_eq!(
            lines[9],
            "  - [ 4.0, 70.0, -1.0 ]  dV [ 0.0, 0.0, 0.0 ]  minecraft:ender_dragon"
        );
        reset();
    }

    #[test]
    fn pathfinding_event_hook_queues_and_caps() {
        let _guard = locked_state();
        {
            let mut state = lock();
            state.registry.on_player_connect("alice", false, "");
            state
                .registry
                .subscribe("alice", "pathfinding", Some("20"))
                .unwrap();
        }
        pathfinding_event(25.0, true, [0.0; 3], [10.5, 64.0, 0.5]);
        {
            let state = lock();
            assert_eq!(state.pending_pathfinding.len(), 1);
            assert_eq!(state.pending_pathfinding[0].elapsed_ms, 25.0);
            assert!(state.pending_pathfinding[0].successful);
            assert_eq!(state.pending_pathfinding[0].target_pos, [10.5, 64.0, 0.5]);
        }
        for i in 0..(MAX_PENDING_PATHFINDING + 5) {
            pathfinding_event(i as f64, false, [0.0; 3], [1.0; 3]);
        }
        {
            let state = lock();
            assert_eq!(state.pending_pathfinding.len(), MAX_PENDING_PATHFINDING);
            assert_eq!(
                state.pending_pathfinding.last().unwrap().elapsed_ms,
                (MAX_PENDING_PATHFINDING + 4) as f64
            );
        }
        reset();
        pathfinding_event(1.0, true, [0.0; 3], [1.0; 3]);
        assert!(lock().pending_pathfinding.is_empty(), "no subscriber");
        reset();
    }
}
