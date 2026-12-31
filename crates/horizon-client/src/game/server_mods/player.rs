//! Carpet's `/player` command and fake players: the game's glue to
//! `horizon_server_mods::player_actions`.
//!
//! The command drives the `ActionPack`s in [`STATE`] from server ticks. Fake
//! players are ordinary `Guest`s with a high connection id, a channel sender
//! whose receiver is drained every tick and a `placed` entry in the hub; the
//! hub's usual tracking, player list and packet machinery then sees them like
//! any other player. Real players may be controlled by operators where Carpet
//! allows it, but movement and killing are limited to fake players.

use super::commands::{Line, answer};
use crate::game::commands::Target;
use crate::game::lan::LanHost;
use crate::game::{Dim, Game, GuestUse, Hit, InteractTarget};
use horizon_client::first_person::Hand;
use horizon_client::items::ItemStack;
use horizon_client::lan::guest::Guest;
use horizon_client::lan::hub::TickCtx;
use horizon_client::lan::{Joined, Out, PlayerSender};
use horizon_client::mobs::equine;
use horizon_client::motion::MotionWorld;
use horizon_client::server::user_lists::NameAndId;
use horizon_client::sprint::Keys;
use horizon_client::text::Text;
use horizon_core::geometry::{Direction, Vec3};
use horizon_protocol::packets::configuration::ClientInformation;
use horizon_protocol::packets::play::{self, Clientbound as C};
use horizon_server_mods::player_actions::{
    self, Action, ActionPack, ActionSpec, ActionType, DropSlot, Look, Move, PlayerAction,
    SpawnOptions, valid_player_name,
};
use horizon_world::view_direction::view_vector;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI32, AtomicUsize};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// A fake player's standing eye height (`Player.getStandingEyeHeight`).
const EYE_HEIGHT: f64 = 1.62;
/// The survival reach of a `use` or `attack` action's ray (creative: 5).
const USE_REACH: f64 = 4.5;
/// The chunk view distance a fake player is created with.
const FAKE_VIEW_DISTANCE: i32 = 10;
/// Fake connection ids live above real ones.
const FAKE_FIRST_CONN: u32 = 0x8000_0000;

/// The `/player` subcommands, in the order completion lists them.
const SUBCOMMANDS: [&str; 21] = [
    "stop",
    "use",
    "attack",
    "jump",
    "drop",
    "dropStack",
    "swapHands",
    "hotbar",
    "kill",
    "shadow",
    "mount",
    "dismount",
    "sneak",
    "unsneak",
    "sprint",
    "unsprint",
    "look",
    "turn",
    "move",
    "spawn",
    "remove",
];
/// Action repetition keywords.
const ACTION_SPECS: [&str; 3] = ["once", "continuous", "interval"];
/// Both forms a `drop`/`dropStack` argument can take: repetition or slot.
const DROP_VALUES: [&str; 6] = [
    "once",
    "continuous",
    "interval",
    "all",
    "mainhand",
    "offhand",
];
const DIRECTIONS: [&str; 7] = ["north", "south", "east", "west", "up", "down", "at"];
const TURNS: [&str; 3] = ["left", "right", "back"];
const MOVES: [&str; 4] = ["forward", "backward", "left", "right"];
const GAMEMODES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];
/// Dimension names accepted by `spawn in <dimension>`.
const DIMENSIONS: [&str; 5] = ["overworld", "the_nether", "the_end", "nether", "end"];
const HOTBAR: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

struct PlayerState {
    packs: HashMap<u32, ActionPack>,
    fake: HashSet<u32>,
    fake_names: Vec<String>,
    /// Keep the fake senders' receivers alive and drain them each tick.
    conns: Vec<(u32, Receiver<Out>)>,
    next_fake_conn: u32,
}

fn fresh_state() -> PlayerState {
    PlayerState {
        packs: HashMap::new(),
        fake: HashSet::new(),
        fake_names: Vec::new(),
        conns: Vec::new(),
        next_fake_conn: FAKE_FIRST_CONN,
    }
}

static STATE: LazyLock<Mutex<PlayerState>> = LazyLock::new(|| Mutex::new(fresh_state()));

fn lock() -> MutexGuard<'static, PlayerState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A world loaded (or unloaded): the fake players and their action packs start
/// fresh.
pub(super) fn init() {
    *lock() = fresh_state();
}

/// The world closed: back to the starting state.
pub(super) fn stop() {
    *lock() = fresh_state();
}

/// Whether `conn` is one of our fake players.
pub(in crate::game) fn is_fake(conn: u32) -> bool {
    lock().fake.contains(&conn)
}

/// A fresh fake connection id not in `state.fake` or `existing`.
fn fresh_fake_conn(state: &mut PlayerState, existing: &[u32]) -> u32 {
    loop {
        let candidate = state.next_fake_conn;
        state.next_fake_conn = candidate.wrapping_add(1).max(FAKE_FIRST_CONN);
        if !state.fake.contains(&candidate) && !existing.contains(&candidate) {
            return candidate;
        }
    }
}

/// Enters the dimension of the guest whose dimension id is `dimension`; returns
/// the level to restore with [`restore_dim`], if it changed.
fn enter_guest_dim(
    game: &mut Game,
    host: &mut LanHost,
    dimension: &str,
) -> Result<Option<Dim>, String> {
    let target = Dim::from_id(dimension);
    if target == game.dim {
        return Ok(None);
    }
    let back = game.dim;
    game.enter_level(Some(host), target)
        .map_err(|e| format!("could not open {dimension}: {e}"))?;
    Ok(Some(back))
}

fn restore_dim(game: &mut Game, host: &mut LanHost, back: Option<Dim>) {
    if let Some(back) = back
        && let Err(e) = game.enter_level(Some(host), back)
    {
        log::error!("could not reopen {}: {e}", back.id());
    }
}

/// Completions for the text after `player`, as typed so far: the byte offset
/// in `args` the suggestions replace, and the candidates.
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
                .filter(|item| item.to_lowercase().starts_with(&t))
                .map(|item| (*item).to_owned())
                .collect::<Vec<String>>(),
        ))
    };
    match words.as_slice() {
        [typed] => {
            let fake_names = {
                let state = lock();
                state.fake_names.clone()
            };
            let items: Vec<String> = ["Steve", "Alex"]
                .into_iter()
                .map(str::to_owned)
                .chain(fake_names)
                .collect();
            let t = typed.to_lowercase();
            Some((
                base,
                items
                    .into_iter()
                    .filter(|item| item.to_lowercase().starts_with(&t))
                    .collect(),
            ))
        }
        [_, typed] => prefix(&SUBCOMMANDS, offset(1), typed),
        [_, action, typed] if matches!(*action, "use" | "attack" | "jump" | "swapHands") => {
            prefix(&ACTION_SPECS, offset(2), typed)
        }
        [_, "drop" | "dropStack", typed] => prefix(&DROP_VALUES, offset(2), typed),
        [_, "look", typed] => prefix(&DIRECTIONS, offset(2), typed),
        [_, "turn", typed] => prefix(&TURNS, offset(2), typed),
        [_, "move", typed] => prefix(&MOVES, offset(2), typed),
        [_, "spawn", typed] => prefix(&["in", "at", "facing"], offset(2), typed),
        [_, "spawn", "in", typed] => {
            let mut items: Vec<&str> = GAMEMODES.to_vec();
            items.extend_from_slice(&DIMENSIONS);
            prefix(items.as_slice(), offset(3), typed)
        }
        [_, "spawn", "in", _, typed] => prefix(&["in", "at", "facing"], offset(4), typed),
        [_, "mount", typed] => prefix(&["anything"], offset(2), typed),
        [_, "hotbar", typed] => prefix(&HOTBAR, offset(2), typed),
        _ => None,
    }
}

