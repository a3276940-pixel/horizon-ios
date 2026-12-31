//! Game glue for Carpet TIS Addition's `/lifetime` tracker
//! (`horizon_server_mods::tis_lifetime`): the spawn and removal hooks, the
//! `/lifetime` command and its completions.

use super::commands::{Line, answer};
use crate::game::Game;
use horizon_server_mods::tis_lifetime::{
    Ctx, FilterSource, RemovalReason, SpawnReason, Tracker, counts_towards_mobcap,
    removal_reason_valid,
};
use horizon_world::nbt::Tag;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};

/// One entity seen spawning during a tracking session.
struct Tracked {
    entity_type: String,
    dimension: String,
    track_id: u32,
    spawn_stage: i64,
    spawn_pos: Option<[f64; 3]>,
    /// A mobcap removal (becoming persistent, picking up a block, mounting a
    /// vehicle) was recorded for this entity; its final removal is not counted
    /// again unless it re-enters the mob cap.
    removed: bool,
}

/// Whether the lifetime tracker considers whether a mob counts towards the mob
/// cap (Carpet TIS Addition's `lifeTimeTrackerConsidersMobcap`, default true).
pub(in crate::game) fn considers_mobcap() -> bool {
    super::with_state(|s| s.carpet.as_ref().map(|c| c.lifetime_considers_mobcap()))
        .flatten()
        .unwrap_or(true)
}

/// Whether a removal reason only applies while the mob cap is considered.
fn is_mobcap_removal(reason: &RemovalReason) -> bool {
    matches!(
        reason,
        RemovalReason::Persistent | RemovalReason::PickupBlock | RemovalReason::VehicleMounting
    )
}

#[derive(Default)]
struct LifetimeState {
    tracker: Tracker,
    /// Live entities of the current session, by entity id.
    tracked: HashMap<u32, Tracked>,
}

static STATE: LazyLock<Mutex<LifetimeState>> =
    LazyLock::new(|| Mutex::new(LifetimeState::default()));

fn lock() -> MutexGuard<'static, LifetimeState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Resets the tracker for a new world.
pub(super) fn init() {
    *lock() = LifetimeState::default();
}

/// The world closed: stop tracking and forget the tracked entities.
pub(super) fn stop() {
    let mut state = lock();
    state.tracker.stop_tracking();
    state.tracked.clear();
}

/// Counts one spawn stage transition in `dimension`.
pub(super) fn increase_spawn_stage(dimension: &str) {
    let mut state = lock();
    state.tracker.increase_spawn_stage(dimension);
}

/// The spawn stage counter of `dimension` (tests).
#[cfg(test)]
pub(super) fn spawn_stage(dimension: &str) -> i64 {
    let state = lock();
    state.tracker.spawn_stage(dimension)
}

/// Records an entity spawn when the tracker is running.
///
/// Non-mob entities carry no name: `name=` filters only match mobs, whose plain
/// custom names are passed by [`on_mob_spawn`] (and [`on_spawned_mob`]).
pub(in crate::game) fn on_spawn(
    id: u32,
    entity_type: &str,
    dimension: &str,
    reason: SpawnReason,
    pos: Option<[f64; 3]>,
) {
    record_spawn(id, entity_type, dimension, reason, pos, false, false, None);
}

/// Records a mob spawn when the tracker is running. When the tracker considers
/// the mob cap, a mob that does not count towards it (persistent, either flag)
/// is not tracked. Returns whether the entity is now tracked.
#[allow(clippy::too_many_arguments)]
pub(in crate::game) fn on_mob_spawn(
    id: u32,
    entity_type: &str,
    dimension: &str,
    reason: SpawnReason,
    pos: Option<[f64; 3]>,
    persistent: bool,
    cannot_despawn: bool,
    name: Option<&str>,
) -> bool {
    record_spawn(
        id,
        entity_type,
        dimension,
        reason,
        pos,
        persistent,
        cannot_despawn,
        name,
    )
}

/// Shared implementation of [`on_spawn`] and [`on_mob_spawn`].
#[allow(clippy::too_many_arguments)]
fn record_spawn(
    id: u32,
    entity_type: &str,
    dimension: &str,
    reason: SpawnReason,
    pos: Option<[f64; 3]>,
    persistent: bool,
    cannot_despawn: bool,
    name: Option<&str>,
) -> bool {
    let considers = considers_mobcap();
    let mut state = lock();
    state.tracker.set_considers_mobcap(considers);
    if !state.tracker.is_tracking() {
        return false;
    }
    if considers && !counts_towards_mobcap(persistent, cannot_despawn) {
        return false;
    }
    let stage = state.tracker.spawn_stage(dimension);
    let track_id = state.tracker.track_id();
    if !state
        .tracker
        .record_spawn_checked(dimension, entity_type, reason, pos, name)
    {
        return false;
    }
    state.tracked.insert(
        id,
        Tracked {
            entity_type: entity_type.to_owned(),
            dimension: dimension.to_owned(),
            track_id,
            spawn_stage: stage,
            spawn_pos: pos,
            removed: false,
        },
    );
    true
}

/// The plain custom name of a mob, for `name=` filter matching: its plain
/// `CustomName`, or the plain text of a styled `CustomName` component.
pub(in crate::game) fn mob_spawn_name(m: &horizon_client::mobs::Mob) -> Option<String> {
    m.custom_name
        .clone()
        .or_else(|| m.custom_name_text.as_ref().map(|t| t.plain()))
}

/// `on_mob_spawn` for a mob already in `game.mobs`, taking its type, position,
/// persistence, traversal flags and custom name from it. `name` overrides the
/// mob's own name when given.
pub(in crate::game) fn on_spawned_mob(
    game: &Game<'_>,
    id: u32,
    reason: SpawnReason,
    name: Option<&str>,
) -> bool {
    let Some(m) = game.mobs.iter().find(|m| m.id == id) else {
        return false;
    };
    let position = [m.position.x, m.position.y, m.position.z];
    let persistent = m.persistent;
    let cannot_despawn = crate::mobs::ai::requires_custom_persistence(m);
    let resolved = name.map(str::to_owned).or_else(|| mob_spawn_name(m));
    on_mob_spawn(
        id,
        &m.kind.id,
        game.dim.id(),
        reason,
        Some(position),
        persistent,
        cannot_despawn,
        resolved.as_deref(),
    )
}

/// Records an entity removal when it spawned during the current tracking
/// session. `_dimension` is reserved; the report uses the spawn dimension.
/// Callers pass [`RemovalReason::Other`] where TIS's reason set has no match
/// (a chunk unload, or a player picking up a dropped item); the saved
/// ender-pearl logout uses TIS's [`RemovalReason::PlayerLogout`].
pub(in crate::game) fn on_remove(
    id: u32,
    _dimension: &str,
    reason: RemovalReason,
    pos: Option<[f64; 3]>,
) {
    let considers = considers_mobcap();
    let mut state = lock();
    state.tracker.set_considers_mobcap(considers);
    let Some(tracked) = state.tracked.remove(&id) else {
        return;
    };
    if !state.tracker.is_tracking() || tracked.track_id != state.tracker.track_id() {
        return;
    }
    // A reason that only applies when the mob cap is considered is ignored
    // (and the entry kept) while the rule is off.
    if !removal_reason_valid(&reason, considers) {
        state.tracked.insert(id, tracked);
        return;
    }
    if tracked.removed {
        // The mobcap removal was already recorded: a repeated mobcap removal
        // is ignored, and the final removal just drops the entry.
        if is_mobcap_removal(&reason) {
            state.tracked.insert(id, tracked);
        }
        return;
    }
    let stage = state.tracker.spawn_stage(&tracked.dimension);
    let lifetime = (stage - tracked.spawn_stage).max(0);
    state.tracker.record_removal(
        &tracked.dimension,
        &tracked.entity_type,
        reason.clone(),
        lifetime,
        tracked.spawn_pos,
        pos,
    );
    if is_mobcap_removal(&reason) {
        let mut tracked = tracked;
        tracked.removed = true;
        state.tracked.insert(id, tracked);
    }
}

/// How many entities are currently tracked.
#[allow(dead_code)]
pub(super) fn tracked_count() -> usize {
    let state = lock();
    state.tracked.len()
}

/// Forgets the tracked entities, leaving the tracker's statistics alone.
#[allow(dead_code)]
pub(super) fn clear_tracked() {
    let mut state = lock();
    state.tracked.clear();
}

/// Transient NBT key carrying the spawn reason of a fresh entity across the
/// loaded-entity queue (`/summon` with NBT, portal arrivals). Removed before
/// the compound is kept or saved.
const FRESH_SPAWN_REASON: &str = "horizon:lifetime_spawn_reason";

/// Marks an NBT compound queued by `/summon` as spawned by command.
pub(in crate::game) fn mark_command_spawn(tag: &mut Tag) {
    if let Tag::Compound(c) = tag {
        c.insert(FRESH_SPAWN_REASON.into(), Tag::String("command".into()));
    }
}