/// Runs `/player <args>` for a source of `permission`: true when the command
/// was handled (including its failures).
pub(super) fn run_command(game: &mut Game, args: &str, permission: u8) -> bool {
    let allowed = super::with_state(|s| {
        s.carpet
            .as_ref()
            .map(|c| c.command_rule_allows("commandPlayer", permission))
    })
    .flatten();
    if allowed != Some(true) {
        answer(game, vec![Line::Unknown]);
        return true;
    }
    let request = match player_actions::parse(args) {
        Ok(request) => request,
        Err(lines) => {
            answer(
                game,
                lines
                    .into_iter()
                    .map(|line| Line::Failure(Text::literal(line)))
                    .collect(),
            );
            return true;
        }
    };
    let source_conn = game.lan_acting;
    let is_op = permission > 0;
    let PlayerRequestParts { name, action } = split_request(request);
    let outcome = (|| -> Result<(), String> {
        match action {
            PlayerAction::Spawn(options) => spawn_player(game, &name, options, source_conn),
            PlayerAction::Stop => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let conn = guest_conn(game, index).ok_or("The server is not running")?;
                let aborted = {
                    let mut state = lock();
                    state.packs.entry(conn).or_default().stop_all_mining()
                };
                clear_crack_in_lan(game, conn, aborted);
                release_fake_using_in_lan(game, conn);
                if let Some(guest) = game
                    .lan
                    .as_mut()
                    .and_then(|host| host.hub.guests.get_mut(index))
                {
                    guest.sneaking = false;
                    guest.sprinting = false;
                }
                Ok(())
            }
            PlayerAction::Action { action: kind, spec } => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let conn = guest_conn(game, index).ok_or("The server is not running")?;
                let action = match spec {
                    ActionSpec::Once => Action::once(),
                    ActionSpec::Continuous => Action::continuous(),
                    ActionSpec::Interval(ticks) => Action::interval(ticks),
                };
                let aborted = {
                    let mut state = lock();
                    state
                        .packs
                        .entry(conn)
                        .or_default()
                        .replace_action(kind, Some(action))
                };
                clear_crack_in_lan(game, conn, aborted);
                // Replacing the Use action stops the item in use, as Carpet's
                // `USE.inactiveTick` releases it.
                if kind == ActionType::Use {
                    release_fake_using_in_lan(game, conn);
                }
                Ok(())
            }
            PlayerAction::Drop { slot, drop_stack } => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let dim = host.hub.guests[index].dimension.clone();
                let back = match enter_guest_dim(game, &mut host, &dim) {
                    Ok(back) => back,
                    Err(e) => {
                        game.lan = Some(host);
                        return Err(e);
                    }
                };
                let mut stacks = Vec::new();
                {
                    let guest = &mut host.hub.guests[index];
                    match slot {
                        DropSlot::All => {
                            for entry in guest.inventory.iter_mut() {
                                take_drop_item(entry, drop_stack, &mut stacks);
                            }
                            take_drop_item(&mut guest.offhand, drop_stack, &mut stacks);
                        }
                        DropSlot::Mainhand => {
                            let selected = guest.selected;
                            if let Some(entry) = guest.inventory.get_mut(selected) {
                                take_drop_item(entry, drop_stack, &mut stacks);
                            }
                        }
                        DropSlot::Offhand => {
                            take_drop_item(&mut guest.offhand, drop_stack, &mut stacks);
                        }
                        DropSlot::Slot(slot) => match slot {
                            0..=35 => {
                                if let Some(entry) = guest.inventory.get_mut(slot as usize) {
                                    take_drop_item(entry, drop_stack, &mut stacks);
                                }
                            }
                            40 => take_drop_item(&mut guest.offhand, drop_stack, &mut stacks),
                            _ => {}
                        },
                    }
                }
                game.drop_guest_items(&host, index, stacks);
                restore_dim(game, &mut host, back);
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Hotbar(slot) => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let selected = usize::try_from(slot.saturating_sub(1)).unwrap_or(0).min(8);
                let guest = &mut host.hub.guests[index];
                guest.selected = selected;
                guest.sent_selected = selected;
                guest.send(&C::SetHeldSlot(play::SetHeldSlot {
                    slot: selected as i32,
                }));
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Kill => {
                let index = re_move_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let conn = host.hub.guests[index].conn;
                let guest_name = host.hub.guests[index].name.clone();
                let dim = host.hub.guests[index].dimension.clone();
                let back = match enter_guest_dim(game, &mut host, &dim) {
                    Ok(back) => back,
                    Err(e) => {
                        game.lan = Some(host);
                        return Err(e);
                    }
                };
                release_fake_using(game, &mut host, conn);
                if game.kill_guest_as(&mut host, conn, "death.attack.genericKill") {
                    remove_fake(game, &mut host, conn, &guest_name, "Killed");
                }
                restore_dim(game, &mut host, back);
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Shadow => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                {
                    let host = game.lan.as_ref().ok_or("The server is not running")?;
                    let guest = &host.hub.guests[index];
                    if is_fake(guest.conn) {
                        return Err("Cannot shadow fake players".into());
                    }
                    if host.hub.singleplayer_owner == Some(guest.uuid) {
                        return Err("Cannot shadow single-player server owner".into());
                    }
                }
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let old_conn = host.hub.guests[index].conn;
                let shadow_name = host.hub.guests[index].name.clone();
                let existing: Vec<u32> = host.hub.guests.iter().map(|g| g.conn).collect();
                let (new_conn, new_sender) = {
                    let mut state = lock();
                    let new_conn = fresh_fake_conn(&mut state, &existing);
                    let (tx, rx) = mpsc::channel::<Out>();
                    state.conns.push((new_conn, rx));
                    state.fake.insert(new_conn);
                    if !state
                        .fake_names
                        .iter()
                        .any(|n| n.eq_ignore_ascii_case(&shadow_name))
                    {
                        state.fake_names.push(shadow_name.clone());
                    }
                    let pack = state.packs.remove(&old_conn).unwrap_or_default();
                    state.packs.insert(new_conn, pack);
                    let sender = PlayerSender::new(tx, Arc::new(AtomicUsize::new(0)));
                    (new_conn, sender)
                };
                if let Some(play) = host.play.remove(&old_conn) {
                    host.play.insert(new_conn, play);
                } else {
                    host.play.entry(new_conn).or_default();
                }
                if let Some(pose) = host.poses.remove(&old_conn) {
                    host.poses.insert(new_conn, pose);
                }
                for conn in host.mob_players.values_mut() {
                    if *conn == old_conn {
                        *conn = new_conn;
                    }
                }
                if let Some(combat) = game.guest_combat.remove(&old_conn) {
                    game.guest_combat.insert(new_conn, combat);
                }
                // Queued commands, level teleports and teleport notes for the
                // old connection follow the guest to its new one.
                for c in &mut host.commands {
                    if c.conn == old_conn {
                        c.conn = new_conn;
                    }
                }
                for t in &mut game.level_teleports {
                    if t.conn == old_conn {
                        t.conn = new_conn;
                    }
                }
                for note in &mut game.teleport_notes {
                    if note.conn == old_conn {
                        note.conn = new_conn;
                    }
                }
                // A level trip under way, quiet command batches and the
                // guest-keyed records of the levels follow the guest too.
                host.retarget_quiet_conn(old_conn, new_conn);
                for trip in &mut game.server_trips {
                    trip.retarget_conn(old_conn, new_conn);
                }
                game.levels.retarget_conn(old_conn, new_conn);
                crate::game::levels::retarget_conn_map(
                    &mut game.last_hurt_by_player,
                    old_conn,
                    new_conn,
                );
                crate::game::levels::retarget_conn_map(&mut game.love_cause, old_conn, new_conn);
                retarget_stabbed(&mut game.stabbed, old_conn, new_conn);
                let guest = &mut host.hub.guests[index];
                // The real connection is sent away; the fake one continues the
                // session (same entity id, position, rotation and inventory).
                guest
                    .sender
                    .disconnect(horizon_protocol::text::translatable(
                        "multiplayer.disconnect.duplicate_login",
                        &[],
                    ));
                guest.conn = new_conn;
                guest.sender = new_sender;
                guest.inbox.clear();
                guest.inbox_bytes = 0;
                guest.left_reason.clear();
                guest.awaiting_teleport = None;
                guest.awaiting_keeps_motion = false;
                // The prediction replay belongs to the old connection, and the
                // changes queued for it are dropped with it.
                guest.replay = None;
                guest
                    .changes
                    .get_mut()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Mount { anything } => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let conn = host.hub.guests[index].conn;
                let dim = host.hub.guests[index].dimension.clone();
                let back = match enter_guest_dim(game, &mut host, &dim) {
                    Ok(back) => back,
                    Err(e) => {
                        game.lan = Some(host);
                        return Err(e);
                    }
                };
                let (bounds, origin, current_vehicle, self_id) = {
                    let guest = &host.hub.guests[index];
                    (
                        guest.bounds().inflate(Vec3::new(3.0, 1.0, 3.0)),
                        guest.position,
                        guest.vehicle,
                        guest.entity_id,
                    )
                };
                let (lo, hi) = (bounds.min_position(), bounds.max_position());
                let inside = |p: [f64; 3]| {
                    p[0] >= lo.x
                        && p[0] <= hi.x
                        && p[1] >= lo.y
                        && p[1] <= hi.y
                        && p[2] >= lo.z
                        && p[2] <= hi.z
                };
                let best = {
                    let mut best: Option<(f64, i32, bool)> = None;
                    let mut consider = |id: i32, at: [f64; 3], interact: bool| {
                        if id == self_id
                            || u32::try_from(id)
                                .ok()
                                .is_some_and(|v| current_vehicle == Some(v))
                        {
                            return;
                        }
                        if !inside(at) {
                            return;
                        }
                        let d2 = (at[0] - origin[0]).powi(2)
                            + (at[1] - origin[1]).powi(2)
                            + (at[2] - origin[2]).powi(2);
                        if best.is_none_or(|(nearest, _, _)| d2 < nearest) {
                            best = Some((d2, id, interact));
                        }
                    };
                    if anything {
                        for target in game.level_candidates() {
                            let Some(id) = target_entity_id(target) else {
                                continue;
                            };
                            if let Target::Mob(mob) = target
                                && game
                                    .mobs
                                    .iter()
                                    .any(|m| m.id == mob && (m.removed || !m.alive()))
                            {
                                continue;
                            }
                            if let Some(at) = game.target_position(target) {
                                consider(id, at, false);
                            }
                        }
                        for cushion in &game.cushions {
                            if let Ok(id) = i32::try_from(cushion.id) {
                                let p = cushion.position;
                                consider(id, [p.x, p.y, p.z], false);
                            }
                        }
                    } else {
                        for boat in &game.boats {
                            if let Ok(id) = i32::try_from(boat.id) {
                                let p = boat.position;
                                consider(id, [p.x, p.y, p.z], false);
                            }
                        }
                        for cart in &game.carts {
                            if let Ok(id) = i32::try_from(cart.id) {
                                let p = cart.position;
                                consider(id, [p.x, p.y, p.z], false);
                            }
                        }
                        for mob in &game.mobs {
                            if mob.removed || !mob.alive() || !equine::is_equine(mob.species()) {
                                continue;
                            }
                            if let Ok(id) = i32::try_from(mob.id) {
                                let p = mob.position;
                                consider(id, [p.x, p.y, p.z], true);
                            }
                        }
                    }
                    best
                };
                let acting = game.lan_acting == Some(conn);
                if let Some((_, id, interact)) = best
                    && let Some(vehicle) = u32::try_from(id).ok()
                {
                    let before = host.hub.guests[index].vehicle;
                    if acting {
                        // The guest is already the player in place (its own
                        // command): act on `Game` directly.
                        if interact {
                            let held = game
                                .inventory
                                .get(game.selected)
                                .and_then(Option::as_ref)
                                .map(|stack| stack.item.to_string())
                                .unwrap_or_default();
                            if let Some(mi) = game.mobs.iter().position(|m| m.id == vehicle) {
                                let _ = game.interact_mount(mi, &held);
                            }
                        } else {
                            game.start_riding(vehicle);
                        }
                    } else if interact {
                        let held = host.hub.guests[index]
                            .inventory
                            .get(host.hub.guests[index].selected)
                            .and_then(Option::as_ref)
                            .map(|stack| stack.item.to_string())
                            .unwrap_or_default();
                        let boarded = game.as_guest(&mut host, conn, |g| {
                            if let Some(mi) = g.mobs.iter().position(|m| m.id == vehicle) {
                                let _ = g.interact_mount(mi, &held);
                            }
                        });
                        if boarded.is_some() {
                            game.guest_boarded(&mut host, conn, before);
                        }
                    } else {
                        let boarded = game.as_guest(&mut host, conn, |g| {
                            g.start_riding(vehicle);
                        });
                        if boarded.is_some() {
                            game.guest_boarded(&mut host, conn, before);
                        }
                    }
                    if let Some(g) = host.hub.guests.iter_mut().find(|g| g.conn == conn) {
                        g.awaiting_teleport = None;
                    }
                }
                restore_dim(game, &mut host, back);
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Dismount => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let conn = host.hub.guests[index].conn;
                let dim = host.hub.guests[index].dimension.clone();
                let back = match enter_guest_dim(game, &mut host, &dim) {
                    Ok(back) => back,
                    Err(e) => {
                        game.lan = Some(host);
                        return Err(e);
                    }
                };
                if game.lan_acting == Some(conn) {
                    game.stop_riding();
                } else {
                    let left = game.as_guest(&mut host, conn, |g| g.stop_riding());
                    if left.is_none()
                        && let Some(g) = host.hub.guests.iter_mut().find(|g| g.conn == conn)
                    {
                        g.stop_riding();
                    }
                }
                if let Some(g) = host.hub.guests.iter_mut().find(|g| g.conn == conn) {
                    g.awaiting_teleport = None;
                }
                restore_dim(game, &mut host, back);
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Sneak(on) => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let conn = guest_conn(game, index).ok_or("The server is not running")?;
                let (sneaking, sprinting) = {
                    let mut state = lock();
                    let pack = state.packs.entry(conn).or_default();
                    pack.set_sneaking(on);
                    (pack.sneaking, pack.sprinting)
                };
                if let Some(guest) = game
                    .lan
                    .as_mut()
                    .and_then(|host| host.hub.guests.get_mut(index))
                {
                    guest.sneaking = sneaking;
                    guest.sprinting = sprinting;
                }
                Ok(())
            }
            PlayerAction::Sprint(on) => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let conn = guest_conn(game, index).ok_or("The server is not running")?;
                let (sneaking, sprinting) = {
                    let mut state = lock();
                    let pack = state.packs.entry(conn).or_default();
                    pack.set_sprinting(on);
                    (pack.sneaking, pack.sprinting)
                };
                if let Some(guest) = game
                    .lan
                    .as_mut()
                    .and_then(|host| host.hub.guests.get_mut(index))
                {
                    guest.sneaking = sneaking;
                    guest.sprinting = sprinting;
                }
                Ok(())
            }
            PlayerAction::Look(look) => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let guest = &mut host.hub.guests[index];
                let (yaw, pitch) = match look {
                    Look::North => (180.0, 0.0),
                    Look::South => (0.0, 0.0),
                    Look::East => (-90.0, 0.0),
                    Look::West => (90.0, 0.0),
                    Look::Up => (guest.yaw, -90.0),
                    Look::Down => (guest.yaw, 90.0),
                    Look::At(target) => {
                        let eye = [
                            guest.position[0],
                            guest.position[1] + EYE_HEIGHT,
                            guest.position[2],
                        ];
                        look_angles(eye, target)
                    }
                    Look::Rot(yaw, pitch) => (yaw, pitch),
                };
                guest.yaw = yaw;
                guest.pitch = pitch.clamp(-90.0, 90.0);
                guest.head_yaw = yaw;
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Turn { yaw, pitch } => {
                let index = existing_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let guest = &mut host.hub.guests[index];
                guest.yaw = (guest.yaw + yaw) % 360.0;
                guest.pitch = (guest.pitch + pitch).clamp(-90.0, 90.0);
                guest.head_yaw = guest.yaw;
                game.lan = Some(host);
                Ok(())
            }
            PlayerAction::Move(movement) => {
                let index = re_move_guest(game, &name, source_conn, is_op)?;
                let conn = guest_conn(game, index).ok_or("The server is not running")?;
                let (sneaking, sprinting) = {
                    let mut state = lock();
                    let pack = state.packs.entry(conn).or_default();
                    match movement {
                        Move::Stop => pack.stop_movement(),
                        Move::Forward => pack.set_forward(1.0),
                        Move::Backward => pack.set_forward(-1.0),
                        Move::Left => pack.set_strafing(1.0),
                        Move::Right => pack.set_strafing(-1.0),
                    }
                    (pack.sneaking, pack.sprinting)
                };
                if let Some(guest) = game
                    .lan
                    .as_mut()
                    .and_then(|host| host.hub.guests.get_mut(index))
                {
                    guest.sneaking = sneaking;
                    guest.sprinting = sprinting;
                }
                Ok(())
            }
            PlayerAction::Remove => {
                let index = re_move_guest(game, &name, source_conn, is_op)?;
                let Some(mut host) = game.lan.take() else {
                    return Err("The server is not running".into());
                };
                let conn = host.hub.guests[index].conn;
                let guest_name = host.hub.guests[index].name.clone();
                release_fake_using_any_dim(game, &mut host, conn);
                remove_fake(game, &mut host, conn, &guest_name, "Removed");
                game.lan = Some(host);
                Ok(())
            }
        }
    })();
    if let Err(message) = outcome {
        answer(game, vec![Line::Failure(Text::literal(message))]);
    }
    true
}

/// `PlayerRequest` split so the name can be borrowed while its action moves.
struct PlayerRequestParts {
    name: String,
    action: PlayerAction,
}

fn split_request(request: player_actions::PlayerRequest) -> PlayerRequestParts {
    PlayerRequestParts {
        name: request.name,
        action: request.action,
    }
}

/// The index of the placed guest named `name` (case-insensitive).
fn guest_index(game: &Game, name: &str) -> Option<usize> {
    game.lan
        .as_ref()?
        .hub
        .guests
        .iter()
        .position(|g| g.placed && g.name.eq_ignore_ascii_case(name))
}

fn guest_conn(game: &Game, index: usize) -> Option<u32> {
    game.lan
        .as_ref()?
        .hub
        .guests
        .get(index)
        .map(|guest| guest.conn)
}

/// Carpet's `cantManipulate`: a non-operator player may not control another
/// real player (fake players and themselves are fine).
fn cant_manipulate(game: &Game, index: usize, source_conn: Option<u32>, is_op: bool) -> bool {
    let Some(source) = source_conn else {
        return false;
    };
    if is_op {
        return false;
    }
    let Some(guest) = game.lan.as_ref().and_then(|h| h.hub.guests.get(index)) else {
        return false;
    };
    guest.conn != source && !is_fake(guest.conn)
}

fn existing_guest(
    game: &Game,
    name: &str,
    source_conn: Option<u32>,
    is_op: bool,
) -> Result<usize, String> {
    let index =
        guest_index(game, name).ok_or_else(|| "Can only manipulate existing players".to_owned())?;
    if cant_manipulate(game, index, source_conn, is_op) {
        return Err("Non OP players can't control other real players".into());
    }
    Ok(index)
}

/// Carpet's `cantReMove`: only fake players can be moved or killed.
fn re_move_guest(
    game: &Game,
    name: &str,
    source_conn: Option<u32>,
    is_op: bool,
) -> Result<usize, String> {
    let index =
        guest_index(game, name).ok_or_else(|| "Can only manipulate existing players".to_owned())?;
    let conn = guest_conn(game, index).ok_or("The server is not running")?;
    if !is_fake(conn) {
        return Err("Only fake players can be moved or killed".into());
    }
    if cant_manipulate(game, index, source_conn, is_op) {
        return Err("Non OP players can't control other real players".into());
    }
    Ok(index)
}

/// Takes one item, or the whole stack, out of `slot` into `out`.
fn take_drop_item(slot: &mut Option<ItemStack>, whole_stack: bool, out: &mut Vec<ItemStack>) {
    if slot.is_none() {
        return;
    }
    if whole_stack {
        if let Some(taken) = slot.take()
            && taken.count > 0
        {
            out.push(taken);
        }
        return;
    }
    let empty = {
        let Some(stack) = slot.as_mut() else {
            return;
        };
        if stack.count == 0 {
            true
        } else {
            let mut one = stack.clone();
            one.count = 1;
            stack.count -= 1;
            out.push(one);
            stack.count == 0
        }
    };
    if empty {
        *slot = None;
    }
}

/// Takes a fake player out of the game: its action pack, sender and name go,
/// and the hub drops it with a full leave (`HostEvent::Left`) on the next poll.
fn remove_fake(game: &mut Game, host: &mut LanHost, conn: u32, name: &str, reason: &str) {
    let aborted = {
        let mut state = lock();
        let aborted = state
            .packs
            .remove(&conn)
            .and_then(|mut pack| pack.abort_attack());
        state.fake.remove(&conn);
        state.conns.retain(|(c, _)| *c != conn);
        let remaining = host.hub.guests.iter().any(|g| {
            g.conn != conn
                && g.placed
                && state.fake.contains(&g.conn)
                && g.name.eq_ignore_ascii_case(name)
        });
        if !remaining {
            state.fake_names.retain(|n| !n.eq_ignore_ascii_case(name));
        }
        aborted
    };
    if let Some(pos) = aborted {
        clear_fake_crack(game, host, conn, pos);
    }
    host.hub.remove(conn, reason);
}