/// Marks an NBT compound queued by a portal as a trans-dimension traveller
/// from `source_dim`.
pub(in crate::game) fn mark_portal_spawn(tag: &mut Tag, source_dim: &str) {
    if let Tag::Compound(c) = tag {
        c.insert(
            FRESH_SPAWN_REASON.into(),
            Tag::String(format!("portal:{source_dim}").as_str().into()),
        );
    }
}

/// Takes the transient spawn reason mark out of `tag`, if present.
pub(in crate::game) fn take_fresh_spawn_reason(tag: &mut Tag) -> Option<String> {
    let Tag::Compound(c) = tag else {
        return None;
    };
    match c.remove(&FRESH_SPAWN_REASON.into())? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn marker_spawn_reason(marker: &str) -> Option<SpawnReason> {
    if marker == "command" {
        return Some(SpawnReason::Command);
    }
    if let Some(dim) = marker.strip_prefix("portal:") {
        return Some(SpawnReason::TransDimension(if dim.is_empty() {
            None
        } else {
            Some(dim.to_owned())
        }));
    }
    None
}

/// Whether a loaded entity compound records a spawn: only a fresh add (not an
/// ordinary disk load) carrying a recognised lifetime marker does. TIS has no
/// chunk-load spawn reason, so a plain disk load is not a spawn and stays
/// untracked (its later removal records nothing).
pub(in crate::game) fn should_record_fresh_load(from_disk: bool, marker: Option<&str>) -> bool {
    !from_disk && marker.and_then(marker_spawn_reason).is_some()
}

fn point3(p: horizon_core::geometry::Vec3) -> Option<[f64; 3]> {
    Some([p.x, p.y, p.z])
}

/// Records the spawns of the entities a marked fresh compound just loaded:
/// every entity with an id above `after_id` in the level's lists.
pub(in crate::game) fn on_fresh_entities_loaded(game: &Game<'_>, after_id: u32, marker: &str) {
    let Some(reason) = marker_spawn_reason(marker) else {
        return;
    };
    let dim = game.dim.id();
    for m in &game.mobs {
        if m.id > after_id {
            let position = point3(m.position);
            let name = mob_spawn_name(m);
            on_mob_spawn(
                m.id,
                &m.kind.id,
                dim,
                reason.clone(),
                position,
                m.persistent,
                crate::mobs::ai::requires_custom_persistence(m),
                name.as_deref(),
            );
        }
    }
    for e in &game.dropped {
        if e.id > after_id {
            on_spawn(
                e.id,
                "minecraft:item",
                dim,
                reason.clone(),
                point3(e.position),
            );
        }
    }
    for o in &game.orbs {
        if o.id > after_id {
            on_spawn(
                o.id,
                "minecraft:experience_orb",
                dim,
                reason.clone(),
                point3(o.position),
            );
        }
    }
    for b in &game.boats {
        if b.id > after_id {
            let kind = b.entity_type();
            on_spawn(b.id, kind.as_str(), dim, reason.clone(), point3(b.position));
        }
    }
    for c in &game.carts {
        if c.id > after_id {
            on_spawn(c.id, c.kind.id(), dim, reason.clone(), point3(c.position));
        }
    }
    for t in &game.tnts {
        if t.id > after_id {
            on_spawn(
                t.id,
                "minecraft:tnt",
                dim,
                reason.clone(),
                point3(t.position),
            );
        }
    }
    for f in &game.falling {
        if f.id > after_id {
            on_spawn(
                f.id,
                "minecraft:falling_block",
                dim,
                reason.clone(),
                point3(f.position),
            );
        }
    }
    for o in &game.others {
        if o.id > after_id {
            on_spawn(o.id, &o.kind, dim, reason.clone(), point3(o.position));
        }
    }
    for t in &game.tridents {
        if t.id > after_id {
            on_spawn(
                t.id,
                "minecraft:trident",
                dim,
                reason.clone(),
                point3(t.position),
            );
        }
    }
    for r in &game.rockets {
        if r.id > after_id {
            on_spawn(
                r.id,
                "minecraft:firework_rocket",
                dim,
                reason.clone(),
                point3(r.position),
            );
        }
    }
    for c in &game.crystals {
        if c.id > after_id {
            on_spawn(
                c.id,
                "minecraft:end_crystal",
                dim,
                reason.clone(),
                point3(c.position),
            );
        }
    }
    for a in &game.armor_stands {
        if a.id > after_id {
            on_spawn(
                a.id,
                "minecraft:armor_stand",
                dim,
                reason.clone(),
                point3(a.position),
            );
        }
    }
    for p in game.creatures.projectiles.iter() {
        if p.id > after_id {
            on_spawn(p.id, p.kind.id(), dim, reason.clone(), point3(p.position));
        }
    }
    for f in &game.item_frames {
        if f.id > after_id {
            let (lo, hi) = f.bounds();
            on_spawn(
                f.id,
                f.kind(),
                dim,
                reason.clone(),
                Some([
                    (lo[0] + hi[0]) / 2.0,
                    (lo[1] + hi[1]) / 2.0,
                    (lo[2] + hi[2]) / 2.0,
                ]),
            );
        }
    }
    for p in &game.paintings {
        if p.id > after_id {
            on_spawn(
                p.id,
                "minecraft:painting",
                dim,
                reason.clone(),
                Some([
                    f64::from(p.pos[0]) + 0.5,
                    f64::from(p.pos[1]) + 0.5,
                    f64::from(p.pos[2]) + 0.5,
                ]),
            );
        }
    }
    for f in &game.fangs.list {
        if f.id > after_id {
            on_spawn(
                f.id,
                "minecraft:evoker_fangs",
                dim,
                reason.clone(),
                Some(f.pos),
            );
        }
    }
    for c in &game.breath_clouds {
        if c.id > after_id {
            on_spawn(
                c.id,
                "minecraft:area_effect_cloud",
                dim,
                reason.clone(),
                Some(c.at),
            );
        }
    }
    for s in &game.ominous_spawners {
        if s.id > after_id {
            on_spawn(
                s.id,
                "minecraft:ominous_item_spawner",
                dim,
                reason.clone(),
                Some(s.position),
            );
        }
    }
    for c in &game.cushions {
        if c.id > after_id {
            on_spawn(
                c.id,
                "minecraft:cushion",
                dim,
                reason.clone(),
                point3(c.position),
            );
        }
    }
    for e in &game.end.eyes {
        if e.id > after_id {
            on_spawn(
                e.id,
                "minecraft:eye_of_ender",
                dim,
                reason.clone(),
                Some(e.position.to_array()),
            );
        }
    }
    if let Some(d) = &game.dragon
        && d.id > after_id
    {
        on_spawn(
            d.id,
            "minecraft:ender_dragon",
            dim,
            reason.clone(),
            point3(d.position),
        );
    }
}

/// The entity types the tracker has recorded, sorted and unique.
pub(super) fn available_types() -> Vec<String> {
    let state = lock();
    state.tracker.available_types()
}

/// Runs `/lifetime` for a source of `permission`; true when the command ran.
/// `args` is the text after `lifetime` (empty or starting with a space).
pub(super) fn run_command(game: &mut Game, args: &str, permission: u8) -> bool {
    let allowed = super::with_state(|s| {
        s.carpet
            .as_ref()
            .map(|c| c.command_rule_allows("commandLifeTime", permission))
            .unwrap_or(false)
    });
    if !allowed.unwrap_or(false) {
        answer(game, vec![Line::Unknown]);
        return true;
    }
    let ctx = Ctx {
        game_time: game.world.game_time,
        now_millis: now_millis(),
        console: game.lan_acting.is_none(),
    };
    let source = game.lan_acting.and_then(|conn| {
        let host = game.lan.as_ref()?;
        let guest = host.hub.guests.iter().find(|g| g.conn == conn)?;
        Some(FilterSource {
            dimension: guest.dimension.clone(),
            position: guest.position,
        })
    });
    let considers = considers_mobcap();
    let lines: Vec<Line> = {
        let mut state = lock();
        state.tracker.set_considers_mobcap(considers);
        let track_before = state.tracker.track_id();
        let lines = state
            .tracker
            .command_with_source(args, &ctx, source)
            .into_iter()
            .map(|m| Line::Quiet(super::text::to_text(&m)))
            .collect();
        // `/lifetime tracking start` or `restart` began a new session: forget
        // the tracked entities of the previous one.
        if state.tracker.track_id() != track_before {
            state.tracked.clear();
        }
        lines
    };
    answer(game, lines);
    true
}

/// The words suggested at the top level of `/lifetime`.
const TOP_LEVEL: [&str; 3] = ["tracking", "filter", "help"];
/// The words suggested after `tracking`.
const TRACKING_ACTIONS: [&str; 4] = ["start", "stop", "restart", "realtime"];
/// The words suggested after `filter <target>`.
const FILTER_ACTIONS: [&str; 2] = ["set", "clear"];
/// The statistics suggested after an entity type.
const ENTITY_DETAILS: [&str; 4] = ["lifetime", "spawning", "removal", "realtime"];
/// The word suggested after an entity type and its statistic.
const REALTIME: [&str; 1] = ["realtime"];

/// Completions for `/lifetime`. `args` is the text after `lifetime` (empty or
/// starting with a space); returns the byte offset relative to `args` where
/// the typed word begins, and the candidates.
pub(super) fn complete(args: &str) -> Option<(usize, Vec<String>)> {
    let s = args.strip_prefix(' ')?;
    let base = 1;
    let words: Vec<&str> = s.split(' ').collect();
    let offset = |index: usize| -> usize {
        base + words[..index].iter().map(|w| w.len() + 1).sum::<usize>()
    };
    let is_keyword = |word: &str| matches!(word, "tracking" | "filter" | "help");
    match words.as_slice() {
        [typed] => prefixed(candidates(&TOP_LEVEL, true), base, typed),
        ["tracking", typed] => prefixed(candidates(&TRACKING_ACTIONS, false), offset(1), typed),
        ["filter", typed] => prefixed(candidates(&["global"], true), offset(1), typed),
        ["filter", target, typed] if !target.is_empty() => {
            prefixed(candidates(&FILTER_ACTIONS, false), offset(2), typed)
        }
        [first, typed] if !first.is_empty() && !is_keyword(first) => {
            prefixed(candidates(&ENTITY_DETAILS, false), offset(1), typed)
        }
        [first, _detail, typed] if !first.is_empty() && !is_keyword(first) => {
            prefixed(candidates(&REALTIME, false), offset(2), typed)
        }
        _ => None,
    }
}

/// The literal candidates, plus the tracker's entity types when `with_types`.
fn candidates(literals: &[&str], with_types: bool) -> Vec<String> {
    let mut items: Vec<String> = literals.iter().map(|s| (*s).to_owned()).collect();
    if with_types {
        items.extend(available_types());
    }
    items
}

/// Filters `items` by the lowercase prefix `typed` and returns them with
/// `start`.
fn prefixed(
    items: impl IntoIterator<Item = String>,
    start: usize,
    typed: &str,
) -> Option<(usize, Vec<String>)> {
    let t = typed.to_lowercase();
    let suggestions = items
        .into_iter()
        .filter(|item| item.to_lowercase().starts_with(&t))
        .collect();
    Some((start, suggestions))
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn test_lock() -> MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn check(args: &str, start: usize, expected: &[&str]) {
        assert_eq!(complete(args), Some((start, words(expected))));
    }

    #[test]
    fn spawn_and_removal_record_lifetime() {
        let _guard = test_lock();
        init();
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
        }
        increase_spawn_stage("minecraft:overworld");
        increase_spawn_stage("minecraft:overworld");
        assert_eq!(spawn_stage("minecraft:overworld"), 2);
        on_spawn(
            7,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([1.0, 64.0, 2.0]),
        );
        assert_eq!(tracked_count(), 1);
        for _ in 0..5 {
            increase_spawn_stage("minecraft:overworld");
        }
        assert_eq!(spawn_stage("minecraft:overworld"), 7);
        on_remove(7, "minecraft:overworld", RemovalReason::Death(None), None);
        assert_eq!(tracked_count(), 0);
        let ctx = Ctx {
            game_time: 1200,
            now_millis: 0,
            console: true,
        };
        let report = {
            let mut state = lock();
            state
                .tracker
                .command("creeper", &ctx)
                .iter()
                .map(|m| m.plain())
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(report.contains("Spawn Count: 1, (60.0/h)"), "{report}");
        assert!(report.contains("Removal Count: 1, (60.0/h)"), "{report}");
        assert!(report.contains("Minimum lifetime: 5 gt"), "{report}");
        assert!(report.contains("Maximum lifetime: 5 gt"), "{report}");
        assert!(report.contains("Average lifetime: 5.0000 gt"), "{report}");
        init();
    }

    #[test]
    fn spawn_and_removal_ignored_while_not_tracking() {
        let _guard = test_lock();
        init();
        on_spawn(
            42,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([0.0, 64.0, 0.0]),
        );
        on_remove(
            42,
            "minecraft:overworld",
            RemovalReason::Death(None),
            Some([0.0, 64.0, 0.0]),
        );
        assert_eq!(tracked_count(), 0);
        assert!(available_types().is_empty());
        {
            let state = lock();
            assert!(!state.tracker.is_tracking());
            assert!(state.tracker.worlds.is_empty());
        }
        init();
    }

    #[test]
    fn removal_from_an_old_track_id_is_ignored() {
        let _guard = test_lock();
        init();
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
            assert_eq!(state.tracker.track_id(), 1);
        }
        on_spawn(
            1,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            None,
        );
        assert_eq!(tracked_count(), 1);
        {
            let mut state = lock();
            assert!(state.tracker.stop_tracking());
            assert!(state.tracker.start_tracking(0, 0));
            assert_eq!(state.tracker.track_id(), 2);
        }
        // The old session's tracked entry is still there with track id 1.
        assert_eq!(tracked_count(), 1);
        on_remove(1, "minecraft:overworld", RemovalReason::Death(None), None);
        assert_eq!(tracked_count(), 0);
        {
            let state = lock();
            assert!(state.tracker.available_types().is_empty());
        }
        // `stop` clears the tracked entities and stops the tracker.
        on_spawn(
            2,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            None,
        );
        assert_eq!(tracked_count(), 1);
        stop();
        assert_eq!(tracked_count(), 0);
        {
            let state = lock();
            assert!(!state.tracker.is_tracking());
        }
        init();
    }

    #[test]
    fn complete_suggests_words_with_offsets() {
        let _guard = test_lock();
        init();
        assert_eq!(complete(""), None);
        assert_eq!(complete("carpet"), None);
        check(" ", 1, &["tracking", "filter", "help"]);
        check(" tr", 1, &["tracking"]);
        check(" tracking ", 10, &["start", "stop", "restart", "realtime"]);
        check(" tracking st", 10, &["start", "stop"]);
        check(" filter ", 8, &["global"]);
        check(" filter gl", 8, &["global"]);
        check(" filter global ", 15, &["set", "clear"]);
        check(" filter global c", 15, &["clear"]);
        check(" filter creeper s", 16, &["set"]);
        check(
            " creeper ",
            9,
            &["lifetime", "spawning", "removal", "realtime"],
        );
        check(" creeper li", 9, &["lifetime"]);
        check(" creeper lifetime ", 18, &["realtime"]);
        check(" creeper lifetime r", 18, &["realtime"]);
        assert_eq!(complete(" help "), None);
        init();
    }

    #[test]
    fn available_types_lists_recorded_entities() {
        let _guard = test_lock();
        init();
        assert!(available_types().is_empty());
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
        }
        on_spawn(
            10,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            None,
        );
        on_spawn(
            11,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            None,
        );
        on_spawn(
            12,
            "creeper",
            "minecraft:the_nether",
            SpawnReason::Natural,
            None,
        );
        assert_eq!(available_types(), words(&["creeper", "zombie"]));
        check(" filter c", 8, &["creeper"]);
        check(" filter ", 8, &["global", "creeper", "zombie"]);
        check(" c", 1, &["creeper"]);
        check(" z", 1, &["zombie"]);
        init();
    }

    #[test]
    fn filters_apply_to_recorded_spawns_with_an_anchored_source() {
        let _guard = test_lock();
        init();
        let ctx = Ctx {
            game_time: 1,
            now_millis: 0,
            console: true,
        };
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
            state.tracker.command_with_source(
                " filter global set @e[type=creeper,distance=..5]",
                &ctx,
                Some(FilterSource {
                    dimension: "minecraft:overworld".into(),
                    position: [0.0, 64.0, 0.0],
                }),
            );
        }
        on_spawn(
            1,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([1.0, 64.0, 0.0]),
        );
        on_spawn(
            2,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([20.0, 64.0, 0.0]),
        );
        assert_eq!(tracked_count(), 0);
        on_spawn(
            3,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([2.0, 64.0, 0.0]),
        );
        assert_eq!(tracked_count(), 1);
        // The source dimension must match for positional selectors.
        on_spawn(
            4,
            "creeper",
            "minecraft:the_nether",
            SpawnReason::Natural,
            Some([0.0, 64.0, 0.0]),
        );
        assert_eq!(tracked_count(), 1);
        // A filter set without a source matches creeper anywhere.
        {
            let mut state = lock();
            state
                .tracker
                .command(" filter global set @e[type=creeper]", &ctx);
        }
        on_spawn(
            5,
            "creeper",
            "minecraft:the_nether",
            SpawnReason::Natural,
            Some([50.0, 64.0, 0.0]),
        );
        assert_eq!(tracked_count(), 2);
        assert_eq!(available_types(), words(&["creeper"]));
        init();
    }

    #[test]
    fn mob_spawns_that_do_not_count_towards_the_mobcap_are_not_tracked() {
        let _guard = test_lock();
        init();
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
        }
        let pos = Some([1.0, 64.0, 2.0]);
        assert!(!on_mob_spawn(
            1,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            pos,
            true,
            false,
            None,
        ));
        assert!(!on_mob_spawn(
            2,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            pos,
            false,
            true,
            None,
        ));
        assert_eq!(tracked_count(), 0);
        assert!(on_mob_spawn(
            3,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            pos,
            false,
            false,
            None,
        ));
        assert_eq!(tracked_count(), 1);
        // Filters see the mob's custom name when one is passed.
        let ctx = Ctx {
            game_time: 1,
            now_millis: 0,
            console: true,
        };
        {
            let mut state = lock();
            state
                .tracker
                .command(" filter global set @e[name=Bob]", &ctx);
        }
        assert!(!on_mob_spawn(
            4,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            pos,
            false,
            false,
            Some("Alice"),
        ));
        assert!(on_mob_spawn(
            5,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            pos,
            false,
            false,
            Some("Bob"),
        ));
        assert_eq!(tracked_count(), 2);
        init();
    }

    #[test]
    fn persistent_removal_keeps_the_entry_and_place_block_reenters() {
        let _guard = test_lock();
        init();
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
        }
        increase_spawn_stage("minecraft:overworld");
        on_spawn(
            7,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([0.0, 64.0, 0.0]),
        );
        increase_spawn_stage("minecraft:overworld");
        on_remove(7, "minecraft:overworld", RemovalReason::Persistent, None);
        assert_eq!(tracked_count(), 1);
        {
            let state = lock();
            let tracked = state.tracked.get(&7).expect("entry kept");
            assert!(tracked.removed);
            let data = state
                .tracker
                .worlds
                .get("minecraft:overworld")
                .and_then(|w| w.data.get("creeper"))
                .expect("creeper data");
            assert_eq!(data.removal_count(), 1);
            assert!(
                data.removal_reasons
                    .contains_key(&RemovalReason::Persistent)
            );
        }
        // Re-entering the mob cap with PlaceBlock resets the tracked entry.
        increase_spawn_stage("minecraft:overworld");
        on_spawn(
            7,
            "creeper",
            "minecraft:overworld",
            SpawnReason::PlaceBlock,
            Some([1.0, 64.0, 0.0]),
        );
        {
            let state = lock();
            let tracked = state.tracked.get(&7).expect("re-recorded");
            assert!(!tracked.removed);
            assert_eq!(tracked.spawn_stage, 3);
        }
        increase_spawn_stage("minecraft:overworld");
        on_remove(7, "minecraft:overworld", RemovalReason::Death(None), None);
        assert_eq!(tracked_count(), 0);
        {
            let state = lock();
            let data = state
                .tracker
                .worlds
                .get("minecraft:overworld")
                .and_then(|w| w.data.get("creeper"))
                .expect("creeper data");
            assert_eq!(data.removal_count(), 2);
            assert_eq!(data.spawning_count(), 2);
        }
        // After a mobcap removal, the final removal drops the entry without
        // recording a second removal.
        on_spawn(
            8,
            "creeper",
            "minecraft:overworld",
            SpawnReason::Natural,
            Some([0.0, 64.0, 0.0]),
        );
        on_remove(8, "minecraft:overworld", RemovalReason::Persistent, None);
        assert_eq!(tracked_count(), 1);
        on_remove(8, "minecraft:overworld", RemovalReason::Death(None), None);
        assert_eq!(tracked_count(), 0);
        {
            let state = lock();
            let data = state
                .tracker
                .worlds
                .get("minecraft:overworld")
                .and_then(|w| w.data.get("creeper"))
                .expect("creeper data");
            assert_eq!(data.removal_count(), 3);
            assert_eq!(data.spawning_count(), 3);
        }
        init();
    }

    #[test]
    fn mob_pickup_and_trans_dimension_removals_keep_their_reasons() {
        let _guard = test_lock();
        init();
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
        }
        let pos = Some([1.0, 64.0, 2.0]);
        on_spawn(
            20,
            "minecraft:item",
            "minecraft:overworld",
            SpawnReason::BlockDrop,
            pos,
        );
        on_remove(
            20,
            "minecraft:overworld",
            RemovalReason::MobPickup("minecraft:fox".to_owned()),
            Some([2.0, 64.0, 2.0]),
        );
        on_spawn(
            21,
            "minecraft:item",
            "minecraft:overworld",
            SpawnReason::BlockDrop,
            pos,
        );
        on_remove(
            21,
            "minecraft:overworld",
            RemovalReason::TransDimension(Some("minecraft:the_nether".to_owned())),
            Some([3.0, 64.0, 2.0]),
        );
        on_spawn(
            22,
            "minecraft:item",
            "minecraft:overworld",
            SpawnReason::BlockDrop,
            pos,
        );
        on_remove(
            22,
            "minecraft:overworld",
            RemovalReason::Other,
            Some([4.0, 64.0, 2.0]),
        );
        {
            let state = lock();
            let data = state
                .tracker
                .worlds
                .get("minecraft:overworld")
                .and_then(|w| w.data.get("minecraft:item"))
                .expect("item data");
            assert_eq!(data.spawning_count(), 3);
            assert_eq!(data.removal_count(), 3);
            assert!(
                data.removal_reasons
                    .contains_key(&RemovalReason::MobPickup("minecraft:fox".to_owned()))
            );
            assert!(
                data.removal_reasons
                    .contains_key(&RemovalReason::TransDimension(Some(
                        "minecraft:the_nether".to_owned()
                    )))
            );
            assert!(data.removal_reasons.contains_key(&RemovalReason::Other));
            let lines: Vec<String> = data
                .removal_reason_lines(1200)
                .iter()
                .map(|line| line.plain())
                .collect();
            assert!(
                lines
                    .iter()
                    .any(|line| line.starts_with("  Picked up by minecraft:fox:")),
                "{lines:?}"
            );
            assert!(
                lines
                    .iter()
                    .any(|line| { line.starts_with("  Trans-dimension to minecraft:the_nether:") }),
                "{lines:?}"
            );
        }
        init();
    }

    /// Ordinary chunk loads record no spawn; only a fresh add with a lifetime
    /// marker does (TIS has no chunk-load spawn reason). A later removal of an
    /// untracked loaded entity therefore records nothing, while a chunk unload
    /// of a tracked entity is `Other` (also not a TIS reason).
    #[test]
    fn fresh_marker_loads_track_but_ordinary_disk_loads_do_not() {
        let _guard = test_lock();
        init();
        assert!(should_record_fresh_load(false, Some("command")));
        assert!(should_record_fresh_load(
            false,
            Some("portal:minecraft:overworld")
        ));
        assert!(!should_record_fresh_load(true, Some("command")));
        assert!(!should_record_fresh_load(true, None));
        assert!(!should_record_fresh_load(false, None));
        assert!(!should_record_fresh_load(false, Some("unknown")));
        assert_eq!(marker_spawn_reason("command"), Some(SpawnReason::Command));
        assert_eq!(
            marker_spawn_reason("portal:minecraft:the_nether"),
            Some(SpawnReason::TransDimension(Some(
                "minecraft:the_nether".to_owned()
            )))
        );
        {
            let mut state = lock();
            assert!(state.tracker.start_tracking(0, 0));
        }
        // A tracked entity removed on chunk unload records `Other`.
        on_spawn(
            30,
            "zombie",
            "minecraft:overworld",
            SpawnReason::Natural,
            None,
        );
        on_remove(30, "minecraft:overworld", RemovalReason::Other, None);
        // An entity that was never tracked (an ordinary disk load) records no
        // removal at all, even when unloaded.
        on_remove(31, "minecraft:overworld", RemovalReason::Other, None);
        // The saved ender-pearl logout path uses TIS's PlayerLogout reason.
        on_spawn(
            32,
            "minecraft:ender_pearl",
            "minecraft:overworld",
            SpawnReason::MobThrow("minecraft:player".into()),
            None,
        );
        on_remove(32, "minecraft:overworld", RemovalReason::PlayerLogout, None);
        {
            let state = lock();
            let zombie = state
                .tracker
                .worlds
                .get("minecraft:overworld")
                .and_then(|w| w.data.get("zombie"))
                .expect("zombie data");
            assert_eq!(zombie.removal_count(), 1);
            assert!(zombie.removal_reasons.contains_key(&RemovalReason::Other));
            let pearl = state
                .tracker
                .worlds
                .get("minecraft:overworld")
                .and_then(|w| w.data.get("minecraft:ender_pearl"))
                .expect("pearl data");
            assert_eq!(pearl.removal_count(), 1);
            assert!(
                pearl
                    .removal_reasons
                    .contains_key(&RemovalReason::PlayerLogout)
            );
            assert_eq!(state.tracked.len(), 0);
        }
        init();
    }
}