/// Spawns a fake player called `name`.
fn spawn_player(
    game: &mut Game,
    name: &str,
    options: SpawnOptions,
    source_conn: Option<u32>,
) -> Result<(), String> {
    if !valid_player_name(name) {
        return Err("Invalid player name".into());
    }
    if guest_index(game, name).is_some() {
        return Err(format!("Player {name} is already logged on"));
    }
    let allow_offline = super::with_state(|s| {
        s.carpet
            .as_ref()
            .map(|c| c.allow_spawning_offline_players())
    })
    .flatten()
    .unwrap_or(true);
    let user = match game.resolve_name(name) {
        Some(user) => user,
        None if allow_offline => NameAndId::offline(name),
        None => {
            return Err(format!(
                "Player {name} doesn't exist and cannot spawn in online mode. Turn the server offline or the allowSpawningOfflinePlayers on to spawn non-existing players"
            ));
        }
    };
    if let Some(lists) = &game.server_lists {
        let lists = lists.lock().unwrap_or_else(|e| e.into_inner());
        if lists.bans.contains(&user) {
            return Err(format!("Player {name} is banned on this server"));
        }
    }
    let allow_listing =
        super::with_state(|s| s.carpet.as_ref().map(|c| c.allow_listing_fake_players()))
            .flatten()
            .unwrap_or(false);
    let SpawnOptions {
        gamemode,
        position,
        rotation,
        dimension,
    } = options;
    let target = match dimension.as_deref() {
        Some(name) => resolve_dimension(name)?,
        None => game.dim,
    };
    let Some(mut host) = game.lan.take() else {
        return Err("The server is not running".into());
    };
    let source = source_conn.and_then(|conn| {
        host.hub
            .guests
            .iter()
            .find(|guest| guest.placed && guest.conn == conn)
    });
    let (source_position, source_rotation, source_mode, source_flying) = match source {
        Some(guest) => (
            Some(guest.position),
            Some((guest.yaw, guest.pitch)),
            Some(guest.game_mode),
            guest.flying,
        ),
        None => (None, None, None, false),
    };
    let back = game.dim;
    let changed = target != back;
    if changed && let Err(e) = game.enter_level(Some(&mut host), target) {
        if game.dim != back {
            let _ = game.enter_level(Some(&mut host), back);
        }
        game.lan = Some(host);
        return Err(format!("could not open {}: {e}", target.id()));
    }
    let world_spawn = game
        .level
        .world_spawn
        .map(|[x, y, z]| [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]);
    let position = position
        .or(source_position)
        .or_else(|| game.spawn.map(|spawn| [spawn.x, spawn.y, spawn.z]))
        .or(world_spawn)
        .unwrap_or([0.5, 80.0, 0.5]);
    let (yaw, pitch) = rotation.or(source_rotation).unwrap_or((0.0, 0.0));
    let mode = gamemode
        .as_deref()
        .map(gamemode_number)
        .or(source_mode)
        .unwrap_or(1);
    let flying = mode == 3 || (gamemode.is_none() && source_flying);
    let existing: Vec<u32> = host.hub.guests.iter().map(|guest| guest.conn).collect();
    let (conn, sender) = {
        let mut state = lock();
        let conn = fresh_fake_conn(&mut state, &existing);
        let (tx, rx) = mpsc::channel::<Out>();
        state.conns.push((conn, rx));
        state.fake.insert(conn);
        state.packs.entry(conn).or_default();
        state.fake_names.push(name.to_owned());
        let sender = PlayerSender::new(tx, Arc::new(AtomicUsize::new(0)));
        (conn, sender)
    };
    let entity_id = game.next_entity.alloc_one() as i32;
    let joined = Joined {
        conn,
        uuid: user.id,
        name: name.to_owned(),
        properties: Vec::new(),
        info: ClientInformation::new(FAKE_VIEW_DISTANCE as i8),
        brand: "vanilla".into(),
        sender,
        latency: Arc::new(AtomicI32::new(0)),
        address: SocketAddr::from(([127, 0, 0, 1], 0)),
        expected: false,
    };
    let mut guest = Guest::new(joined, entity_id, position, FAKE_VIEW_DISTANCE);
    guest.placed = false;
    guest.listed = allow_listing;
    guest.loaded = true;
    guest.loading = false;
    guest.load_timeout = 0;
    guest.dead = false;
    guest.position = position;
    guest.previous_position = position;
    guest.yaw = yaw;
    guest.pitch = pitch.clamp(-90.0, 90.0);
    guest.head_yaw = yaw;
    guest.on_ground = false;
    guest.game_mode = mode;
    guest.dimension = target.id().to_owned();
    guest.permission = 0;
    guest.health = 20.0;
    guest.food = 20;
    guest.saturation = 5.0;
    guest.flying = flying;
    guest.fall_flying = mode == 3;
    guest.view_distance = FAKE_VIEW_DISTANCE;
    guest.joined_tick = host.hub.ticks;
    guest.last_action_tick = host.hub.ticks;
    host.hub.guests.push(guest);
    host.play.entry(conn).or_default();
    let spawn = game
        .spawn
        .map_or([0.5, 80.0, 0.5], |spawn| [spawn.x, spawn.y, spawn.z]);
    let clock_rate = game.network_clock_rate();
    {
        let mut ctx = TickCtx {
            world: &mut game.world,
            entities: &[],
            next_entity: &mut game.next_entity,
            spawn,
            difficulty: i32::from(game.ui.difficulty),
            difficulty_locked: game.level.difficulty_locked,
            clock_rate,
            tick_rate: game.clock.rate(),
            tick_frozen: game.clock.frozen(),
            tick_steps: game.clock.step_state(),
            collision: Some(game.collision),
            border: &game.border,
            streaming: Some(&game.streaming),
        };
        host.hub.place_new_player(conn, &mut ctx);
    }
    if changed && let Err(e) = game.enter_level(Some(&mut host), back) {
        log::error!("could not reopen {}: {e}", back.id());
    }
    game.lan = Some(host);
    Ok(())
}

/// `ServerLevel.destroyBlockProgress` for a fake player's crack: the guest's
/// entity id names it (`conn` is left out when broadcasting, as for real
/// guests), and `progress` outside 0..10 clears it.
fn fake_block_progress(
    game: &mut Game,
    host: &mut LanHost,
    conn: u32,
    pos: [i32; 3],
    progress: i32,
) {
    let Some(id) = host
        .hub
        .guests
        .iter()
        .find(|g| g.conn == conn)
        .map(|g| g.entity_id)
    else {
        return;
    };
    let stage = (0..10).contains(&progress);
    game.destroy_block_progress(id, pos, if stage { progress } else { -1 });
    host.hub.broadcast_near(
        [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])],
        64.0,
        &C::BlockDestruction(play::BlockDestruction {
            id,
            pos,
            progress: if stage { progress as u8 } else { 255 },
        }),
        Some(conn),
    );
}

fn clear_fake_crack(game: &mut Game, host: &mut LanHost, conn: u32, pos: [i32; 3]) {
    fake_block_progress(game, host, conn, pos, -1);
}

/// Clears the crack left by an action pack stopped from the `/player` command,
/// when the hub is in `game.lan`.
fn clear_crack_in_lan(game: &mut Game, conn: u32, pos: Option<[i32; 3]>) {
    let Some(pos) = pos else {
        return;
    };
    let Some(mut host) = game.lan.take() else {
        return;
    };
    clear_fake_crack(game, &mut host, conn, pos);
    game.lan = Some(host);
}

/// `ServerPlayer.resetLastActionTime`.
fn reset_last_action(host: &mut LanHost, conn: u32) {
    let ticks = host.hub.ticks;
    if let Some(guest) = host.hub.guests.iter_mut().find(|g| g.conn == conn) {
        guest.last_action_tick = ticks;
    }
}

/// Carpet's item `use` action, run as the guest through vanilla's
/// `Minecraft.startUseItem`: the aimed entity or block then the item's own
/// use, main hand then off hand, the first click that consumes
/// (`InteractionResult.consumesAction`) ending it. A consuming block use
/// triggers `ANY_BLOCK_USE` as `handleUseItemOn` does. Whether the use
/// consumed the action.
fn fake_use(game: &mut Game, host: &mut LanHost, index: usize) -> bool {
    let Some((conn, eye, yaw, pitch, creative, vehicle, self_id)) =
        host.hub.guests.get(index).map(|g| {
            (
                g.conn,
                [g.position[0], g.position[1] + EYE_HEIGHT, g.position[2]],
                g.yaw,
                g.pitch,
                g.creative(),
                g.vehicle,
                g.entity_id,
            )
        })
    else {
        return false;
    };
    let reach = if creative { 5.0 } else { USE_REACH };
    let block = raycast_block(game, eye, yaw, pitch, reach);
    let block_t = block.as_ref().map_or(f64::INFINITY, |b| b.3);
    let block_hit = block.as_ref().map(|(pos, face, point, _)| Hit {
        pos: *pos,
        face: face.normal(),
        point: *point,
    });
    let view = view_vector(pitch, yaw);
    let dir = [view.x, view.y, view.z];
    let mut candidates: Vec<(i32, [f64; 3])> = game
        .level_candidates()
        .into_iter()
        .filter_map(|target| {
            if let Target::Mob(mob) = target
                && game
                    .mobs
                    .iter()
                    .any(|m| m.id == mob && (m.removed || !m.alive()))
            {
                return None;
            }
            let id = target_entity_id(target)?;
            let origin = game.target_position(target)?;
            Some((id, origin))
        })
        .collect();
    for guest in &host.hub.guests {
        if guest.conn != conn && host.hub.here(guest) && !guest.dead {
            candidates.push((guest.entity_id, guest.position));
        }
    }
    let mut best_entity: Option<(f64, i32, [f64; 3])> = None;
    for (id, origin) in candidates {
        if id == self_id || u32::try_from(id).ok().is_some_and(|v| vehicle == Some(v)) {
            continue;
        }
        let Some(bounds) = game.guest_target_box(host, index, id) else {
            continue;
        };
        let (lo, hi) = (bounds.min_position(), bounds.max_position());
        let Some(t) = ray_aabb(eye, dir, [lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]) else {
            continue;
        };
        if !(0.0..=reach).contains(&t) {
            continue;
        }
        if best_entity.is_none_or(|(nearest, _, _)| t < nearest) {
            best_entity = Some((t, id, origin));
        }
    }
    // The packet's location is measured from the entity's position.
    let entity = best_entity
        .filter(|&(t, _, _)| t < block_t)
        .map(|(t, id, origin)| InteractTarget {
            id,
            location: [
                eye[0] + dir[0] * t - origin[0],
                eye[1] + dir[1] * t - origin[1],
                eye[2] + dir[2] * t - origin[2],
            ],
        });
    for hand in [Hand::Main, Hand::Off] {
        let before_vehicle = host.hub.guests[index].vehicle;
        let logged = game.world.block_log.as_ref().map_or(0, Vec::len);
        let heard = game.audio.capture.as_ref().map_or(0, Vec::len);
        let consumed = game
            .as_guest(host, conn, |g| {
                let mut consumed = false;
                if let Some(target) = entity {
                    // handleInteract: the entity and that hand only.
                    g.guest_use = Some(GuestUse::Entity(hand, target));
                    consumed = matches!(g.use_item(), Ok(Some(_)));
                    g.guest_use = None;
                }
                if !consumed
                    && entity.is_none()
                    && let Some(hit) = block_hit
                {
                    g.forced_hit = Some(hit);
                    g.guest_use = Some(GuestUse::OnBlock(hand));
                    let used = g.use_item();
                    // InteractionResult.consumesAction: a FAIL (`use_failed`)
                    // does not consume the click.
                    let acted = matches!(used, Ok(Some(_))) && !g.use_failed;
                    g.forced_hit = None;
                    g.guest_use = None;
                    if acted {
                        // handleUseItemOn: a consuming useItemOn triggers
                        // ANY_BLOCK_USE with the hand's stack as it now is.
                        let stack = g
                            .with_hand(hand, |g| g.held().cloned())
                            .unwrap_or_else(|| ItemStack::new("minecraft:air", 0));
                        horizon_client::spans::time("use_advancements", || {
                            g.trigger_any_block_use(hit.pos, &stack);
                        });
                    }
                    consumed = acted;
                }
                if !consumed {
                    // UseItem: the item's own `Item.use`.
                    g.use_failed = false;
                    g.guest_use = Some(GuestUse::Item(hand));
                    consumed = matches!(g.use_item(), Ok(Some(_))) && !g.use_failed;
                    g.guest_use = None;
                }
                consumed
            })
            .unwrap_or(false);
        // The sounds the use played and a mount it boarded, as the real use
        // packets pass them on after the guest's turn.
        game.guest_use_sounds(host, conn, logged, heard);
        if entity.is_some() {
            game.guest_boarded(host, conn, before_vehicle);
        }
        if consumed {
            return true;
        }
    }
    false
}

/// `ServerPlayer.releaseUsingItem` for the player in place (`Game::using`):
/// the RELEASE_USE_ITEM packet's path, with the hand in use, the item's
/// release and the native stop hook.
fn release_using(game: &mut Game, uuid: u128, name: &str) {
    let listening = !horizon_client::mod_api::mods().is_empty();
    let Some(hand) = game.used_hand() else {
        return;
    };
    game.with_hand(hand, |g| {
        if let Some((slot, ticks)) = g.using.take()
            && let Some(stack) = g.stack_in(slot).cloned()
        {
            if listening
                && &*stack.item == "minecraft:bow"
                && let Some(arrow) = g
                    .projectile_slot("minecraft:bow")
                    .and_then(|slot| g.stack_in(slot).map(|s| s.item.clone()))
            {
                g.native_player_ready_arrow(uuid, name, &arrow);
            }
            g.release_used_item(&stack, ticks, false);
            if listening {
                g.native_player_stop_using_item(uuid, name);
            }
        }
    });
}

/// [`release_using`] for a fake player whose `/player use` no longer holds
/// right-click; as the guest's turn when they are already the player in place.
fn release_fake_using(game: &mut Game, host: &mut LanHost, conn: u32) {
    let (uuid, name) = match host.hub.guest(conn) {
        Some(g) => (g.uuid, g.name.clone()),
        None => return,
    };
    if game.lan_acting == Some(conn) {
        if game.using.is_some() {
            release_using(game, uuid, &name);
        }
        return;
    }
    if !host.play.get(&conn).is_some_and(|p| p.using().is_some()) {
        return;
    }
    game.as_guest(host, conn, |g| release_using(g, uuid, &name));
}

/// `release_fake_using`, putting the guest's level in place when it is not
/// the current one (a `/player` command runs outside `tick`'s dimension
/// groups).
fn release_fake_using_any_dim(game: &mut Game, host: &mut LanHost, conn: u32) {
    if game.lan_acting == Some(conn) {
        // The guest is already the player in place (their own command).
        release_fake_using(game, host, conn);
        return;
    }
    if !host.play.get(&conn).is_some_and(|p| p.using().is_some()) {
        return;
    }
    let Some(dim) = host.hub.guest(conn).map(|g| g.dimension.clone()) else {
        return;
    };
    let back = match enter_guest_dim(game, host, &dim) {
        Ok(back) => back,
        Err(e) => {
            log::error!("could not open {dim}: {e}");
            return;
        }
    };
    release_fake_using(game, host, conn);
    restore_dim(game, host, back);
}

/// `release_fake_using` for a `/player` command, with the hub in `game.lan`.
fn release_fake_using_in_lan(game: &mut Game, conn: u32) {
    let Some(mut host) = game.lan.take() else {
        return;
    };
    release_fake_using_any_dim(game, &mut host, conn);
    game.lan = Some(host);
}

/// Moves a guest's spear-stab history (`Game::stabbed`) from the connection
/// `/player shadow` replaces to the new one.
fn retarget_stabbed(stabbed: &mut HashMap<(Option<u32>, u32), i64>, from: u32, to: u32) {
    let moved: Vec<(u32, i64)> = stabbed
        .iter()
        .filter(|((who, _), _)| *who == Some(from))
        .map(|((_, target), at)| (*target, *at))
        .collect();
    for (target, at) in moved {
        stabbed.remove(&(Some(from), target));
        stabbed.insert((Some(to), target), at);
    }
}

/// `ActionType.USE.execute`: the use cooldown, an item already in use, then
/// [`fake_use`] as the guest (entity/block/item use, both hands, and a held
/// using pose). A consumed use starts the 3-tick cooldown.
fn execute_use_action(
    game: &mut Game,
    host: &mut LanHost,
    index: usize,
    pack: &mut ActionPack,
) -> bool {
    if pack.item_use_cooldown > 0 {
        pack.item_use_cooldown -= 1;
        return true;
    }
    let Some(conn) = host.hub.guests.get(index).map(|g| g.conn) else {
        return false;
    };
    // Player.isUsingItem()
    if host.play.get(&conn).is_some_and(|p| p.using().is_some()) {
        return true;
    }
    let consumed = fake_use(game, host, index);
    if consumed {
        pack.item_use_cooldown = 3;
    }
    consumed
}

/// `ActionType.ATTACK.execute`'s block branch for the guest swapped in:
/// Carpet's `blockHitDelay`, `blockActionRestricted`, air check, creative
/// break, start/continue mining, and `curBlockDamageMP` progress. Returns
/// whether the block broke.
fn attack_block_as_guest(
    game: &mut Game,
    host: &mut LanHost,
    conn: u32,
    pack: &mut ActionPack,
    pos: [i32; 3],
    face: Direction,
) -> bool {
    if game.block_action_restricted(pos) {
        return false;
    }
    if let Some(current) = pack.current_block {
        let state = game.world.block(current[0], current[1], current[2]);
        if game.res.behaviours().is_air(state) {
            pack.current_block = None;
            return false;
        }
    }
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let not_air = !game.res.behaviours().is_air(state);
    let mut block_broken = false;
    if game.creative {
        let _ = game.break_block(pos);
        pack.block_hit_delay = 5;
        block_broken = true;
    } else if pack.current_block != Some(pos) {
        if let Some(old) = pack.current_block {
            clear_fake_crack(game, host, conn, old);
        }
        // ServerPlayerGameMode.handleBlockBreakAction START_DESTROY_BLOCK:
        // the block's attack and hit sound, then an instant break when its
        // destroy progress is already complete; else the dig starts here.
        let progress = game.destroy_progress(pos);
        if not_air && pack.cur_block_damage == 0.0 {
            // The START tick's destroy-progress event uses tick 4, the hit
            // sound (level event 2020); each attack tick below counts up from
            // 1, so the hit sound keeps falling every fourth tick.
            game.destroy_progress_event(pos, face.normal(), 4);
            let _ = game.attack_block(pos);
            let _ = game.process_level_events();
        }
        if not_air && progress >= 1.0 {
            let _ = game.break_block(pos);
            pack.current_block = None;
            block_broken = true;
        } else {
            pack.start_mining(pos);
            if not_air {
                fake_block_progress(game, host, conn, pos, (progress * 10.0) as i32);
            }
        }
    } else {
        let progress = game.destroy_progress(pos);
        let broken = pack.advance_mining(progress);
        // ServerPlayerGameMode.tick: level event 2020 (the hit sound) every
        // fourth tick since the START, else 2019 (the crack alone).
        game.destroy_progress_event(pos, face.normal(), pack.mining_ticks);
        if broken {
            let _ = game.break_block(pos);
            pack.current_block = None;
            pack.block_hit_delay = 5;
            block_broken = true;
        }
        // Carpet sends this even on the breaking tick: curBlockDamageMP >= 1
        // makes the stage outside 0..10, which clears the crack.
        fake_block_progress(game, host, conn, pos, (pack.cur_block_damage * 10.0) as i32);
    }
    game.swing_arm();
    let _ = game.process_level_events();
    reset_last_action(host, conn);
    block_broken
}

/// `ActionType.ATTACK.execute`: the ray through the guest's eyes first meets
/// an entity box (nearest, before the block), then the block, else misses.
/// Entities are attacked, including on a continuous attack: a deliberate
/// departure from Carpet 1.4.169, whose `if (!action.isContinuous)` skips
/// them (phase 3 requires continuous attacks to hit). Blocks run
/// [`attack_block_as_guest`]. Returns whether the action succeeded.
fn execute_attack_action(
    game: &mut Game,
    host: &mut LanHost,
    conn: u32,
    index: usize,
    pack: &mut ActionPack,
) -> bool {
    let (eye, yaw, pitch, creative, vehicle, self_id) = {
        let guest = &host.hub.guests[index];
        (
            [
                guest.position[0],
                guest.position[1] + EYE_HEIGHT,
                guest.position[2],
            ],
            guest.yaw,
            guest.pitch,
            guest.creative(),
            guest.vehicle,
            guest.entity_id,
        )
    };
    let reach = if creative { 5.0 } else { 4.5 };
    let block = raycast_block(game, eye, yaw, pitch, reach);
    let block_t = block.as_ref().map_or(f64::INFINITY, |b| b.3);
    let block_pos = block.as_ref().map(|b| b.0);
    let block_face = block.as_ref().map(|b| b.1);
    let view = view_vector(pitch, yaw);
    let dir = [view.x, view.y, view.z];
    let mut ids: Vec<i32> = game
        .level_candidates()
        .into_iter()
        .filter_map(|target| {
            if let Target::Mob(mob) = target
                && game
                    .mobs
                    .iter()
                    .any(|m| m.id == mob && (m.removed || !m.alive()))
            {
                return None;
            }
            target_entity_id(target)
        })
        .collect();
    for guest in &host.hub.guests {
        if guest.conn != conn && host.hub.here(guest) && !guest.dead {
            ids.push(guest.entity_id);
        }
    }
    let mut best_entity: Option<(f64, i32)> = None;
    for id in ids {
        if id == self_id || u32::try_from(id).ok().is_some_and(|v| vehicle == Some(v)) {
            continue;
        }
        let Some(bounds) = game.guest_target_box(host, index, id) else {
            continue;
        };
        let (lo, hi) = (bounds.min_position(), bounds.max_position());
        let lo = [lo.x, lo.y, lo.z];
        let hi = [hi.x, hi.y, hi.z];
        let Some(t) = ray_aabb(eye, dir, lo, hi) else {
            continue;
        };
        if !(0.0..=reach).contains(&t) {
            continue;
        }
        if best_entity.is_none_or(|(nearest, _)| t < nearest) {
            best_entity = Some((t, id));
        }
    }
    if let Some((_, id)) = best_entity.filter(|&(t, _)| t < block_t) {
        // Continuous attacks hit entities too: a deliberate departure from
        // Carpet 1.4.169's `if (!action.isContinuous)` skip (phase 3).
        game.guest_attack(host, conn, id);
        game.reset_guest_attack_ticks(host, conn);
        reset_last_action(host, conn);
        return true;
    }
    let (Some(pos), Some(face)) = (block_pos, block_face) else {
        return false;
    };
    if pack.block_hit_delay > 0 {
        pack.block_hit_delay -= 1;
        return false;
    }
    let Some(swap) = game.enter_guest(host, conn) else {
        return false;
    };
    let dimension =
        (game.serving.is_some() || game.options.dedicated.is_some()).then_some(game.dim.id());
    let broken = horizon_client::block_contact::in_level(dimension, || {
        attack_block_as_guest(game, &mut *host, conn, pack, pos, face)
    });
    game.leave_guest(host, swap);
    broken
}

/// One server tick: drain the fake players' senders, run every action pack in
/// its guest's level, and move the fake players with vanilla physics.
pub(super) fn tick(game: &mut Game) {
    {
        let mut state = lock();
        state.conns.retain_mut(|(_, rx)| {
            loop {
                match rx.try_recv() {
                    Ok(_) => {}
                    Err(TryRecvError::Empty) => return true,
                    Err(TryRecvError::Disconnected) => return false,
                }
            }
        });
    }
    let Some(mut host) = game.lan.take() else {
        return;
    };
    let (mut packs, fake) = {
        let mut state = lock();
        (
            std::mem::take(&mut state.packs),
            std::mem::take(&mut state.fake),
        )
    };
    if packs.is_empty() && fake.is_empty() {
        game.lan = Some(host);
        return;
    }
    let allow_listing =
        super::with_state(|s| s.carpet.as_ref().map(|c| c.allow_listing_fake_players()))
            .flatten()
            .unwrap_or(false);
    let relist: Vec<(u32, bool)> = host
        .hub
        .guests
        .iter()
        .filter(|g| g.placed && fake.contains(&g.conn) && g.listed != allow_listing)
        .map(|g| (g.conn, allow_listing))
        .collect();
    for (conn, listed) in relist {
        host.hub.set_listed(conn, listed);
    }
    for &conn in &fake {
        if host.hub.guests.iter().any(|g| g.conn == conn) && !packs.contains_key(&conn) {
            packs.insert(conn, ActionPack::default());
        }
    }
    let conns: Vec<u32> = host
        .hub
        .guests
        .iter()
        .filter(|g| packs.contains_key(&g.conn) || fake.contains(&g.conn))
        .map(|g| g.conn)
        .collect();
    let mut groups: Vec<(String, Vec<u32>)> = Vec::new();
    for conn in conns {
        let Some(dim) = host
            .hub
            .guests
            .iter()
            .find(|g| g.conn == conn)
            .map(|g| g.dimension.clone())
        else {
            continue;
        };
        match groups.iter_mut().find(|(d, _)| *d == dim) {
            Some((_, list)) => list.push(conn),
            None => groups.push((dim, vec![conn])),
        }
    }
    let back = game.dim;
    for (dim, conns) in groups {
        let target = Dim::from_id(&dim);
        let changed = target != game.dim;
        if changed && let Err(e) = game.enter_level(Some(&mut host), target) {
            log::error!("could not open {dim}: {e}");
            continue;
        }
        for conn in conns {
            let Some(pack) = packs.get_mut(&conn) else {
                continue;
            };
            // Carpet `onUpdate`: finished actions leave the map at the start of
            // the tick (their stop hook normally ran when they finished).
            let finished_use = pack.actions.get(&ActionType::Use).is_some_and(|a| a.done);
            let aborted = pack.remove_done();
            if finished_use {
                release_fake_using(game, &mut host, conn);
            }
            if let Some(pos) = aborted {
                clear_fake_crack(game, &mut host, conn, pos);
            }
            let fake_player = fake.contains(&conn);
            let kinds = pack.active_types();
            let mut jumping = false;
            let mut use_attempt: Option<bool> = None;
            let mut attack_attempt: Option<bool> = None;
            for kind in kinds {
                // skipping attack if use was successful
                if kind == ActionType::Attack && use_attempt == Some(true) {
                    continue;
                }
                let Some(index) = host.hub.guests.iter().position(|g| g.conn == conn) else {
                    break;
                };
                let spectator = host.hub.guests[index].spectator();
                let Some(step) = pack.action_mut(kind).map(|action| action.tick()) else {
                    continue;
                };
                // Carpet `Action.tick`'s `inactiveTick` before a press (for
                // interval 1, non-continuous) or on a resting tick.
                if !spectator && step.inactive {
                    let aborted = pack.inactive(kind);
                    if kind == ActionType::Use {
                        release_fake_using(game, &mut host, conn);
                    }
                    if let Some(pos) = aborted {
                        clear_fake_crack(game, &mut host, conn, pos);
                    }
                }
                if step.execute && !spectator {
                    let result = match kind {
                        ActionType::Use => execute_use_action(game, &mut host, index, pack),
                        ActionType::Attack => {
                            execute_attack_action(game, &mut host, conn, index, pack)
                        }
                        ActionType::Jump => {
                            jumping = true;
                            false
                        }
                        ActionType::DropItem | ActionType::DropStack => {
                            reset_last_action(&mut host, conn);
                            let drop_stack = kind == ActionType::DropStack;
                            let mut dropped = Vec::new();
                            {
                                let guest = &mut host.hub.guests[index];
                                let selected = guest.selected;
                                if let Some(slot) = guest.inventory.get_mut(selected) {
                                    take_drop_item(slot, drop_stack, &mut dropped);
                                }
                            }
                            if !dropped.is_empty() {
                                game.drop_guest_items(&host, index, dropped);
                            }
                            false
                        }
                        ActionType::SwapHands => {
                            reset_last_action(&mut host, conn);
                            let guest = &mut host.hub.guests[index];
                            let selected = guest.selected;
                            if let Some(main) = guest.inventory.get_mut(selected) {
                                std::mem::swap(main, &mut guest.offhand);
                            }
                            false
                        }
                    };
                    match kind {
                        ActionType::Use => use_attempt = Some(result),
                        ActionType::Attack => attack_attempt = Some(result),
                        _ => {}
                    }
                }
                // Carpet `Action.tick` reaches its limit here: `type.stop`
                // runs even for a spectator, clearing an attack's block/crack
                // or a use's cooldown; the action stays in the map until the
                // next tick's removeIf, but a finished action is not retried.
                if pack.actions.get(&kind).is_some_and(|a| a.done) {
                    let aborted = pack.inactive(kind);
                    if kind == ActionType::Use {
                        release_fake_using(game, &mut host, conn);
                    }
                    if let Some(pos) = aborted {
                        clear_fake_crack(game, &mut host, conn, pos);
                    }
                }
                // Optionally retry Use after a successful attack and an
                // unsuccessful use; a finished Use is not retried.
                if kind == ActionType::Attack
                    && attack_attempt == Some(true)
                    && use_attempt == Some(false)
                    && pack.actions.contains_key(&ActionType::Use)
                    && pack.retry(ActionType::Use)
                {
                    if let Some(index) = host.hub.guests.iter().position(|g| g.conn == conn)
                        && !host.hub.guests[index].spectator()
                    {
                        let _ = execute_use_action(game, &mut host, index, pack);
                    }
                    if pack.actions.get(&ActionType::Use).is_some_and(|a| a.done) {
                        let aborted = pack.inactive(ActionType::Use);
                        release_fake_using(game, &mut host, conn);
                        if let Some(pos) = aborted {
                            clear_fake_crack(game, &mut host, conn, pos);
                        }
                    }
                }
            }
            if fake_player {
                let Some(index) = host.hub.guests.iter().position(|g| g.conn == conn) else {
                    continue;
                };
                let before = host.hub.guests[index].position;
                let riding = host.hub.guests[index].vehicle.is_some();
                let spectator = host.hub.guests[index].spectator();
                let (sneaking, sprinting) = (pack.sneaking, pack.sprinting);
                {
                    let guest = &mut host.hub.guests[index];
                    guest.sneaking = sneaking;
                    guest.sprinting = sprinting;
                }
                let input = pack.movement_input(jumping);
                let keys = Keys {
                    forward: input.forward,
                    backward: input.backward,
                    left: input.left,
                    right: input.right,
                    jump: input.jump,
                    shift: input.shift,
                    sprint: input.sprint,
                    ..Keys::default()
                };
                let _ = game.as_guest(&mut host, conn, |g| {
                    if !riding
                        && !spectator
                        && let Some(player) = g.player.as_mut()
                    {
                        let mut w = MotionWorld {
                            entities: &[],
                            player,
                            scene: &mut g.world,
                            assets: &g.pack.assets,
                            collision_binding: g.collision,
                            resources: g.motion,
                            health: &g.health_resources,
                        };
                        let _ = w.controlled_simulation_tick(keys);
                    }
                    if !spectator {
                        // LivingEntity.isInWall after the tick's movement, on
                        // the player's post-motion box (not while sleeping).
                        let (at, body) = match g.player.as_ref() {
                            Some(p) => (
                                Some([p.position.x, p.position.y, p.position.z]),
                                Some(p.dimensions),
                            ),
                            None => (None, None),
                        };
                        let in_wall = g.sleeping.is_none()
                            && match (at, body) {
                                (Some(at), Some(body)) => g.in_wall(at, body),
                                _ => false,
                            };
                        if let Some(player) = g.player.as_mut() {
                            let mut w = MotionWorld {
                                entities: &[],
                                player,
                                scene: &mut g.world,
                                assets: &g.pack.assets,
                                collision_binding: g.collision,
                                resources: g.motion,
                                health: &g.health_resources,
                            };
                            let _ = w.server_hazards_tick(in_wall);
                        }
                    }
                    g.fake_player_after_tick();
                });
                if let Some(gi) = host.hub.guests.iter().position(|g| g.conn == conn) {
                    let ticks = host.hub.ticks;
                    let guest = &mut host.hub.guests[gi];
                    guest.awaiting_teleport = None;
                    guest.sneaking = sneaking;
                    guest.sprinting = sprinting;
                    let (on_ground, at) =
                        guest.motion.as_ref().map_or((guest.on_ground, None), |m| {
                            (
                                m.ground.on_ground,
                                Some([m.position.x, m.position.y, m.position.z]),
                            )
                        });
                    guest.on_ground = on_ground;
                    if let Some(at) = at
                        && at != guest.position
                    {
                        guest.previous_position = guest.position;
                        guest.position = at;
                    }
                    if guest.position != before {
                        guest.moved = true;
                    }
                    guest.head_yaw = guest.yaw;
                    guest.last_action_tick = ticks;
                }
            }
        }
    }
    if game.dim != back
        && let Err(e) = game.enter_level(Some(&mut host), back)
    {
        log::error!("could not reopen {}: {e}", back.id());
    }
    {
        let mut state = lock();
        let alive: HashSet<u32> = host.hub.guests.iter().map(|guest| guest.conn).collect();
        let names: Vec<String> = host
            .hub
            .guests
            .iter()
            .filter(|g| g.placed && fake.contains(&g.conn))
            .map(|g| g.name.clone())
            .collect();
        for (conn, pack) in packs {
            if alive.contains(&conn) {
                state.packs.insert(conn, pack);
            }
        }
        for conn in fake {
            if alive.contains(&conn) {
                state.fake.insert(conn);
            }
        }
        state.fake_names = names;
        state.conns.retain(|(conn, _)| alive.contains(conn));
    }
    game.lan = Some(host);
}

/// The direction of the face a ray travelling along `dir` enters a block by.
fn face_from_direction(dir: [f64; 3]) -> Direction {
    let axis = if dir[0].abs() >= dir[1].abs() && dir[0].abs() >= dir[2].abs() {
        0
    } else if dir[1].abs() >= dir[2].abs() {
        1
    } else {
        2
    };
    let positive = dir[axis] >= 0.0;
    match (axis, positive) {
        (0, true) => Direction::West,
        (0, false) => Direction::East,
        (1, true) => Direction::Down,
        (1, false) => Direction::Up,
        (2, true) => Direction::North,
        _ => Direction::South,
    }
}

/// Finds the first non-air block along `yaw`/`pitch` from `eye` within `reach`:
/// its position, the face hit, the hit point and the distance along the ray.
fn raycast_block(
    game: &Game,
    eye: [f64; 3],
    yaw: f32,
    pitch: f32,
    reach: f64,
) -> Option<([i32; 3], Direction, [f64; 3], f64)> {
    const STEP: f64 = 0.05;
    let view = view_vector(pitch, yaw);
    let dir = [view.x, view.y, view.z];
    let steps = (reach / STEP).ceil() as i32;
    for step in 0..=steps {
        let distance = f64::from(step) * STEP;
        if distance > reach {
            break;
        }
        let point = [
            eye[0] + dir[0] * distance,
            eye[1] + dir[1] * distance,
            eye[2] + dir[2] * distance,
        ];
        let pos = [
            point[0].floor() as i32,
            point[1].floor() as i32,
            point[2].floor() as i32,
        ];
        let state = game.world.block(pos[0], pos[1], pos[2]);
        if !game.res.behaviours().is_air(state) {
            let face = if step == 0 {
                Direction::Up
            } else {
                face_from_direction(dir)
            };
            return Some((pos, face, point, distance));
        }
    }
    None
}

/// The ray/AABB slab test: the entry distance `t >= 0` along a unit `dir` from
/// `origin` into `[lo, hi]`, or None when it misses, starts behind the origin
/// or is parallel outside a slab.
fn ray_aabb(origin: [f64; 3], dir: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> Option<f64> {
    let (mut t0, mut t1) = (0.0_f64, f64::INFINITY);
    for axis in 0..3 {
        if dir[axis].abs() < 1e-9 {
            if origin[axis] < lo[axis] || origin[axis] > hi[axis] {
                return None;
            }
            continue;
        }
        let mut ta = (lo[axis] - origin[axis]) / dir[axis];
        let mut tb = (hi[axis] - origin[axis]) / dir[axis];
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        if t0 > t1 {
            return None;
        }
    }
    (t0 <= t1).then_some(t0)
}

/// The network id of a non-player level candidate.
fn target_entity_id(target: Target) -> Option<i32> {
    let id = match target {
        Target::Mob(id)
        | Target::Item(id)
        | Target::Orb(id)
        | Target::Projectile(id)
        | Target::Stand(id)
        | Target::Frame(id)
        | Target::Painting(id)
        | Target::Boat(id)
        | Target::Cart(id)
        | Target::Other(id)
        | Target::Fangs(id)
        | Target::Crystal(id)
        | Target::Dragon(id)
        | Target::Tnt(id)
        | Target::Falling(id)
        | Target::Rocket(id)
        | Target::Trident(id)
        | Target::Spawner(id)
        | Target::Cloud(id) => id,
        Target::Player | Target::Guest(_) => return None,
    };
    i32::try_from(id).ok()
}

/// A dimension name for `spawn in`: `overworld`, `the_nether` and `the_end`
/// with an optional `minecraft:` prefix, and the `nether`/`end` shorthands.
fn resolve_dimension(name: &str) -> Result<Dim, String> {
    let id = match name {
        "overworld" | "minecraft:overworld" => "minecraft:overworld",
        "nether" | "minecraft:nether" | "the_nether" | "minecraft:the_nether" => {
            "minecraft:the_nether"
        }
        "end" | "minecraft:end" | "the_end" | "minecraft:the_end" => "minecraft:the_end",
        _ => return Err(format!("Unknown dimension '{name}'")),
    };
    Ok(Dim::from_id(id))
}

/// Yaw and pitch (degrees) to look from `from` towards `to`.
fn look_angles(from: [f64; 3], to: [f64; 3]) -> (f32, f32) {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let horizontal = (dx * dx + dz * dz).sqrt();
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = (-dy).atan2(horizontal).to_degrees() as f32;
    (yaw, pitch.clamp(-90.0, 90.0))
}

/// `GameType` id for a gamemode name (`survival` 0, `creative` 1,
/// `adventure` 2, `spectator` 3).
fn gamemode_number(name: &str) -> i32 {
    match name {
        "creative" => 1,
        "adventure" => 2,
        "spectator" => 3,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    fn suggestions(args: &str) -> (usize, Vec<String>) {
        complete(args).expect("expected completions")
    }

    #[test]
    fn look_angles_point_cardinally() {
        let (yaw, pitch) = look_angles([0.0; 3], [0.0, 0.0, 5.0]);
        close(yaw, 0.0);
        close(pitch, 0.0);
        let (yaw, pitch) = look_angles([0.0; 3], [5.0, 0.0, 0.0]);
        close(yaw, -90.0);
        close(pitch, 0.0);
        let (yaw, pitch) = look_angles([0.0; 3], [-5.0, 0.0, 0.0]);
        close(yaw, 90.0);
        close(pitch, 0.0);
        let (yaw, pitch) = look_angles([0.0; 3], [0.0, 5.0, 0.0]);
        close(yaw, 0.0);
        close(pitch, -90.0);
        let (_, pitch) = look_angles([0.0; 3], [0.0, -5.0, 0.0]);
        close(pitch, 90.0);
        let (yaw, pitch) = look_angles([1.0, 2.0, 3.0], [1.0, 2.0, 8.0]);
        close(yaw, 0.0);
        close(pitch, 0.0);
    }

    #[test]
    fn ray_aabb_hits_and_misses_axis_aligned_boxes() {
        let lo = [2.0, -1.0, -1.0];
        let hi = [4.0, 1.0, 1.0];
        // A straight hit on the near face.
        assert_eq!(
            ray_aabb([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], lo, hi),
            Some(2.0)
        );
        // An origin inside the box hits at distance zero.
        assert_eq!(
            ray_aabb([3.0, 0.0, 0.0], [1.0, 0.0, 0.0], lo, hi),
            Some(0.0)
        );
        // A miss past the box.
        assert_eq!(
            ray_aabb(
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 2.0, -1.0],
                [4.0, 4.0, 1.0]
            ),
            None
        );
        // The box is behind the origin.
        assert_eq!(ray_aabb([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], lo, hi), None);
        // Parallel to the ray outside its slab.
        assert_eq!(ray_aabb([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], lo, hi), None);
    }

    #[test]
    fn resolve_dimension_reads_names_and_aliases() {
        assert_eq!(resolve_dimension("overworld"), Ok(Dim::Overworld));
        assert_eq!(resolve_dimension("minecraft:overworld"), Ok(Dim::Overworld));
        assert_eq!(resolve_dimension("the_nether"), Ok(Dim::Nether));
        assert_eq!(resolve_dimension("nether"), Ok(Dim::Nether));
        assert_eq!(resolve_dimension("minecraft:the_nether"), Ok(Dim::Nether));
        assert_eq!(resolve_dimension("the_end"), Ok(Dim::End));
        assert_eq!(resolve_dimension("end"), Ok(Dim::End));
        assert_eq!(resolve_dimension("minecraft:the_end"), Ok(Dim::End));
        assert_eq!(
            resolve_dimension("moon"),
            Err("Unknown dimension 'moon'".to_owned())
        );
    }

    #[test]
    fn gamemode_numbers_match_vanilla() {
        assert_eq!(gamemode_number("survival"), 0);
        assert_eq!(gamemode_number("creative"), 1);
        assert_eq!(gamemode_number("adventure"), 2);
        assert_eq!(gamemode_number("spectator"), 3);
        assert_eq!(gamemode_number("unknown"), 0);
    }

    #[test]
    fn retargeting_a_shadow_connection_moves_its_spear_stab_history() {
        let mut stabbed = HashMap::from([
            ((Some(7u32), 10u32), 100i64),
            ((Some(8), 10), 200),
            ((None, 10), 300),
            ((Some(7), 11), 400),
        ]);
        retarget_stabbed(&mut stabbed, 7, 9);
        assert_eq!(stabbed.get(&(Some(9), 10)), Some(&100));
        assert_eq!(stabbed.get(&(Some(9), 11)), Some(&400));
        assert_eq!(stabbed.get(&(Some(8), 10)), Some(&200));
        assert_eq!(stabbed.get(&(None, 10)), Some(&300));
        assert!(!stabbed.contains_key(&(Some(7), 10)));
        assert_eq!(stabbed.len(), 4);
    }

    #[test]
    fn faces_point_against_the_dominant_ray_axis() {
        assert_eq!(face_from_direction([0.0, 0.0, 1.0]), Direction::North);
        assert_eq!(face_from_direction([0.0, 0.0, -1.0]), Direction::South);
        assert_eq!(face_from_direction([1.0, 0.0, 0.0]), Direction::West);
        assert_eq!(face_from_direction([-1.0, 0.0, 0.0]), Direction::East);
        assert_eq!(face_from_direction([0.0, 1.0, 0.0]), Direction::Down);
        assert_eq!(face_from_direction([0.0, -1.0, 0.0]), Direction::Up);
    }

    #[test]
    fn dropping_takes_one_or_the_whole_stack() {
        let mut slot = Some(ItemStack::new("minecraft:stone", 3));
        let mut out = Vec::new();
        take_drop_item(&mut slot, false, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].count, 1);
        assert_eq!(slot.as_ref().map(|stack| stack.count), Some(2));
        let mut whole = Vec::new();
        take_drop_item(&mut slot, true, &mut whole);
        assert_eq!(whole.len(), 1);
        assert_eq!(whole[0].count, 2);
        assert!(slot.is_none());
        let mut empty = Vec::new();
        take_drop_item(&mut slot, false, &mut empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn complete_lists_names_and_subcommands() {
        assert!(complete("").is_none());
        assert!(complete("Alex").is_none());
        let (start, list) = suggestions(" ");
        assert_eq!(start, 1);
        assert!(list.starts_with(&["Steve".to_owned(), "Alex".to_owned()]));
        let (start, list) = suggestions(" St");
        assert_eq!((start, list), (1, vec!["Steve".to_owned()]));
        let (start, list) = suggestions(" a");
        assert_eq!(start, 1);
        assert!(list.contains(&"Alex".to_owned()));
        let (start, list) = suggestions(" Alex ");
        assert_eq!(start, 6);
        assert_eq!(list.len(), SUBCOMMANDS.len());
        assert_eq!(list[0], "stop");
        assert!(list.contains(&"spawn".to_owned()));
        assert!(list.contains(&"remove".to_owned()));
        let (start, list) = suggestions(" Alex dr");
        assert_eq!(
            (start, list),
            (6, vec!["drop".to_owned(), "dropStack".to_owned()])
        );
        let (start, list) = suggestions(" Alex re");
        assert_eq!((start, list), (6, vec!["remove".to_owned()]));
        let (start, list) = suggestions(" Alex st");
        assert_eq!((start, list), (6, vec!["stop".to_owned()]));
    }

    #[test]
    fn complete_lists_action_and_argument_values() {
        let (start, list) = suggestions(" Alex use ");
        assert_eq!(start, 10);
        assert_eq!(
            list,
            vec![
                "once".to_owned(),
                "continuous".to_owned(),
                "interval".to_owned()
            ]
        );
        let (start, list) = suggestions(" Alex use con");
        assert_eq!((start, list), (10, vec!["continuous".to_owned()]));
        let (start, list) = suggestions(" Alex drop ");
        assert_eq!(start, 11);
        assert!(list.contains(&"once".to_owned()));
        assert!(list.contains(&"all".to_owned()));
        assert!(list.contains(&"mainhand".to_owned()));
        assert!(list.contains(&"offhand".to_owned()));
        let (start, list) = suggestions(" Alex drop a");
        assert_eq!((start, list), (11, vec!["all".to_owned()]));
        let (start, list) = suggestions(" Alex look ");
        assert_eq!(start, 11);
        assert_eq!(list[0], "north");
        assert!(list.contains(&"at".to_owned()));
        let (start, list) = suggestions(" Alex turn l");
        assert_eq!((start, list), (11, vec!["left".to_owned()]));
        let (_, list) = suggestions(" Alex move f");
        assert_eq!(list, vec!["forward".to_owned()]);
        let (start, list) = suggestions(" Alex spawn ");
        assert_eq!(
            (start, list),
            (
                12,
                vec!["in".to_owned(), "at".to_owned(), "facing".to_owned()]
            )
        );
        let (start, list) = suggestions(" Alex spawn in ");
        assert_eq!(start, 15);
        assert_eq!(
            list,
            vec![
                "survival".to_owned(),
                "creative".to_owned(),
                "adventure".to_owned(),
                "spectator".to_owned(),
                "overworld".to_owned(),
                "the_nether".to_owned(),
                "the_end".to_owned(),
                "nether".to_owned(),
                "end".to_owned(),
            ]
        );
        let (start, list) = suggestions(" Alex spawn in over");
        assert_eq!((start, list), (15, vec!["overworld".to_owned()]));
        let (start, list) = suggestions(" Alex spawn in overworld ");
        assert_eq!(
            (start, list),
            (
                25,
                vec!["in".to_owned(), "at".to_owned(), "facing".to_owned()]
            )
        );
        let (start, list) = suggestions(" Alex mount ");
        assert_eq!((start, list), (12, vec!["anything".to_owned()]));
        let (start, list) = suggestions(" Alex hotbar ");
        assert_eq!(start, 13);
        assert_eq!(list.len(), 9);
        let (start, list) = suggestions(" Alex hotbar 1");
        assert_eq!((start, list), (13, vec!["1".to_owned()]));
        assert!(complete(" Alex stop ").is_none());
        assert!(complete(" Alex use once ").is_none());
    }
}
