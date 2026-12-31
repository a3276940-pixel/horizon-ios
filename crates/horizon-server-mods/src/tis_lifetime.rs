//! Carpet TIS Addition 1.71.1's `/lifetime` tracker core: lifetimes, spawn and removal
//! reasons, per-dimension statistics, filters and the `/lifetime` command's messages.
//!
//! Everything here is pure state and logic. The game's glue registers a dimension, observes
//! entity spawns and removals and calls [`Tracker::record_spawn`] / [`Tracker::record_removal`];
//! [`Tracker::command`] answers `/lifetime` chat commands. Reason names match Carpet TIS
//! Addition's `en_us.json`.

use std::collections::{BTreeMap, BTreeSet};

use crate::messenger::{Message, c};

const HELP_SUMMARY: &str = "A tracker to track lifetime and spawn / removal reasons from all newly spawned and removed entities";
const LIFETIME_OVERVIEW_DESC: &str =
    "The amount of spawning stage passing between entity spawning and entity removal";
const DOC_LINE: &str = "Complete doc: https://carpet.tis.world/docs/commands#lifetime";

/// Why an entity was spawned, as classified by Carpet TIS Addition's lifetime tracker.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpawnReason {
    BlockDrop,
    Breeding,
    Command,
    Container,
    Dispensed,
    Item,
    Jockey,
    JockeyMount,
    Natural,
    PlaceBlock,
    PlayerLogin,
    PortalPigman,
    Raid,
    Slime,
    Spawner,
    Summon,
    VehicleDismounting,
    ZombieReinforce,
    MobDrop(String),
    MobThrow(String),
    MobConversion(String),
    StatusEffect(String),
    TransDimension(Option<String>),
}

impl SpawnReason {
    /// The `en_us.json` text of this spawn reason.
    pub fn text(&self) -> String {
        match self {
            SpawnReason::BlockDrop => "Block drop".to_owned(),
            SpawnReason::Breeding => "Breeding".to_owned(),
            SpawnReason::Command => "/summon command".to_owned(),
            SpawnReason::Container => "Dropped from container".to_owned(),
            SpawnReason::Dispensed => "Dispensed by block".to_owned(),
            SpawnReason::Item => "Spawned by item".to_owned(),
            SpawnReason::Jockey => "Jockey".to_owned(),
            SpawnReason::JockeyMount => "Jockey mount".to_owned(),
            SpawnReason::Natural => "Natural spawning".to_owned(),
            SpawnReason::PlaceBlock => "Placed down a block".to_owned(),
            SpawnReason::PlayerLogin => "Player login".to_owned(),
            SpawnReason::PortalPigman => "Nether portal pigman spawning".to_owned(),
            SpawnReason::Raid => "Spawned in raid as raider".to_owned(),
            SpawnReason::Slime => "Slime division".to_owned(),
            SpawnReason::Spawner => "Spawned by spawner".to_owned(),
            SpawnReason::Summon => "Be summoned by entity or block".to_owned(),
            SpawnReason::VehicleDismounting => "Dismounts from a vehicle".to_owned(),
            SpawnReason::ZombieReinforce => "Zombie Reinforce".to_owned(),
            SpawnReason::MobDrop(mob) => format!("Dropped by {mob}"),
            SpawnReason::MobThrow(mob) => format!("Thrown by {mob}"),
            SpawnReason::MobConversion(mob) => format!("Converted from {mob}"),
            SpawnReason::StatusEffect(effect) => format!("Status effect ({effect})"),
            SpawnReason::TransDimension(Some(dimension)) => {
                format!("Trans-dimension from {dimension}")
            }
            SpawnReason::TransDimension(None) => "Trans-dimension".to_owned(),
        }
    }
}

/// Why an entity was removed, as classified by Carpet TIS Addition's lifetime tracker.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RemovalReason {
    DespawnRandomly,
    DespawnImmediately,
    DespawnDifficulty,
    DespawnTimeout,
    Exploded,
    Hopper,
    Merge,
    Other,
    Persistent,
    PickupBlock,
    PlayerLogout,
    VehicleMounting,
    Void,
    MobPickup(String),
    MobConversion(String),
    Death(Option<String>),
    TransDimension(Option<String>),
}

impl RemovalReason {
    /// The `en_us.json` text of this removal reason.
    pub fn text(&self) -> String {
        match self {
            RemovalReason::DespawnRandomly => "Randomly despawn".to_owned(),
            RemovalReason::DespawnImmediately => "Immediately despawn".to_owned(),
            RemovalReason::DespawnDifficulty => "Despawn for difficulty".to_owned(),
            RemovalReason::DespawnTimeout => "Despawn for timeout".to_owned(),
            RemovalReason::Exploded => "Self-exploded".to_owned(),
            RemovalReason::Hopper => "Collected by hopper".to_owned(),
            RemovalReason::Merge => "Entity merging".to_owned(),
            RemovalReason::Other => "Other".to_owned(),
            RemovalReason::Persistent => "Becomes persistent".to_owned(),
            RemovalReason::PickupBlock => "Picked up a block".to_owned(),
            RemovalReason::PlayerLogout => "Player logout".to_owned(),
            RemovalReason::VehicleMounting => "Rides on a vehicle".to_owned(),
            RemovalReason::Void => "Entering void".to_owned(),
            RemovalReason::MobPickup(mob) => format!("Picked up by {mob}"),
            RemovalReason::MobConversion(mob) => format!("Converted to {mob}"),
            RemovalReason::Death(None) => "Death".to_owned(),
            RemovalReason::Death(Some(source)) => format!("Death damage source: {source}"),
            RemovalReason::TransDimension(Some(dimension)) => {
                format!("Trans-dimension to {dimension}")
            }
            RemovalReason::TransDimension(None) => "Trans-dimension".to_owned(),
        }
    }
}

/// Whether a spawn with this reason is tracked, given whether the tracker considers the
/// mob cap. Placing a block (endermen) and dismounting a vehicle only count when the mob
/// cap is taken into account.
pub fn spawn_reason_valid(reason: &SpawnReason, considers_mobcap: bool) -> bool {
    match reason {
        SpawnReason::PlaceBlock | SpawnReason::VehicleDismounting => considers_mobcap,
        _ => true,
    }
}

/// Whether a removal with this reason is tracked, given whether the tracker considers the
/// mob cap. Becoming persistent, picking up a block (endermen) and mounting a vehicle only
/// count when the mob cap is taken into account.
pub fn removal_reason_valid(reason: &RemovalReason, considers_mobcap: bool) -> bool {
    match reason {
        RemovalReason::Persistent
        | RemovalReason::PickupBlock
        | RemovalReason::VehicleMounting => considers_mobcap,
        _ => true,
    }
}

/// Whether an entity with these flags still counts towards the mob cap.
pub fn counts_towards_mobcap(persistent: bool, cannot_despawn: bool) -> bool {
    !persistent && !cannot_despawn
}

/// One lifetime sample: its lifetime in game ticks and where it started and ended.
#[derive(Clone, Debug, PartialEq)]
pub struct StatisticElement {
    pub time: i64,
    pub dimension: Option<String>,
    pub spawn_pos: Option<[f64; 3]>,
    pub removal_pos: Option<[f64; 3]>,
}

/// Count, sum, minimum and maximum lifetime (in game ticks) of a set of removals.
#[derive(Clone, Debug, Default)]
pub struct LifeTimeStatistic {
    pub count: u64,
    pub time_sum: i128,
    pub min: Option<StatisticElement>,
    pub max: Option<StatisticElement>,
}

impl LifeTimeStatistic {
    /// Adds one sample. The existing minimum or maximum is kept on a tie.
    pub fn update(
        &mut self,
        time: i64,
        dimension: Option<&str>,
        spawn_pos: Option<[f64; 3]>,
        removal_pos: Option<[f64; 3]>,
    ) {
        self.count += 1;
        self.time_sum += i128::from(time);
        let element = StatisticElement {
            time,
            dimension: dimension.map(str::to_owned),
            spawn_pos,
            removal_pos,
        };
        if self.min.as_ref().is_none_or(|min| time < min.time) {
            self.min = Some(element.clone());
        }
        if self.max.as_ref().is_none_or(|max| time > max.time) {
            self.max = Some(element);
        }
    }

    /// Whether at least one lifetime was recorded.
    pub fn is_valid(&self) -> bool {
        self.count > 0
    }

    /// The average lifetime in game ticks, or `None` when no sample was recorded.
    pub fn average(&self) -> Option<f64> {
        if self.count == 0 {
            None
        } else {
            Some(self.time_sum as f64 / self.count as f64)
        }
    }

    /// `"<min>/<max>/<avg:.2>"` with an optional `" (gt)"` suffix, or `"N/A"` when invalid.
    pub fn compressed(&self, show_gt_suffix: bool) -> String {
        if !self.is_valid() {
            return "N/A".to_owned();
        }
        let min = self.min.as_ref().map_or(0, |element| element.time);
        let max = self.max.as_ref().map_or(0, |element| element.time);
        let avg = self.average().unwrap_or(0.0);
        let suffix = if show_gt_suffix { " (gt)" } else { "" };
        format!("{min}/{max}/{avg:.2}{suffix}")
    }

    /// The minimum, maximum and average lifetime lines, or one `"{indent}N/A"` line when
    /// invalid.
    pub fn result_lines(&self, indent: &str) -> Vec<Message> {
        if !self.is_valid() {
            return vec![c([styled("w", format!("{indent}N/A"))])];
        }
        let min = self.min.as_ref().map_or(0, |element| element.time);
        let max = self.max.as_ref().map_or(0, |element| element.time);
        let avg = self.average().unwrap_or(0.0);
        vec![
            c([
                styled("w", indent),
                styled("q", "Minimum lifetime"),
                styled("g", ": "),
                styled("q", format!("{min} gt")),
            ]),
            c([
                styled("w", indent),
                styled("q", "Maximum lifetime"),
                styled("g", ": "),
                styled("q", format!("{max} gt")),
            ]),
            c([
                styled("w", indent),
                styled("q", "Average lifetime"),
                styled("g", ": "),
                styled("q", format!("{avg:.4} gt")),
            ]),
        ]
    }
}

/// Spawn count and the most recent spawn position and dimension for one spawn reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpawningStatistic {
    pub count: u64,
    pub last_pos: Option<[f64; 3]>,
    pub last_dimension: Option<String>,
}

impl SpawningStatistic {
    /// Counts one spawn and replaces the last sample.
    pub fn update(&mut self, pos: Option<[f64; 3]>, dim: Option<&str>) {
        self.count += 1;
        self.last_pos = pos;
        self.last_dimension = dim.map(str::to_owned);
    }
}

/// Everything the tracker knows about one entity type in one dimension.
#[derive(Clone, Debug, Default)]
pub struct BasicTrackedData {
    pub spawning_reasons: BTreeMap<SpawnReason, SpawningStatistic>,
    pub removal_reasons: BTreeMap<RemovalReason, LifeTimeStatistic>,
    pub lifetime: LifeTimeStatistic,
}

impl BasicTrackedData {
    /// Records one spawn of this entity type.
    pub fn update_spawning(
        &mut self,
        reason: SpawnReason,
        pos: Option<[f64; 3]>,
        dim: Option<&str>,
    ) {
        self.spawning_reasons
            .entry(reason)
            .or_default()
            .update(pos, dim);
    }

    /// Records one removal, updating the overall lifetime and the removal reason's lifetime.
    pub fn update_removal(
        &mut self,
        reason: RemovalReason,
        time: i64,
        dim: Option<&str>,
        spawn_pos: Option<[f64; 3]>,
        removal_pos: Option<[f64; 3]>,
    ) {
        self.lifetime.update(time, dim, spawn_pos, removal_pos);
        self.removal_reasons
            .entry(reason)
            .or_default()
            .update(time, dim, spawn_pos, removal_pos);
    }

    /// Total number of recorded spawns.
    pub fn spawning_count(&self) -> u64 {
        self.spawning_reasons.values().map(|stat| stat.count).sum()
    }

    /// Total number of recorded removals.
    pub fn removal_count(&self) -> u64 {
        self.removal_reasons.values().map(|stat| stat.count).sum()
    }

    /// Whether any spawn reason was recorded.
    pub fn has_spawning(&self) -> bool {
        !self.spawning_reasons.is_empty()
    }

    /// Whether any removal reason was recorded.
    pub fn has_removal(&self) -> bool {
        !self.removal_reasons.is_empty()
    }

    /// `Spawn Count: <count>, (<rate>/h)`.
    pub fn spawning_count_line(&self, ticks: i64) -> Message {
        let rate = rate_per_hour_text(self.spawning_count() as i64, ticks);
        c([
            styled("g", "Spawn Count"),
            styled("g", ": "),
            styled("e", rate),
        ])
    }

    /// `Removal Count: <count>, (<rate>/h)`.
    pub fn removal_count_line(&self, ticks: i64) -> Message {
        let rate = rate_per_hour_text(self.removal_count() as i64, ticks);
        c([
            styled("g", "Removal Count"),
            styled("g", ": "),
            styled("e", rate),
        ])
    }

    /// One line per spawn reason (`"  <Reason>: <count>, (<rate>/h) <pct>%"`), sorted by
    /// count descending and, on ties, by the reason's enum order.
    pub fn spawning_reason_lines(&self, ticks: i64) -> Vec<Message> {
        let total = self.spawning_count();
        let mut stats: Vec<(&SpawnReason, &SpawningStatistic)> =
            self.spawning_reasons.iter().collect();
        stats.sort_by(|a, b| b.1.count.cmp(&a.1.count));
        let mut lines = Vec::new();
        for (reason, stat) in stats {
            lines.push(reason_line(&reason.text(), stat.count, total, ticks));
        }
        lines
    }

    /// Like [`Self::spawning_reason_lines`] for removal reasons, with each reason's lifetime
    /// `result_lines("    ")` appended under its line.
    pub fn removal_reason_lines(&self, ticks: i64) -> Vec<Message> {
        let total = self.lifetime.count;
        let mut stats: Vec<(&RemovalReason, &LifeTimeStatistic)> =
            self.removal_reasons.iter().collect();
        stats.sort_by(|a, b| b.1.count.cmp(&a.1.count));
        let mut lines = Vec::new();
        for (reason, stat) in stats {
            lines.push(reason_line(&reason.text(), stat.count, total, ticks));
            lines.extend(stat.result_lines("    "));
        }
        lines
    }

    /// The overall lifetime compressed, with or without the `" (gt)"` suffix.
    pub fn compressed_lifetime(&self, show_gt: bool) -> String {
        self.lifetime.compressed(show_gt)
    }
}

/// Formats `<amount>, (<amount per hour>:.1/h)` over `ticks` game ticks (72000 ticks an hour).
pub fn rate_per_hour_text(amount: i64, ticks: i64) -> String {
    let rate = amount as f64 * 72000.0 / ticks.max(1) as f64;
    format!("{amount}, ({rate:.1}/h)")
}

/// Per-dimension tracker state.
#[derive(Clone, Debug, Default)]
pub struct WorldTracker {
    pub data: BTreeMap<String, BasicTrackedData>,
    pub spawn_stage_counter: i64,
}

/// The lifetime tracker state of the server.
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    /// Whether spawns and removals are being recorded.
    pub tracking: bool,
    /// Game time (in ticks) when the current tracking session started.
    pub start_tick: i64,
    /// Wall-clock milliseconds when the current tracking session started.
    pub start_millis: u128,
    /// Incremented by every start; 0 before the tracker first ran.
    pub track_id: u32,
    /// Per-dimension tracked data, keyed by dimension id.
    pub worlds: BTreeMap<String, WorldTracker>,
    /// Entity filters: `"global"` or an entity type to the selectors logging should match.
    pub filters: BTreeMap<String, Vec<String>>,
    /// Parsed entity filters, keyed like [`Self::filters`].
    pub parsed_filters: BTreeMap<String, Vec<EntitySelector>>,
    /// Where each filter was set from, keyed like [`Self::filters`]. Selectors with positional
    /// options are anchored at this source.
    pub filter_sources: BTreeMap<String, FilterSource>,
    /// Whether mob cap is taken into account when tracking spawns.
    pub considers_mobcap: bool,
}

/// The server state a `/lifetime` command reads.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    pub game_time: i64,
    pub now_millis: u128,
    pub console: bool,
}

/// The dimension and position a filter selector was set from.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterSource {
    pub dimension: String,
    pub position: [f64; 3],
}

/// Strips the `minecraft:` namespace from an entity type id.
fn normalize_type(s: &str) -> &str {
    s.strip_prefix("minecraft:").unwrap_or(s)
}

/// The selector head: which entities the selector kind includes on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectorKind {
    All,
    AllPlayers,
    NearestPlayer,
    RandomPlayer,
    CurrentEntity,
}

impl SelectorKind {
    fn matches(self, normalized_entity_type: &str) -> bool {
        match self {
            SelectorKind::All => true,
            SelectorKind::AllPlayers
            | SelectorKind::NearestPlayer
            | SelectorKind::RandomPlayer
            | SelectorKind::CurrentEntity => normalized_entity_type == "player",
        }
    }
}

/// A parsed `distance=` range.
#[derive(Clone, Debug, PartialEq)]
struct DistanceRange {
    min: Option<f64>,
    max: Option<f64>,
}

impl DistanceRange {
    fn contains(&self, distance: f64) -> bool {
        self.min.is_none_or(|min| distance >= min)
            && self.max.is_none_or(|max| distance <= max)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct TypeEntry {
    negated: bool,
    entity_type: String,
}

/// The combined `type=` options of one selector.
#[derive(Clone, Debug, PartialEq)]
struct TypeFilter {
    entries: Vec<TypeEntry>,
}

impl TypeFilter {
    fn matches(&self, normalized_entity_type: &str) -> bool {
        let mut has_positive = false;
        let mut positive_matches = false;
        for entry in &self.entries {
            let is_match = entry.entity_type == normalized_entity_type;
            if entry.negated {
                if is_match {
                    return false;
                }
            } else {
                has_positive = true;
                positive_matches |= is_match;
            }
        }
        !has_positive || positive_matches
    }
}

/// A parsed Minecraft-style entity selector (`@e`, `@a`, `@p`, `@r` or `@s` with optional
/// `[...]` options).
///
/// Positional options (`distance`, `x`, `y`, `z`, `dx`, `dy`, `dz`) are anchored at the
/// [`FilterSource`] the filter was set from: without a source, in a different dimension,
/// or without an entity position they do not match. `x`/`y`/`z` are absolute box minima
/// (missing axes default to the source position) and `dx`/`dy`/`dz` are box deltas
/// (missing deltas default to 0).
///
/// `limit` (a positive 32-bit integer) and `sort` (`nearest`, `furthest`, `random` or
/// `arbitrary`) are validated like vanilla's selector reader but ignored for matching:
/// Carpet TIS Addition's `EntityFilter` tests only the selector's per-entity predicate.
#[derive(Clone, Debug, PartialEq)]
pub struct EntitySelector {
    kind: SelectorKind,
    type_filter: Option<TypeFilter>,
    name: Option<String>,
    distance: Option<DistanceRange>,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
    dx: Option<f64>,
    dy: Option<f64>,
    dz: Option<f64>,
}

impl EntitySelector {
    /// Parses a selector, returning a descriptive error for invalid or unsupported syntax.
    pub fn parse(text: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Empty entity selector".to_owned());
        }
        let mut chars = trimmed.chars();
        let first = chars.next().unwrap();
        if first != '@' {
            return Err(format!(
                "Invalid entity selector \"{trimmed}\": a player name selector must start with @e, @a, @p, @r or @s"
            ));
        }
        let Some(kind_char) = chars.next() else {
            return Err(format!(
                "Invalid entity selector \"{trimmed}\": missing selector kind"
            ));
        };
        let kind = match kind_char {
            'e' => SelectorKind::All,
            'a' => SelectorKind::AllPlayers,
            'p' => SelectorKind::NearestPlayer,
            'r' => SelectorKind::RandomPlayer,
            's' => SelectorKind::CurrentEntity,
            _ => {
                return Err(format!(
                    "Invalid entity selector \"{trimmed}\": unknown selector kind @{kind_char}"
                ));
            }
        };
        let rest = trimmed[1 + kind_char.len_utf8()..].trim();
        let mut selector = EntitySelector {
            kind,
            type_filter: None,
            name: None,
            distance: None,
            x: None,
            y: None,
            z: None,
            dx: None,
            dy: None,
            dz: None,
        };
        if rest.is_empty() {
            return Ok(selector);
        }
        if !rest.starts_with('[') {
            return Err(format!(
                "Invalid entity selector \"{trimmed}\": unexpected text after selector kind"
            ));
        }
        if !rest.ends_with(']') {
            return Err(format!(
                "Invalid entity selector \"{trimmed}\": unbalanced brackets"
            ));
        }
        let inner = &rest[1..rest.len() - 1];
        if inner.trim().is_empty() {
            return Err("Empty selector option".to_owned());
        }
        let mut last_was_type = false;
        let mut type_default_negated = false;
        for raw in split_selector_options(inner)? {
            let segment = raw.trim();
            if segment.is_empty() {
                return Err("Empty selector option".to_owned());
            }
            let Some((raw_key, raw_value)) = segment.split_once('=') else {
                if last_was_type {
                    add_type_entry(&mut selector.type_filter, segment, type_default_negated)?;
                    continue;
                }
                return Err(format!(
                    "Invalid selector option \"{segment}\": missing '='"
                ));
            };
            let key = raw_key.trim().to_ascii_lowercase();
            if key.is_empty() {
                return Err(format!(
                    "Invalid selector option \"{segment}\": missing option name"
                ));
            }
            let value = raw_value.trim();
            match key.as_str() {
                "type" => {
                    if value.is_empty() {
                        return Err("Missing value for selector option: type".to_owned());
                    }
                    type_default_negated = value.starts_with('!');
                    add_type_entry(&mut selector.type_filter, value, type_default_negated)?;
                    last_was_type = true;
                }
                "name" => {
                    selector.name = Some(parse_name_value(value)?);
                    last_was_type = false;
                }
                "distance" => {
                    selector.distance = Some(parse_distance_range(value)?);
                    last_was_type = false;
                }
                "x" => {
                    selector.x = Some(parse_coordinate(value, "x")?);
                    last_was_type = false;
                }
                "y" => {
                    selector.y = Some(parse_coordinate(value, "y")?);
                    last_was_type = false;
                }
                "z" => {
                    selector.z = Some(parse_coordinate(value, "z")?);
                    last_was_type = false;
                }
                "dx" => {
                    selector.dx = Some(parse_coordinate(value, "dx")?);
                    last_was_type = false;
                }
                "dy" => {
                    selector.dy = Some(parse_coordinate(value, "dy")?);
                    last_was_type = false;
                }
                "dz" => {
                    selector.dz = Some(parse_coordinate(value, "dz")?);
                    last_was_type = false;
                }
                "limit" => {
                    // Vanilla's selector reader validates `limit` and `sort`, but Carpet TIS
                    // Addition's `EntityFilter` only tests the per-entity predicate: both are
                    // accepted, validated and ignored when matching.
                    parse_limit(value)?;
                    last_was_type = false;
                }
                "sort" => {
                    parse_sort(value)?;
                    last_was_type = false;
                }
                "tag" | "nbt" | "scores" | "gamemode" | "team" | "level" | "predicate"
                | "advancements" | "x_rotation" | "y_rotation" => {
                    return Err(format!("Unsupported selector option: {key}"));
                }
                _ => return Err(format!("Unknown selector option: {key}")),
            }
        }
        Ok(selector)
    }

    /// Whether an entity of `entity_type` matches this selector. `source` anchors positional
    /// options (`distance` and the `x`/`y`/`z`/`dx`/`dy`/`dz` box); selectors without
    /// positional options ignore the source and match across dimensions.
    pub fn matches(
        &self,
        entity_type: &str,
        pos: Option<[f64; 3]>,
        dimension: &str,
        name: Option<&str>,
        source: Option<&FilterSource>,
    ) -> bool {
        let normalized_entity_type = normalize_type(entity_type);
        if !self.kind.matches(normalized_entity_type) {
            return false;
        }
        if let Some(type_filter) = &self.type_filter
            && !type_filter.matches(normalized_entity_type)
        {
            return false;
        }
        if let Some(expected_name) = &self.name
            && name != Some(expected_name.as_str())
        {
            return false;
        }
        if self.is_world_limited() {
            let Some(source) = source else {
                return false;
            };
            if source.dimension != dimension {
                return false;
            }
            if let Some(range) = &self.distance {
                let Some(pos) = pos else {
                    return false;
                };
                let distance = distance_between(pos, source.position);
                if !range.contains(distance) {
                    return false;
                }
            }
            if self.has_box() {
                let Some(pos) = pos else {
                    return false;
                };
                let origin = source.position;
                let min_x = self.x.unwrap_or(origin[0]);
                let min_y = self.y.unwrap_or(origin[1]);
                let min_z = self.z.unwrap_or(origin[2]);
                let max_x = min_x + self.dx.unwrap_or(0.0);
                let max_y = min_y + self.dy.unwrap_or(0.0);
                let max_z = min_z + self.dz.unwrap_or(0.0);
                if !(min_x..=max_x).contains(&pos[0])
                    || !(min_y..=max_y).contains(&pos[1])
                    || !(min_z..=max_z).contains(&pos[2])
                {
                    return false;
                }
            }
        }
        true
    }

    fn is_world_limited(&self) -> bool {
        self.distance.is_some()
            || self.x.is_some()
            || self.y.is_some()
            || self.z.is_some()
            || self.dx.is_some()
            || self.dy.is_some()
            || self.dz.is_some()
    }

    fn has_box(&self) -> bool {
        self.x.is_some()
            || self.y.is_some()
            || self.z.is_some()
            || self.dx.is_some()
            || self.dy.is_some()
            || self.dz.is_some()
    }
}

/// Validates an entity selector without keeping the parsed form.
pub fn validate_selector(text: &str) -> Result<(), String> {
    EntitySelector::parse(text).map(|_| ())
}

fn distance_between(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Splits the inside of `[...]` on commas outside quotes, rejecting nested brackets and
/// unbalanced quotes.
fn split_selector_options(inner: &str) -> Result<Vec<String>, String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in inner.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                current.push(ch);
            }
            ',' => segments.push(std::mem::take(&mut current)),
            '[' | ']' => return Err("Unbalanced brackets in entity selector".to_owned()),
            _ => current.push(ch),
        }
    }
    if quote.is_some() {
        return Err("Unbalanced quotes in entity selector".to_owned());
    }
    segments.push(current);
    Ok(segments)
}

fn add_type_entry(
    filter: &mut Option<TypeFilter>,
    token: &str,
    default_negated: bool,
) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("Missing value for selector option: type".to_owned());
    }
    let (negated, id) = if let Some(rest) = token.strip_prefix('!') {
        (true, rest.trim())
    } else {
        (default_negated, token)
    };
    if id.is_empty() {
        return Err("Missing value for selector option: type".to_owned());
    }
    if id.starts_with('#') {
        return Err("Unsupported selector option: type".to_owned());
    }
    if id
        .chars()
        .any(|ch| ch.is_whitespace() || ch == '=' || ch == '[' || ch == ']' || ch == '#')
    {
        return Err(format!("Invalid entity type in selector: {id}"));
    }
    let normalized = normalize_type(id);
    if normalized.is_empty() {
        return Err(format!("Invalid entity type in selector: {id}"));
    }
    filter
        .get_or_insert_with(|| TypeFilter {
            entries: Vec::new(),
        })
        .entries
        .push(TypeEntry {
            negated,
            entity_type: normalized.to_owned(),
        });
    Ok(())
}

fn parse_name_value(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Missing value for selector option: name".to_owned());
    }
    let first = value.chars().next().unwrap();
    if first == '"' || first == '\'' {
        if value.len() < 2 || !value.ends_with(first) {
            return Err("Unbalanced quotes in selector option: name".to_owned());
        }
        let inner = &value[1..value.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                let Some(next) = chars.next() else {
                    return Err("Invalid escape in selector option: name".to_owned());
                };
                out.push(next);
            } else if ch == first {
                return Err("Invalid quotes in selector option: name".to_owned());
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else if value.contains(['"', '\'']) {
        Err("Invalid quotes in selector option: name".to_owned())
    } else {
        Ok(value.to_owned())
    }
}

fn parse_coordinate(value: &str, name: &str) -> Result<f64, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("Missing value for selector option: {name}"));
    }
    let number: f64 = value
        .parse()
        .map_err(|_| format!("Invalid number for selector option {name}: {value}"))?;
    if !number.is_finite() {
        return Err(format!("Invalid number for selector option {name}: {value}"));
    }
    Ok(number)
}

fn parse_distance_range(value: &str) -> Result<DistanceRange, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Missing value for selector option: distance".to_owned());
    }
    if let Some((low, high)) = value.split_once("..") {
        if high.contains("..") {
            return Err(format!("Invalid distance range: {value}"));
        }
        let low = low.trim();
        let high = high.trim();
        if low.is_empty() && high.is_empty() {
            return Err(format!("Invalid distance range: {value}"));
        }
        let min = if low.is_empty() {
            None
        } else {
            Some(parse_distance_bound(low, value)?)
        };
        let max = if high.is_empty() {
            None
        } else {
            Some(parse_distance_bound(high, value)?)
        };
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(format!("Invalid distance range: {value}"));
        }
        Ok(DistanceRange { min, max })
    } else {
        let bound = parse_distance_bound(value, value)?;
        Ok(DistanceRange {
            min: Some(bound),
            max: Some(bound),
        })
    }
}

fn parse_distance_bound(text: &str, whole: &str) -> Result<f64, String> {
    let number: f64 = text
        .parse()
        .map_err(|_| format!("Invalid distance range: {whole}"))?;
    if !number.is_finite() || number < 0.0 {
        return Err(format!("Invalid distance range: {whole}"));
    }
    Ok(number)
}

/// Vanilla `EntitySelectorReader.readLimit`: a positive decimal 32-bit integer (`+1` and
/// non-numbers are rejected).
fn parse_limit(value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Missing value for selector option: limit".to_owned());
    }
    let invalid = || format!("Invalid limit in selector option: {value}");
    if value.starts_with('+') {
        return Err(invalid());
    }
    let limit: i32 = value.parse().map_err(|_| invalid())?;
    if limit < 1 {
        return Err(invalid());
    }
    Ok(())
}

/// Vanilla's `sort=` names: exact lowercase `nearest`, `furthest`, `random` or `arbitrary`.
fn parse_sort(value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Missing value for selector option: sort".to_owned());
    }
    match value {
        "nearest" | "furthest" | "random" | "arbitrary" => Ok(()),
        _ => Err(format!("Invalid sort order in selector option: {value}")),
    }
}

impl Tracker {
    /// Starts tracking at the given game time and wall-clock milliseconds. Clears every
    /// world's data (keeping its spawn stage counter) and advances the track id. Returns
    /// `false` when already tracking, changing nothing.
    pub fn start_tracking(&mut self, game_time: i64, now_millis: u128) -> bool {
        if self.tracking {
            return false;
        }
        self.tracking = true;
        self.start_tick = game_time;
        self.start_millis = now_millis;
        self.track_id += 1;
        for world in self.worlds.values_mut() {
            world.data.clear();
        }
        true
    }

    /// Stops tracking. Returns whether it was tracking.
    pub fn stop_tracking(&mut self) -> bool {
        if !self.tracking {
            return false;
        }
        self.tracking = false;
        true
    }

    /// Restarts tracking (starting it when it was stopped): fresh start time, advanced track
    /// id and cleared world data.
    pub fn restart_tracking(&mut self, game_time: i64, now_millis: u128) {
        self.tracking = false;
        self.start_tracking(game_time, now_millis);
    }

    /// Whether the tracker is running.
    pub fn is_tracking(&self) -> bool {
        self.tracking
    }

    /// Sets whether spawn and removal reasons that only apply to mob cap counting entities
    /// are tracked.
    pub fn set_considers_mobcap(&mut self, value: bool) {
        self.considers_mobcap = value;
    }

    /// The id of the current (or last) tracking session.
    pub fn track_id(&self) -> u32 {
        self.track_id
    }

    /// Counts one spawn stage transition in `dim`.
    pub fn increase_spawn_stage(&mut self, dim: &str) {
        self.worlds
            .entry(dim.to_owned())
            .or_default()
            .spawn_stage_counter += 1;
    }

    /// The spawn stage counter of `dim`; 0 when the dimension was never seen.
    pub fn spawn_stage(&self, dim: &str) -> i64 {
        self.worlds
            .get(dim)
            .map_or(0, |world| world.spawn_stage_counter)
    }

    /// Whether an entity passes the configured global and per-entity-type filters. Filters
    /// are restrictive only when present: the global filter (if any) and every matching
    /// per-entity-type filter must have at least one selector matching.
    pub fn passes_filter(
        &self,
        entity_type: &str,
        pos: Option<[f64; 3]>,
        dimension: &str,
        name: Option<&str>,
    ) -> bool {
        if let Some(passed) = self.filter_passes("global", entity_type, pos, dimension, name)
            && !passed
        {
            return false;
        }
        let normalized = normalize_type(entity_type);
        let mut keys = BTreeSet::new();
        keys.insert(entity_type.to_owned());
        keys.insert(normalized.to_owned());
        keys.insert(format!("minecraft:{normalized}"));
        for key in keys {
            if let Some(passed) = self.filter_passes(&key, entity_type, pos, dimension, name)
                && !passed
            {
                return false;
            }
        }
        true
    }

    /// Evaluates the filter stored under `key`, or `None` when no filter is present.
    fn filter_passes(
        &self,
        key: &str,
        entity_type: &str,
        pos: Option<[f64; 3]>,
        dimension: &str,
        name: Option<&str>,
    ) -> Option<bool> {
        let source = self.filter_sources.get(key);
        if let Some(selectors) = self.parsed_filters.get(key) {
            return Some(selectors.iter().any(|selector| {
                selector.matches(entity_type, pos, dimension, name, source)
            }));
        }
        let raw = self.filters.get(key)?;
        Some(
            raw.iter()
                .filter_map(|text| EntitySelector::parse(text).ok())
                .any(|selector| selector.matches(entity_type, pos, dimension, name, source)),
        )
    }

    /// Records a spawn when tracking, when the spawn reason counts and when the entity
    /// passes the filters. Returns whether the spawn was recorded.
    pub fn record_spawn_checked(
        &mut self,
        dim: &str,
        entity_type: &str,
        reason: SpawnReason,
        pos: Option<[f64; 3]>,
        name: Option<&str>,
    ) -> bool {
        if !self.tracking || !spawn_reason_valid(&reason, self.considers_mobcap) {
            return false;
        }
        if !self.passes_filter(entity_type, pos, dim, name) {
            return false;
        }
        self.worlds
            .entry(dim.to_owned())
            .or_default()
            .data
            .entry(entity_type.to_owned())
            .or_default()
            .update_spawning(reason, pos, Some(dim));
        true
    }

    /// Records a spawn of `entity_type` in `dim`. Ignored while not tracking, when the
    /// reason is not valid for the mob cap setting, or when the entity fails the filters.
    pub fn record_spawn(
        &mut self,
        dim: &str,
        entity_type: &str,
        reason: SpawnReason,
        pos: Option<[f64; 3]>,
    ) {
        self.record_spawn_checked(dim, entity_type, reason, pos, None);
    }

    /// Records a removal of `entity_type` in `dim` with the given lifetime in game ticks.
    /// Ignored while not tracking or when the removal reason is not valid for the mob cap
    /// setting.
    pub fn record_removal(
        &mut self,
        dim: &str,
        entity_type: &str,
        reason: RemovalReason,
        lifetime: i64,
        spawn_pos: Option<[f64; 3]>,
        removal_pos: Option<[f64; 3]>,
    ) {
        if !self.tracking || !removal_reason_valid(&reason, self.considers_mobcap) {
            return;
        }
        self.worlds
            .entry(dim.to_owned())
            .or_default()
            .data
            .entry(entity_type.to_owned())
            .or_default()
            .update_removal(reason, lifetime, Some(dim), spawn_pos, removal_pos);
    }

    /// All entity types with a tracker entry across every dimension, sorted and unique.
    pub fn available_types(&self) -> Vec<String> {
        self.worlds
            .values()
            .flat_map(|world| world.data.keys().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// The one-line HUD summary of an entity type in a dimension, or `None` when the
    /// dimension has no tracker world yet.
    pub fn hud_line(&self, dim: &str, entity_type: &str) -> Option<Message> {
        let world = self.worlds.get(dim)?;
        let data = world.data.get(entity_type);
        let spawn = data.map_or(0, |data| data.spawning_count());
        let removal = data.map_or(0, |data| data.removal_count());
        let compressed = match data {
            Some(data) => data.compressed_lifetime(false),
            None => "N/A".to_owned(),
        };
        Some(c([
            styled("g", entity_type),
            styled("g", ": "),
            styled("e", spawn.to_string()),
            styled("g", "/"),
            styled("r", removal.to_string()),
            styled("w", format!("  {compressed}")),
        ]))
    }

    /// Runs `/lifetime`; `args` is the text after `lifetime` (empty or starting with a space).
    pub fn command(&mut self, args: &str, ctx: &Ctx) -> Vec<Message> {
        self.command_with_source(args, ctx, None)
    }

    /// Like [`Self::command`], with the source position and dimension of the command's
    /// executor. Filter selectors become anchored at `source`; `None` removes any stored
    /// source for the filter being set.
    pub fn command_with_source(
        &mut self,
        args: &str,
        ctx: &Ctx,
        source: Option<FilterSource>,
    ) -> Vec<Message> {
        let tokens: Vec<&str> = args.split_whitespace().collect();
        let Some(first) = tokens.first().copied() else {
            return help_lines();
        };
        if first.eq_ignore_ascii_case("help") {
            return help_lines();
        }
        if first.eq_ignore_ascii_case("tracking") {
            return self.command_tracking(&tokens[1..], ctx);
        }
        if first.eq_ignore_ascii_case("filter") {
            return self.command_filter(&tokens[1..], source.as_ref());
        }
        self.command_entity(&tokens, ctx)
    }

    fn command_tracking(&mut self, args: &[&str], ctx: &Ctx) -> Vec<Message> {
        match args {
            [] => self.report_or_not_started(ctx, false),
            [arg] if arg.eq_ignore_ascii_case("realtime") => self.report_or_not_started(ctx, true),
            [arg] if arg.eq_ignore_ascii_case("start") => {
                if self.start_tracking(ctx.game_time, ctx.now_millis) {
                    vec![c([styled("l", "Lifetime Tracker started")])]
                } else {
                    vec![c([styled("r", "Lifetime Tracker is already running")])]
                }
            }
            [arg] if arg.eq_ignore_ascii_case("stop") => {
                if self.stop_tracking() {
                    let mut out = self.report_all(ctx, false);
                    out.push(blank_line());
                    out.push(c([styled("l", "Lifetime Tracker stopped")]));
                    out
                } else {
                    vec![
                        blank_line(),
                        c([styled("r", "Lifetime Tracker has not started")]),
                    ]
                }
            }
            [arg] if arg.eq_ignore_ascii_case("restart") => {
                let was_tracking = self.tracking;
                let mut out = Vec::new();
                if was_tracking {
                    out.extend(self.report_all(ctx, false));
                    out.push(blank_line());
                }
                self.restart_tracking(ctx.game_time, ctx.now_millis);
                out.push(c([styled("l", "Lifetime Tracker restarted")]));
                out
            }
            _ => vec![c([styled("r", "Incorrect argument for command")])],
        }
    }

    fn command_filter(&mut self, args: &[&str], source: Option<&FilterSource>) -> Vec<Message> {
        let Some(target_raw) = args.first().copied() else {
            return self.filter_list_lines();
        };
        let is_global = target_raw.eq_ignore_ascii_case("global");
        let key = if is_global {
            "global".to_owned()
        } else {
            target_raw.to_owned()
        };
        let display = filter_display(&key);
        let action = args.get(1).map(|action| action.to_ascii_lowercase());
        match action.as_deref() {
            None => {
                let value = match self.filters.get(&key) {
                    Some(selectors) if !selectors.is_empty() => selectors.join(", "),
                    _ => "None".to_owned(),
                };
                let text = format!("Entity filter of {display} is ");
                vec![c([styled("g", text), styled("w", value)])]
            }
            Some("set") => {
                let selectors: Vec<String> = group_selector_args(&args[2..])
                    .into_iter()
                    .take(16)
                    .collect();
                if selectors.is_empty() {
                    let text = "You need to specify at least one selector";
                    vec![c([styled("r", text)])]
                } else {
                    let mut parsed = Vec::with_capacity(selectors.len());
                    for selector in &selectors {
                        match EntitySelector::parse(selector) {
                            Ok(parsed_selector) => parsed.push(parsed_selector),
                            Err(_) => {
                                let text = format!("Invalid entity selector: {selector}");
                                return vec![c([styled("r", text)])];
                            }
                        }
                    }
                    let joined = selectors.join(", ");
                    self.filters.insert(key.clone(), selectors);
                    self.parsed_filters.insert(key.clone(), parsed);
                    if let Some(source) = source {
                        self.filter_sources.insert(key, (*source).clone());
                    } else {
                        self.filter_sources.remove(&key);
                    }
                    let text = format!("Entity filter of {display} is set to ");
                    vec![c([styled("g", text), styled("w", joined)])]
                }
            }
            Some("clear") => {
                self.filters.remove(&key);
                self.parsed_filters.remove(&key);
                self.filter_sources.remove(&key);
                let text = format!("Entity filter of {display} removed");
                vec![c([styled("g", text)])]
            }
            Some(_) => vec![c([styled("r", "Incorrect argument for command")])],
        }
    }

    fn command_entity(&mut self, tokens: &[&str], ctx: &Ctx) -> Vec<Message> {
        if !self.tracking {
            return vec![c([styled("r", "Lifetime Tracker has not started")])];
        }
        if tokens.len() > 3 {
            return vec![c([styled("r", "Incorrect argument for command")])];
        }
        let entity_type = tokens[0];
        if !self.is_known_type(entity_type) {
            let text = format!("Unknown entity type \"{entity_type}\"");
            return vec![c([styled("r", text)])];
        }
        let mut detail = DetailMode::All;
        if let Some(detail_arg) = tokens.get(1).copied() {
            if detail_arg.eq_ignore_ascii_case("lifetime") {
                detail = DetailMode::Lifetime;
            } else if detail_arg.eq_ignore_ascii_case("removal") {
                detail = DetailMode::Removal;
            } else if detail_arg.eq_ignore_ascii_case("spawning") {
                detail = DetailMode::Spawning;
            } else {
                let text = format!("Invalid statistic detail \"{detail_arg}\"");
                return vec![c([styled("r", text)])];
            }
        }
        let mut realtime = false;
        if let Some(realtime_arg) = tokens.get(2).copied() {
            if realtime_arg.eq_ignore_ascii_case("realtime") {
                realtime = true;
            } else {
                return vec![c([styled("r", "Incorrect argument for command")])];
            }
        }
        self.report_specific(entity_type, detail, realtime, ctx)
    }

    fn report_or_not_started(&self, ctx: &Ctx, realtime: bool) -> Vec<Message> {
        if self.tracking {
            self.report_all(ctx, realtime)
        } else {
            vec![c([styled("r", "Lifetime Tracker has not started")])]
        }
    }

    fn filter_list_lines(&self) -> Vec<Message> {
        if self.filters.is_empty() {
            return vec![c([styled("g", "There are 0 activated filters")])];
        }
        let count = self.filters.len();
        let text = format!("There are {count} activated filters");
        let mut out = vec![c([styled("g", text)])];
        for (key, selectors) in &self.filters {
            let display = filter_display(key);
            let text = format!("Entity filter of {display} is ");
            let selectors = selectors.join(", ");
            out.push(c([styled("g", text), styled("w", selectors)]));
        }
        out
    }

    fn is_known_type(&self, entity_type: &str) -> bool {
        self.worlds
            .values()
            .any(|world| world.data.contains_key(entity_type))
    }

    fn tracked_ticks(&self, ctx: &Ctx, realtime: bool) -> i64 {
        let raw: u128 = if realtime {
            ctx.now_millis.saturating_sub(self.start_millis) / 50
        } else {
            ctx.game_time.saturating_sub(self.start_tick).max(0) as u128
        };
        raw.clamp(1, i64::MAX as u128) as i64
    }

    fn tracked_header(&self, ctx: &Ctx, realtime: bool) -> Message {
        let ticks = self.tracked_ticks(ctx, realtime);
        let mins = ticks as f64 / 1200.0;
        let label = if realtime { "real time" } else { "in game" };
        c([
            styled("w", " \n"),
            styled("g", "----------- Lifetime Tracker -----------\n"),
            styled("w", format!("Tracked {mins:.2} min ({label})")),
        ])
    }

    fn report_all(&self, ctx: &Ctx, realtime: bool) -> Vec<Message> {
        let mut out = vec![self.tracked_header(ctx, realtime)];
        let worlds: Vec<(&String, &WorldTracker)> = self
            .worlds
            .iter()
            .filter(|(_, world)| world.data.values().any(has_data))
            .collect();
        if worlds.is_empty() {
            out.push(c([styled("g", "No result yet")]));
            return out;
        }
        for (dim, world) in worlds {
            out.push(space_line());
            out.push(dimension_header(dim));
            let mut entries: Vec<(&String, &BasicTrackedData)> = world.data.iter().collect();
            entries.sort_by(|a, b| {
                b.1.spawning_count()
                    .cmp(&a.1.spawning_count())
                    .then_with(|| a.0.cmp(b.0))
            });
            for (entity_type, data) in entries {
                let spawn = data.spawning_count();
                let removal = data.removal_count();
                let compressed = data.compressed_lifetime(true);
                out.push(c([
                    styled("g", "- ["),
                    styled("w", entity_type),
                    styled("g", "] "),
                    styled("e", "S"),
                    styled("g", "/"),
                    styled("r", "R"),
                    styled("g", ": "),
                    styled("e", spawn.to_string()),
                    styled("g", "/"),
                    styled("r", removal.to_string()),
                    styled("g", ", "),
                    styled("q", "L"),
                    styled("g", ": "),
                    styled("q", compressed),
                ]));
            }
        }
        out
    }

    fn report_specific(
        &self,
        entity_type: &str,
        detail: DetailMode,
        realtime: bool,
        ctx: &Ctx,
    ) -> Vec<Message> {
        let ticks = self.tracked_ticks(ctx, realtime);
        let mut out = vec![self.tracked_header(ctx, realtime)];
        out.push(c([
            styled("w", "Lifetime result for "),
            styled("g", entity_type),
        ]));
        let mut any = false;
        for (dim, world) in &self.worlds {
            let Some(data) = world.data.get(entity_type) else {
                continue;
            };
            if !has_data(data) {
                continue;
            }
            any = true;
            out.push(space_line());
            out.push(dimension_header(dim));
            let show_spawning = matches!(detail, DetailMode::All | DetailMode::Spawning);
            let show_removal = matches!(detail, DetailMode::All | DetailMode::Removal);
            let show_lifetime = matches!(detail, DetailMode::All | DetailMode::Lifetime);
            if show_spawning {
                out.push(data.spawning_count_line(ticks));
            }
            if show_removal {
                out.push(data.removal_count_line(ticks));
            }
            if show_lifetime {
                out.push(c([styled("w", "Lifetime Overview")]));
                out.push(c([styled("g", LIFETIME_OVERVIEW_DESC)]));
                out.extend(data.lifetime.result_lines("  "));
            }
            if show_spawning {
                out.push(c([styled("w", "Reasons for spawning")]));
                let lines = data.spawning_reason_lines(ticks);
                if lines.is_empty() {
                    out.push(c([styled("w", "  N/A")]));
                } else {
                    out.extend(lines);
                }
            }
            if show_removal {
                out.push(c([styled("w", "Reasons for removal")]));
                let lines = data.removal_reason_lines(ticks);
                if lines.is_empty() {
                    out.push(c([styled("w", "  N/A")]));
                } else {
                    out.extend(lines);
                }
            }
        }
        if !any {
            out.push(c([styled("g", "No result yet")]));
        }
        out
    }
}

/// Which statistics a specific entity query shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetailMode {
    All,
    Lifetime,
    Removal,
    Spawning,
}

/// A Carpet "style text" field, `<style> <text>`. The separating space is always included so
/// leading and trailing spaces in `text` reach the message untouched.
fn styled(style: &str, text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    format!("{style} {text}")
}

/// A blank chat line (empty text).
fn blank_line() -> Message {
    c([styled("w", "")])
}

/// A chat line holding one space, used as the gap before a dimension section.
fn space_line() -> Message {
    c([styled("w", " ")])
}

/// Whether a tracked entity type has any recorded data.
fn has_data(data: &BasicTrackedData) -> bool {
    data.has_spawning() || data.has_removal() || data.lifetime.is_valid()
}

/// One reason line: `"  <Reason>: <count>, (<rate>/h) <pct>%"`.
fn reason_line(reason: &str, count: u64, total: u64, ticks: i64) -> Message {
    let pct = if total == 0 {
        0.0
    } else {
        100.0 * count as f64 / total as f64
    };
    let rate = rate_per_hour_text(count as i64, ticks);
    c([
        styled("w", format!("  {reason}")),
        styled("g", ": "),
        styled("e", rate),
        styled("g", " "),
        styled("y", format!("{pct:.1}%")),
    ])
}

/// The human-readable dimension name shown before the dimension key.
fn dimension_display(dim: &str) -> String {
    match dim {
        "minecraft:overworld" => "Overworld".to_owned(),
        "minecraft:the_nether" => "The Nether".to_owned(),
        "minecraft:the_end" => "The End".to_owned(),
        other => other.to_owned(),
    }
}

/// `Overworld  (minecraft:overworld)`.
fn dimension_header(dim: &str) -> Message {
    c([
        styled("w", dimension_display(dim)),
        styled("g", format!("  ({dim})")),
    ])
}

/// The displayed name of a filter key: `Global` for `global`, the entity type otherwise.
fn filter_display(key: &str) -> String {
    if key == "global" {
        "Global".to_owned()
    } else {
        key.to_owned()
    }
}

/// Re-joins whitespace-split command words into selector strings so spaces around commas
/// and `=` inside `[...]` (and inside quoted `name` values) stay part of one selector.
fn group_selector_args(args: &[&str]) -> Vec<String> {
    let mut selectors = Vec::new();
    let mut current = String::new();
    let mut depth: i32 = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for token in args {
        if !current.is_empty() {
            current.push(' ');
        }
        for ch in token.chars() {
            current.push(ch);
            if let Some(q) = quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == q {
                    quote = None;
                }
                continue;
            }
            match ch {
                '"' | '\'' => quote = Some(ch),
                '[' => depth += 1,
                ']' => depth = (depth - 1).max(0),
                _ => {}
            }
        }
        if depth == 0 && quote.is_none() {
            selectors.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        selectors.push(current);
    }
    selectors
}

/// The `/lifetime` help lines.
fn help_lines() -> Vec<Message> {
    vec![
        c([styled("w", "Lifetime Tracker")]),
        c([styled("g", HELP_SUMMARY)]),
        c([styled("g", DOC_LINE)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messenger::color;

    fn ctx(game_time: i64, now_millis: u128) -> Ctx {
        Ctx {
            game_time,
            now_millis,
            console: false,
        }
    }

    fn plains(messages: &[Message]) -> Vec<String> {
        messages.iter().map(Message::plain).collect()
    }

    fn source(position: [f64; 3]) -> FilterSource {
        FilterSource {
            dimension: "minecraft:overworld".to_owned(),
            position,
        }
    }

    fn creeper_tracker() -> Tracker {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            Some([0.0, 64.0, 0.0]),
        );
        tr.record_spawn(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Spawner,
            Some([10.0, 64.0, 0.0]),
        );
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::Death(None),
            100,
            Some([0.0, 64.0, 0.0]),
            Some([1.0, 64.0, 0.0]),
        );
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::DespawnImmediately,
            300,
            Some([10.0, 64.0, 0.0]),
            Some([11.0, 64.0, 0.0]),
        );
        tr
    }

    #[test]
    fn spawn_reason_texts() {
        let cases = [
            (SpawnReason::BlockDrop, "Block drop"),
            (SpawnReason::Breeding, "Breeding"),
            (SpawnReason::Command, "/summon command"),
            (SpawnReason::Container, "Dropped from container"),
            (SpawnReason::Dispensed, "Dispensed by block"),
            (SpawnReason::Item, "Spawned by item"),
            (SpawnReason::Jockey, "Jockey"),
            (SpawnReason::JockeyMount, "Jockey mount"),
            (SpawnReason::Natural, "Natural spawning"),
            (SpawnReason::PlaceBlock, "Placed down a block"),
            (SpawnReason::PlayerLogin, "Player login"),
            (SpawnReason::PortalPigman, "Nether portal pigman spawning"),
            (SpawnReason::Raid, "Spawned in raid as raider"),
            (SpawnReason::Slime, "Slime division"),
            (SpawnReason::Spawner, "Spawned by spawner"),
            (SpawnReason::Summon, "Be summoned by entity or block"),
            (SpawnReason::VehicleDismounting, "Dismounts from a vehicle"),
            (SpawnReason::ZombieReinforce, "Zombie Reinforce"),
            (SpawnReason::MobDrop("cow".to_owned()), "Dropped by cow"),
            (
                SpawnReason::MobThrow("skeleton".to_owned()),
                "Thrown by skeleton",
            ),
            (
                SpawnReason::MobConversion("zombie".to_owned()),
                "Converted from zombie",
            ),
            (
                SpawnReason::StatusEffect("regeneration".to_owned()),
                "Status effect (regeneration)",
            ),
            (
                SpawnReason::TransDimension(Some("minecraft:overworld".to_owned())),
                "Trans-dimension from minecraft:overworld",
            ),
            (SpawnReason::TransDimension(None), "Trans-dimension"),
        ];
        for (reason, expected) in cases {
            assert_eq!(reason.text(), expected, "{reason:?}");
        }
    }

    #[test]
    fn removal_reason_texts() {
        let cases = [
            (RemovalReason::DespawnRandomly, "Randomly despawn"),
            (RemovalReason::DespawnImmediately, "Immediately despawn"),
            (RemovalReason::DespawnDifficulty, "Despawn for difficulty"),
            (RemovalReason::DespawnTimeout, "Despawn for timeout"),
            (RemovalReason::Exploded, "Self-exploded"),
            (RemovalReason::Hopper, "Collected by hopper"),
            (RemovalReason::Merge, "Entity merging"),
            (RemovalReason::Other, "Other"),
            (RemovalReason::Persistent, "Becomes persistent"),
            (RemovalReason::PickupBlock, "Picked up a block"),
            (RemovalReason::PlayerLogout, "Player logout"),
            (RemovalReason::VehicleMounting, "Rides on a vehicle"),
            (RemovalReason::Void, "Entering void"),
            (
                RemovalReason::MobPickup("fox".to_owned()),
                "Picked up by fox",
            ),
            (
                RemovalReason::MobConversion("villager".to_owned()),
                "Converted to villager",
            ),
            (RemovalReason::Death(None), "Death"),
            (
                RemovalReason::Death(Some("inFire".to_owned())),
                "Death damage source: inFire",
            ),
            (
                RemovalReason::TransDimension(Some("minecraft:the_nether".to_owned())),
                "Trans-dimension to minecraft:the_nether",
            ),
            (RemovalReason::TransDimension(None), "Trans-dimension"),
        ];
        for (reason, expected) in cases {
            assert_eq!(reason.text(), expected, "{reason:?}");
        }
    }

    #[test]
    fn lifetime_statistic_tracks_min_max_average() {
        let mut stat = LifeTimeStatistic::default();
        assert!(!stat.is_valid());
        assert_eq!(stat.average(), None);
        stat.update(
            30,
            Some("minecraft:overworld"),
            Some([1.0, 2.0, 3.0]),
            Some([4.0, 5.0, 6.0]),
        );
        stat.update(10, Some("minecraft:the_nether"), None, None);
        stat.update(20, None, Some([7.0, 8.0, 9.0]), None);
        assert!(stat.is_valid());
        assert_eq!(stat.count, 3);
        assert_eq!(stat.time_sum, 60);
        assert_eq!(stat.average(), Some(20.0));
        let min = stat.min.as_ref().unwrap();
        assert_eq!(min.time, 10);
        assert_eq!(min.dimension.as_deref(), Some("minecraft:the_nether"));
        assert_eq!(min.spawn_pos, None);
        assert_eq!(min.removal_pos, None);
        let max = stat.max.as_ref().unwrap();
        assert_eq!(max.time, 30);
        assert_eq!(max.dimension.as_deref(), Some("minecraft:overworld"));
        assert_eq!(max.spawn_pos, Some([1.0, 2.0, 3.0]));
        assert_eq!(max.removal_pos, Some([4.0, 5.0, 6.0]));
    }

    #[test]
    fn lifetime_statistic_min_max_keep_first_on_ties() {
        let mut stat = LifeTimeStatistic::default();
        stat.update(5, Some("first"), Some([1.0; 3]), None);
        stat.update(5, Some("second"), Some([2.0; 3]), None);
        let min = stat.min.as_ref().unwrap();
        let max = stat.max.as_ref().unwrap();
        assert_eq!(min.dimension.as_deref(), Some("first"));
        assert_eq!(max.dimension.as_deref(), Some("first"));
        assert_eq!(stat.average(), Some(5.0));
    }

    #[test]
    fn lifetime_statistic_compressed_valid_and_invalid() {
        let empty = LifeTimeStatistic::default();
        assert_eq!(empty.compressed(false), "N/A");
        assert_eq!(empty.compressed(true), "N/A");
        let mut stat = LifeTimeStatistic::default();
        stat.update(10, None, None, None);
        stat.update(30, None, None, None);
        assert_eq!(stat.compressed(false), "10/30/20.00");
        assert_eq!(stat.compressed(true), "10/30/20.00 (gt)");
    }

    #[test]
    fn lifetime_statistic_result_lines_valid_and_invalid() {
        let empty = LifeTimeStatistic::default();
        assert_eq!(plains(&empty.result_lines("  ")), vec!["  N/A"]);
        assert_eq!(plains(&empty.result_lines("")), vec!["N/A"]);

        let mut stat = LifeTimeStatistic::default();
        stat.update(10, None, None, None);
        stat.update(30, None, None, None);
        stat.update(20, None, None, None);
        let lines = stat.result_lines("  ");
        assert_eq!(
            plains(&lines),
            vec![
                "  Minimum lifetime: 10 gt",
                "  Maximum lifetime: 30 gt",
                "  Average lifetime: 20.0000 gt",
            ]
        );
        assert_eq!(lines[0].0[1].text, "Minimum lifetime");
        assert_eq!(lines[0].0[1].style.color, Some(color::DARK_AQUA));
        assert_eq!(lines[0].0[3].text, "10 gt");
        assert_eq!(lines[0].0[3].style.color, Some(color::DARK_AQUA));
        assert_eq!(
            plains(&stat.result_lines("")),
            vec![
                "Minimum lifetime: 10 gt",
                "Maximum lifetime: 30 gt",
                "Average lifetime: 20.0000 gt",
            ]
        );
    }

    #[test]
    fn spawning_statistic_updates_last_sample() {
        let mut stat = SpawningStatistic::default();
        assert_eq!(stat.count, 0);
        assert_eq!(stat.last_pos, None);
        assert_eq!(stat.last_dimension, None);
        stat.update(Some([1.0, 2.0, 3.0]), Some("minecraft:overworld"));
        assert_eq!(stat.count, 1);
        assert_eq!(stat.last_pos, Some([1.0, 2.0, 3.0]));
        assert_eq!(stat.last_dimension.as_deref(), Some("minecraft:overworld"));
        stat.update(None, Some("minecraft:the_nether"));
        assert_eq!(stat.count, 2);
        assert_eq!(stat.last_pos, None);
        assert_eq!(stat.last_dimension.as_deref(), Some("minecraft:the_nether"));
    }

    #[test]
    fn basic_tracked_data_default_is_invalid() {
        let data = BasicTrackedData::default();
        assert_eq!(data.spawning_count(), 0);
        assert_eq!(data.removal_count(), 0);
        assert!(!data.has_spawning());
        assert!(!data.has_removal());
        assert!(!data.lifetime.is_valid());
        assert_eq!(data.compressed_lifetime(false), "N/A");
        assert_eq!(data.compressed_lifetime(true), "N/A");
        assert!(data.spawning_reason_lines(1200).is_empty());
        assert!(data.removal_reason_lines(1200).is_empty());
        assert_eq!(
            data.spawning_count_line(1200).plain(),
            "Spawn Count: 0, (0.0/h)"
        );
        assert_eq!(
            data.removal_count_line(1200).plain(),
            "Removal Count: 0, (0.0/h)"
        );
    }

    #[test]
    fn basic_tracked_data_spawning_reasons_and_lines() {
        let mut data = BasicTrackedData::default();
        data.update_spawning(
            SpawnReason::Natural,
            Some([0.0, 64.0, 0.0]),
            Some("minecraft:overworld"),
        );
        data.update_spawning(SpawnReason::Natural, None, Some("minecraft:overworld"));
        data.update_spawning(
            SpawnReason::Spawner,
            Some([10.0, 64.0, 0.0]),
            Some("minecraft:overworld"),
        );
        assert_eq!(data.spawning_count(), 3);
        assert_eq!(data.removal_count(), 0);
        assert!(data.has_spawning());
        assert!(!data.has_removal());
        assert_eq!(
            data.spawning_count_line(1200).plain(),
            "Spawn Count: 3, (180.0/h)"
        );
        let natural = data.spawning_reasons.get(&SpawnReason::Natural).unwrap();
        assert_eq!(natural.count, 2);
        assert_eq!(natural.last_pos, None);
        assert_eq!(
            natural.last_dimension.as_deref(),
            Some("minecraft:overworld")
        );
        assert_eq!(
            plains(&data.spawning_reason_lines(1200)),
            vec![
                "  Natural spawning: 2, (120.0/h) 66.7%",
                "  Spawned by spawner: 1, (60.0/h) 33.3%",
            ]
        );
    }

    #[test]
    fn basic_tracked_data_spawning_reason_ties_keep_enum_order() {
        let mut data = BasicTrackedData::default();
        data.update_spawning(SpawnReason::Breeding, None, None);
        data.update_spawning(SpawnReason::BlockDrop, None, None);
        assert_eq!(
            plains(&data.spawning_reason_lines(1200)),
            vec![
                "  Block drop: 1, (60.0/h) 50.0%",
                "  Breeding: 1, (60.0/h) 50.0%",
            ]
        );
    }

    #[test]
    fn basic_tracked_data_removal_reasons_with_lifetime_lines() {
        let mut data = BasicTrackedData::default();
        data.update_removal(
            RemovalReason::Death(Some("inFire".to_owned())),
            100,
            Some("minecraft:overworld"),
            Some([0.0; 3]),
            Some([1.0, 2.0, 3.0]),
        );
        data.update_removal(
            RemovalReason::Death(Some("inFire".to_owned())),
            300,
            Some("minecraft:overworld"),
            Some([0.0; 3]),
            Some([4.0, 5.0, 6.0]),
        );
        data.update_removal(
            RemovalReason::DespawnRandomly,
            200,
            Some("minecraft:overworld"),
            None,
            None,
        );
        assert_eq!(data.removal_count(), 3);
        assert_eq!(data.spawning_count(), 0);
        assert!(!data.has_spawning());
        assert!(data.has_removal());
        assert_eq!(data.lifetime.count, 3);
        assert_eq!(data.lifetime.time_sum, 600);
        assert_eq!(data.compressed_lifetime(false), "100/300/200.00");
        assert_eq!(data.compressed_lifetime(true), "100/300/200.00 (gt)");
        assert_eq!(
            data.removal_count_line(1200).plain(),
            "Removal Count: 3, (180.0/h)"
        );
        assert_eq!(
            plains(&data.removal_reason_lines(1200)),
            vec![
                "  Death damage source: inFire: 2, (120.0/h) 66.7%",
                "    Minimum lifetime: 100 gt",
                "    Maximum lifetime: 300 gt",
                "    Average lifetime: 200.0000 gt",
                "  Randomly despawn: 1, (60.0/h) 33.3%",
                "    Minimum lifetime: 200 gt",
                "    Maximum lifetime: 200 gt",
                "    Average lifetime: 200.0000 gt",
            ]
        );
    }

    #[test]
    fn basic_tracked_data_removal_reason_ties_keep_enum_order() {
        let mut data = BasicTrackedData::default();
        data.update_removal(RemovalReason::Other, 10, None, None, None);
        data.update_removal(RemovalReason::Merge, 20, None, None, None);
        let lines = plains(&data.removal_reason_lines(1200));
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0], "  Entity merging: 1, (60.0/h) 50.0%");
        assert_eq!(lines[1], "    Minimum lifetime: 20 gt");
        assert_eq!(lines[4], "  Other: 1, (60.0/h) 50.0%");
        assert_eq!(lines[5], "    Minimum lifetime: 10 gt");
    }

    #[test]
    fn basic_tracked_data_zero_total_percent_is_zero() {
        let mut data = BasicTrackedData::default();
        data.spawning_reasons
            .insert(SpawnReason::Natural, SpawningStatistic::default());
        data.removal_reasons
            .insert(RemovalReason::Other, LifeTimeStatistic::default());
        assert_eq!(
            plains(&data.spawning_reason_lines(1200)),
            vec!["  Natural spawning: 0, (0.0/h) 0.0%"]
        );
        assert_eq!(
            plains(&data.removal_reason_lines(1200)),
            vec!["  Other: 0, (0.0/h) 0.0%", "    N/A"]
        );
    }

    #[test]
    fn rate_per_hour_text_formats_amount_and_rate() {
        assert_eq!(rate_per_hour_text(10, 72000), "10, (10.0/h)");
        assert_eq!(rate_per_hour_text(1, 1200), "1, (60.0/h)");
        assert_eq!(rate_per_hour_text(7, 2400), "7, (210.0/h)");
        assert_eq!(rate_per_hour_text(3, 1300), "3, (166.2/h)");
    }

    #[test]
    fn rate_per_hour_text_clamps_ticks_to_at_least_one() {
        assert_eq!(rate_per_hour_text(5, 0), "5, (360000.0/h)");
        assert_eq!(rate_per_hour_text(5, -100), "5, (360000.0/h)");
    }

    #[test]
    fn tracker_start_stop_and_data_clearing() {
        let mut tr = Tracker::default();
        assert!(!tr.is_tracking());
        assert_eq!(tr.track_id(), 0);
        assert!(tr.start_tracking(100, 5_000));
        assert!(tr.is_tracking());
        assert_eq!(tr.track_id(), 1);
        assert_eq!(tr.start_tick, 100);
        assert_eq!(tr.start_millis, 5_000);

        // Starting while already tracking changes nothing.
        assert!(!tr.start_tracking(200, 6_000));
        assert_eq!(tr.track_id(), 1);
        assert_eq!(tr.start_tick, 100);
        assert_eq!(tr.start_millis, 5_000);

        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        assert_eq!(tr.available_types(), vec!["creeper".to_owned()]);
        assert!(tr.stop_tracking());
        assert!(!tr.is_tracking());
        assert!(!tr.stop_tracking());

        // Records while stopped are ignored.
        tr.record_spawn("minecraft:overworld", "zombie", SpawnReason::Natural, None);
        assert_eq!(tr.available_types(), vec!["creeper".to_owned()]);

        // Starting again clears the gathered data and advances the track id.
        assert!(tr.start_tracking(300, 7_000));
        assert_eq!(tr.track_id(), 2);
        assert_eq!(tr.start_tick, 300);
        assert_eq!(tr.start_millis, 7_000);
        assert!(tr.available_types().is_empty());
        assert!(tr.worlds["minecraft:overworld"].data.is_empty());
    }

    #[test]
    fn tracker_records_ignored_when_not_tracking() {
        let mut tr = Tracker::default();
        tr.record_spawn(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            Some([1.0, 2.0, 3.0]),
        );
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::Death(None),
            20,
            Some([1.0, 2.0, 3.0]),
            Some([4.0, 5.0, 6.0]),
        );
        assert!(tr.worlds.is_empty());
        assert!(tr.available_types().is_empty());
        assert!(tr.hud_line("minecraft:overworld", "creeper").is_none());
    }

    #[test]
    fn tracker_records_spawn_and_removal_statistics() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(100, 5_000));
        tr.record_spawn(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            Some([1.0, 64.0, 2.0]),
        );
        tr.record_spawn(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            Some([3.0, 64.0, 4.0]),
        );
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::DespawnImmediately,
            40,
            Some([3.0, 64.0, 4.0]),
            Some([5.0, 64.0, 6.0]),
        );
        let world = tr.worlds.get("minecraft:overworld").unwrap();
        let data = world.data.get("creeper").unwrap();
        assert_eq!(data.spawning_count(), 2);
        assert_eq!(data.removal_count(), 1);
        let spawning = data.spawning_reasons.get(&SpawnReason::Natural).unwrap();
        assert_eq!(spawning.count, 2);
        assert_eq!(spawning.last_pos, Some([3.0, 64.0, 4.0]));
        assert_eq!(
            spawning.last_dimension.as_deref(),
            Some("minecraft:overworld")
        );
        assert_eq!(data.lifetime.count, 1);
        assert_eq!(data.lifetime.time_sum, 40);
        let min = data.lifetime.min.as_ref().unwrap();
        assert_eq!(min.time, 40);
        assert_eq!(min.dimension.as_deref(), Some("minecraft:overworld"));
        assert_eq!(min.spawn_pos, Some([3.0, 64.0, 4.0]));
        assert_eq!(min.removal_pos, Some([5.0, 64.0, 6.0]));
        let removal = data
            .removal_reasons
            .get(&RemovalReason::DespawnImmediately)
            .unwrap();
        assert_eq!(removal.count, 1);
        assert_eq!(removal.min.as_ref().unwrap().time, 40);
    }

    #[test]
    fn tracker_restart_tracking_keeps_spawn_stage_counter() {
        let mut tr = Tracker::default();
        tr.increase_spawn_stage("minecraft:overworld");
        tr.increase_spawn_stage("minecraft:overworld");
        assert!(tr.start_tracking(10, 100));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        assert_eq!(tr.track_id(), 1);

        tr.restart_tracking(20, 200);
        assert!(tr.is_tracking());
        assert_eq!(tr.track_id(), 2);
        assert_eq!(tr.start_tick, 20);
        assert_eq!(tr.start_millis, 200);
        assert!(tr.available_types().is_empty());
        assert_eq!(tr.spawn_stage("minecraft:overworld"), 2);

        // Restarting while stopped starts tracking too.
        assert!(tr.stop_tracking());
        tr.restart_tracking(30, 300);
        assert!(tr.is_tracking());
        assert_eq!(tr.track_id(), 3);
        assert_eq!(tr.start_tick, 30);
        assert_eq!(tr.start_millis, 300);
        assert_eq!(tr.spawn_stage("minecraft:overworld"), 2);
    }

    #[test]
    fn tracker_spawn_stage_counter_per_dimension() {
        let mut tr = Tracker::default();
        assert_eq!(tr.spawn_stage("minecraft:overworld"), 0);
        tr.increase_spawn_stage("minecraft:overworld");
        tr.increase_spawn_stage("minecraft:overworld");
        tr.increase_spawn_stage("minecraft:the_nether");
        assert_eq!(tr.spawn_stage("minecraft:overworld"), 2);
        assert_eq!(tr.spawn_stage("minecraft:the_nether"), 1);
        assert_eq!(tr.spawn_stage("minecraft:the_end"), 0);
    }

    #[test]
    fn tracker_available_types_sorted_unique() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "zombie", SpawnReason::Natural, None);
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        tr.record_spawn(
            "minecraft:the_nether",
            "creeper",
            SpawnReason::Natural,
            None,
        );
        tr.record_spawn(
            "minecraft:the_nether",
            "arrow",
            SpawnReason::Dispensed,
            None,
        );
        assert_eq!(
            tr.available_types(),
            vec![
                "arrow".to_owned(),
                "creeper".to_owned(),
                "zombie".to_owned()
            ]
        );
    }

    #[test]
    fn tracker_hud_line() {
        let mut tr = Tracker::default();
        assert!(tr.hud_line("minecraft:overworld", "creeper").is_none());
        tr.increase_spawn_stage("minecraft:overworld");
        let line = tr.hud_line("minecraft:overworld", "creeper").unwrap();
        assert_eq!(line.plain(), "creeper: 0/0  N/A");

        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Spawner, None);
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::DespawnImmediately,
            100,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::Death(None),
            50,
            None,
            None,
        );
        let line = tr.hud_line("minecraft:overworld", "creeper").unwrap();
        assert_eq!(line.plain(), "creeper: 2/2  50/100/75.00");
        let other = tr.hud_line("minecraft:overworld", "zombie").unwrap();
        assert_eq!(other.plain(), "zombie: 0/0  N/A");
        assert!(tr.hud_line("minecraft:the_nether", "creeper").is_none());
    }

    #[test]
    fn command_help_lines() {
        let mut tr = Tracker::default();
        let c = ctx(0, 0);
        let lines = tr.command("", &c);
        assert_eq!(
            plains(&lines),
            vec![
                "Lifetime Tracker",
                "A tracker to track lifetime and spawn / removal reasons from all newly spawned and removed entities",
                "Complete doc: https://carpet.tis.world/docs/commands#lifetime",
            ]
        );
        assert_eq!(tr.command("help", &c), lines);
        assert_eq!(tr.command("  HELP  ", &c), lines);
    }

    #[test]
    fn command_tracking_start_and_already_running() {
        let mut tr = Tracker::default();
        let c = ctx(100, 1_000);
        let out = tr.command("tracking start", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Lifetime Tracker started");
        assert_eq!(out[0].0[0].style.color, Some(color::GREEN));
        assert!(tr.is_tracking());
        assert_eq!(tr.track_id(), 1);
        assert_eq!(tr.start_tick, 100);
        assert_eq!(tr.start_millis, 1_000);

        let out = tr.command("TRACKING START", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Lifetime Tracker is already running");
        assert_eq!(out[0].0[0].style.color, Some(color::RED));
        assert_eq!(tr.track_id(), 1);
    }

    #[test]
    fn command_tracking_not_started_errors() {
        let mut tr = Tracker::default();
        let c = ctx(0, 0);
        for args in ["tracking", "tracking realtime", "creeper", "unknown_thing"] {
            let out = tr.command(args, &c);
            assert_eq!(out.len(), 1, "args: {args}");
            assert_eq!(out[0].plain(), "Lifetime Tracker has not started");
            assert_eq!(out[0].0[0].style.color, Some(color::RED));
        }
        let out = tr.command("tracking stop", &c);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].plain(), "");
        assert_eq!(out[1].plain(), "Lifetime Tracker has not started");
        assert_eq!(out[1].0[0].style.color, Some(color::RED));
    }

    #[test]
    fn command_tracking_all_report_format() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(1_000, 50_000));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::DespawnImmediately,
            100,
            None,
            None,
        );
        tr.record_spawn("minecraft:overworld", "zombie", SpawnReason::Spawner, None);
        tr.record_removal(
            "minecraft:overworld",
            "zombie",
            RemovalReason::Death(None),
            40,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "zombie",
            RemovalReason::Death(None),
            60,
            None,
            None,
        );
        tr.record_spawn("minecraft:the_nether", "piglin", SpawnReason::Natural, None);
        tr.record_spawn(
            "minecraft:the_nether",
            "zombified_piglin",
            SpawnReason::PortalPigman,
            None,
        );
        let out = tr.command("tracking", &ctx(3_400, 0));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 2.00 min (in game)",
                " ",
                "Overworld  (minecraft:overworld)",
                "- [creeper] S/R: 2/1, L: 100/100/100.00 (gt)",
                "- [zombie] S/R: 1/2, L: 40/60/50.00 (gt)",
                " ",
                "The Nether  (minecraft:the_nether)",
                "- [piglin] S/R: 1/0, L: N/A",
                "- [zombified_piglin] S/R: 1/0, L: N/A",
            ]
        );
    }

    #[test]
    fn command_tracking_no_result_yet() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        let out = tr.command("tracking", &ctx(1_200, 0));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 1.00 min (in game)",
                "No result yet",
            ]
        );
        // A world with only a spawn stage counter has no statistics yet.
        tr.increase_spawn_stage("minecraft:overworld");
        let out = tr.command("tracking", &ctx(1_200, 0));
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].plain(), "No result yet");
    }

    #[test]
    fn command_tracking_realtime_versus_in_game() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 10_000));
        let c = ctx(2_400, 10_000 + 30_000);
        let game = tr.command("tracking", &c);
        assert_eq!(
            game[0].plain(),
            " \n----------- Lifetime Tracker -----------\nTracked 2.00 min (in game)"
        );
        let real = tr.command("tracking realtime", &c);
        assert_eq!(
            real[0].plain(),
            " \n----------- Lifetime Tracker -----------\nTracked 0.50 min (real time)"
        );
        // Zero elapsed ticks are clamped to one, which still prints as 0.00 min.
        let zero = tr.command("tracking", &ctx(0, 10_000));
        assert_eq!(
            zero[0].plain(),
            " \n----------- Lifetime Tracker -----------\nTracked 0.00 min (in game)"
        );
    }

    #[test]
    fn command_tracking_stop_reports_and_stops() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        let out = tr.command("tracking stop", &ctx(1_200, 0));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 1.00 min (in game)",
                " ",
                "Overworld  (minecraft:overworld)",
                "- [creeper] S/R: 1/0, L: N/A",
                "",
                "Lifetime Tracker stopped",
            ]
        );
        assert_eq!(out[5].0[0].style.color, Some(color::GREEN));
        assert!(!tr.is_tracking());

        // The data stays after stopping, but the tracker reports it is not running.
        assert_eq!(tr.available_types(), vec!["creeper".to_owned()]);
        let out = tr.command("tracking", &ctx(1_200, 0));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Lifetime Tracker has not started");

        let out = tr.command("tracking stop", &ctx(1_200, 0));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].plain(), "");
        assert_eq!(out[1].plain(), "Lifetime Tracker has not started");
    }

    #[test]
    fn command_tracking_restart_reports_and_restarts() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        let out = tr.command("tracking restart", &ctx(1_200, 50_000));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 1.00 min (in game)",
                " ",
                "Overworld  (minecraft:overworld)",
                "- [creeper] S/R: 1/0, L: N/A",
                "",
                "Lifetime Tracker restarted",
            ]
        );
        assert_eq!(out[5].0[0].style.color, Some(color::GREEN));
        assert!(tr.is_tracking());
        assert_eq!(tr.track_id(), 2);
        assert_eq!(tr.start_tick, 1_200);
        assert_eq!(tr.start_millis, 50_000);
        assert!(tr.available_types().is_empty());
        let out = tr.command("tracking", &ctx(1_200, 50_000));
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].plain(), "No result yet");
    }

    #[test]
    fn command_tracking_restart_without_start() {
        let mut tr = Tracker::default();
        let out = tr.command("tracking restart", &ctx(50, 500));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Lifetime Tracker restarted");
        assert_eq!(out[0].0[0].style.color, Some(color::GREEN));
        assert!(tr.is_tracking());
        assert_eq!(tr.track_id(), 1);
        assert_eq!(tr.start_tick, 50);
        assert_eq!(tr.start_millis, 500);
    }

    #[test]
    fn command_specific_entity_full_report() {
        let mut tr = creeper_tracker();
        let out = tr.command("creeper", &ctx(2_400, 0));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 2.00 min (in game)",
                "Lifetime result for creeper",
                " ",
                "Overworld  (minecraft:overworld)",
                "Spawn Count: 2, (60.0/h)",
                "Removal Count: 2, (60.0/h)",
                "Lifetime Overview",
                "The amount of spawning stage passing between entity spawning and entity removal",
                "  Minimum lifetime: 100 gt",
                "  Maximum lifetime: 300 gt",
                "  Average lifetime: 200.0000 gt",
                "Reasons for spawning",
                "  Natural spawning: 1, (30.0/h) 50.0%",
                "  Spawned by spawner: 1, (30.0/h) 50.0%",
                "Reasons for removal",
                "  Immediately despawn: 1, (30.0/h) 50.0%",
                "    Minimum lifetime: 300 gt",
                "    Maximum lifetime: 300 gt",
                "    Average lifetime: 300.0000 gt",
                "  Death: 1, (30.0/h) 50.0%",
                "    Minimum lifetime: 100 gt",
                "    Maximum lifetime: 100 gt",
                "    Average lifetime: 100.0000 gt",
            ]
        );
    }

    #[test]
    fn command_specific_entity_detail_modes() {
        let mut tr = creeper_tracker();
        let c = ctx(2_400, 0);

        let spawning = tr.command("creeper spawning", &c);
        assert_eq!(
            plains(&spawning),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 2.00 min (in game)",
                "Lifetime result for creeper",
                " ",
                "Overworld  (minecraft:overworld)",
                "Spawn Count: 2, (60.0/h)",
                "Reasons for spawning",
                "  Natural spawning: 1, (30.0/h) 50.0%",
                "  Spawned by spawner: 1, (30.0/h) 50.0%",
            ]
        );
        // Detail names are case-insensitive and surrounding whitespace is ignored.
        assert_eq!(tr.command(" creeper SPAWNING ", &c), spawning);

        let removal = tr.command("creeper removal", &c);
        assert_eq!(removal.len(), 14);
        assert_eq!(removal[4].plain(), "Removal Count: 2, (60.0/h)");
        assert_eq!(removal[5].plain(), "Reasons for removal");
        assert_eq!(
            removal[6].plain(),
            "  Immediately despawn: 1, (30.0/h) 50.0%"
        );
        assert_eq!(removal[7].plain(), "    Minimum lifetime: 300 gt");
        assert_eq!(removal[10].plain(), "  Death: 1, (30.0/h) 50.0%");
        assert_eq!(removal[13].plain(), "    Average lifetime: 100.0000 gt");

        let lifetime = tr.command("creeper lifetime", &c);
        assert_eq!(
            plains(&lifetime),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 2.00 min (in game)",
                "Lifetime result for creeper",
                " ",
                "Overworld  (minecraft:overworld)",
                "Lifetime Overview",
                "The amount of spawning stage passing between entity spawning and entity removal",
                "  Minimum lifetime: 100 gt",
                "  Maximum lifetime: 300 gt",
                "  Average lifetime: 200.0000 gt",
            ]
        );
    }

    #[test]
    fn command_specific_entity_realtime() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        let c = ctx(0, 60_000);
        let real = tr.command("creeper spawning realtime", &c);
        assert_eq!(real.len(), 7);
        assert_eq!(
            real[0].plain(),
            " \n----------- Lifetime Tracker -----------\nTracked 1.00 min (real time)"
        );
        assert_eq!(real[4].plain(), "Spawn Count: 2, (120.0/h)");
        assert_eq!(real[6].plain(), "  Natural spawning: 2, (120.0/h) 100.0%");

        let game = tr.command("creeper spawning", &c);
        assert_eq!(
            game[0].plain(),
            " \n----------- Lifetime Tracker -----------\nTracked 0.00 min (in game)"
        );
        assert_eq!(game[4].plain(), "Spawn Count: 2, (144000.0/h)");
        assert_eq!(
            game[6].plain(),
            "  Natural spawning: 2, (144000.0/h) 100.0%"
        );
    }

    #[test]
    fn command_specific_entity_separates_worlds() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn(
            "minecraft:the_nether",
            "creeper",
            SpawnReason::Natural,
            None,
        );
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        let out = tr.command("creeper spawning", &ctx(1_200, 0));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 1.00 min (in game)",
                "Lifetime result for creeper",
                " ",
                "Overworld  (minecraft:overworld)",
                "Spawn Count: 1, (60.0/h)",
                "Reasons for spawning",
                "  Natural spawning: 1, (60.0/h) 100.0%",
                " ",
                "The Nether  (minecraft:the_nether)",
                "Spawn Count: 1, (60.0/h)",
                "Reasons for spawning",
                "  Natural spawning: 1, (60.0/h) 100.0%",
            ]
        );
    }

    #[test]
    fn command_specific_entity_no_result_yet() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.worlds
            .entry("minecraft:overworld".to_owned())
            .or_default()
            .data
            .insert("creeper".to_owned(), BasicTrackedData::default());
        let out = tr.command("creeper", &ctx(0, 0));
        assert_eq!(
            plains(&out),
            vec![
                " \n----------- Lifetime Tracker -----------\nTracked 0.00 min (in game)",
                "Lifetime result for creeper",
                "No result yet",
            ]
        );
    }

    #[test]
    fn command_unknown_entity() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        let out = tr.command("zombie", &ctx(100, 0));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Unknown entity type \"zombie\"");
        assert_eq!(out[0].0[0].style.color, Some(color::RED));
    }

    #[test]
    fn command_invalid_detail_and_arguments() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        let c = ctx(100, 0);
        let out = tr.command("creeper death", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Invalid statistic detail \"death\"");
        assert_eq!(out[0].0[0].style.color, Some(color::RED));
        for args in [
            "tracking bogus",
            "tracking realtime extra",
            "creeper spawning nonsense",
            "creeper spawning realtime extra",
            "filter global bogus",
        ] {
            let out = tr.command(args, &c);
            assert_eq!(out.len(), 1, "args: {args}");
            assert_eq!(
                out[0].plain(),
                "Incorrect argument for command",
                "args: {args}"
            );
            assert_eq!(out[0].0[0].style.color, Some(color::RED));
        }
    }

    #[test]
    fn command_filter_set_display_list_and_clear() {
        let mut tr = Tracker::default();
        let c = ctx(0, 0);

        let out = tr.command("filter", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "There are 0 activated filters");

        let out = tr.command("filter global", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Entity filter of Global is None");

        let out = tr.command("filter creeper set @e[type=creeper] @a", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].plain(),
            "Entity filter of creeper is set to @e[type=creeper], @a"
        );
        let selectors = tr.filters.get("creeper").unwrap();
        assert_eq!(selectors.len(), 2);
        assert_eq!(selectors[0], "@e[type=creeper]");
        assert_eq!(selectors[1], "@a");

        let out = tr.command("filter GLOBAL set @a @e", &c);
        assert_eq!(out[0].plain(), "Entity filter of Global is set to @a, @e");
        assert!(tr.filters.contains_key("global"));

        let out = tr.command("filter creeper", &c);
        assert_eq!(
            out[0].plain(),
            "Entity filter of creeper is @e[type=creeper], @a"
        );
        let out = tr.command("filter global", &c);
        assert_eq!(out[0].plain(), "Entity filter of Global is @a, @e");

        let out = tr.command("filter", &c);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].plain(), "There are 2 activated filters");
        // "creeper" sorts before "global".
        assert_eq!(
            out[1].plain(),
            "Entity filter of creeper is @e[type=creeper], @a"
        );
        assert_eq!(out[2].plain(), "Entity filter of Global is @a, @e");

        let out = tr.command("filter creeper clear", &c);
        assert_eq!(out[0].plain(), "Entity filter of creeper removed");
        assert!(!tr.filters.contains_key("creeper"));
        let out = tr.command("filter creeper", &c);
        assert_eq!(out[0].plain(), "Entity filter of creeper is None");

        let out = tr.command("filter global clear", &c);
        assert_eq!(out[0].plain(), "Entity filter of Global removed");
        let out = tr.command("filter", &c);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "There are 0 activated filters");
    }

    #[test]
    fn command_filter_set_without_selectors_is_error() {
        let mut tr = Tracker::default();
        let out = tr.command("filter global set", &ctx(0, 0));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "You need to specify at least one selector");
        assert_eq!(out[0].0[0].style.color, Some(color::RED));
        assert!(tr.filters.is_empty());
    }

    #[test]
    fn command_filter_caps_selectors_at_sixteen() {
        let mut tr = Tracker::default();
        let words: Vec<String> = (0..20)
            .map(|index| format!("@e[name=s{index}]"))
            .collect();
        let joined = words.join(" ");
        let args = format!("filter global set {joined}");
        let out = tr.command(&args, &ctx(0, 0));
        let stored = tr.filters.get("global").unwrap();
        assert_eq!(stored.len(), 16);
        assert_eq!(stored[0], "@e[name=s0]");
        assert_eq!(stored[15], "@e[name=s15]");
        assert_eq!(tr.parsed_filters.get("global").unwrap().len(), 16);
        let expected_joined = (0..16)
            .map(|index| format!("@e[name=s{index}]"))
            .collect::<Vec<_>>()
            .join(", ");
        assert_eq!(
            out[0].plain(),
            format!("Entity filter of Global is set to {expected_joined}")
        );
    }

    #[test]
    fn selector_type_matching_bare_namespaced_negated_and_lists() {
        let at = |text: &str| EntitySelector::parse(text).unwrap();
        let dim = "minecraft:overworld";

        let selector = at("@e[type=creeper]");
        assert!(selector.matches("creeper", None, dim, None, None));
        assert!(selector.matches("minecraft:creeper", None, dim, None, None));
        assert!(!selector.matches("zombie", None, dim, None, None));

        let selector = at("@e[type=minecraft:creeper]");
        assert!(selector.matches("creeper", None, dim, None, None));
        assert!(selector.matches("minecraft:creeper", None, dim, None, None));
        assert!(!selector.matches("zombie", None, dim, None, None));

        let selector = at("@e[type=!creeper]");
        assert!(!selector.matches("creeper", None, dim, None, None));
        assert!(!selector.matches("minecraft:creeper", None, dim, None, None));
        assert!(selector.matches("zombie", None, dim, None, None));

        let selector = at("@e[type=creeper,zombie]");
        assert!(selector.matches("creeper", None, dim, None, None));
        assert!(selector.matches("zombie", None, dim, None, None));
        assert!(!selector.matches("skeleton", None, dim, None, None));

        let selector = at("@e[type=creeper, zombie]");
        assert!(selector.matches("creeper", None, dim, None, None));
        assert!(selector.matches("zombie", None, dim, None, None));
        assert!(!selector.matches("skeleton", None, dim, None, None));

        let selector = at("@e[type=!creeper,zombie]");
        assert!(!selector.matches("creeper", None, dim, None, None));
        assert!(!selector.matches("zombie", None, dim, None, None));
        assert!(selector.matches("skeleton", None, dim, None, None));

        let selector = at("@e[type=!creeper,!zombie]");
        assert!(!selector.matches("creeper", None, dim, None, None));
        assert!(!selector.matches("zombie", None, dim, None, None));
        assert!(selector.matches("skeleton", None, dim, None, None));

        let selector = at("@e[type=creeper,!zombie]");
        assert!(selector.matches("creeper", None, dim, None, None));
        assert!(!selector.matches("zombie", None, dim, None, None));
        assert!(!selector.matches("skeleton", None, dim, None, None));
    }

    #[test]
    fn selector_distance_ranges_use_filter_source() {
        let at = |text: &str| EntitySelector::parse(text).unwrap();
        let src = source([0.0, 64.0, 0.0]);
        let dim = "minecraft:overworld";
        let near = [3.0, 64.0, 4.0]; // distance 5
        let far = [4.0, 64.0, 4.0]; // sqrt(32) ~ 5.657

        let selector = at("@e[distance=..5]");
        assert!(selector.matches("creeper", Some(near), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some(far), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some(near), dim, None, None));
        assert!(!selector.matches("creeper", None, dim, None, Some(&src)));
        assert!(!selector.matches(
            "creeper",
            Some(near),
            "minecraft:the_nether",
            None,
            Some(&src)
        ));

        let selector = at("@e[distance=5..]");
        assert!(selector.matches("creeper", Some(near), dim, None, Some(&src)));
        assert!(!selector.matches(
            "creeper",
            Some([0.0, 64.0, 0.0]),
            dim,
            None,
            Some(&src)
        ));

        let selector = at("@e[distance=3..5]");
        assert!(selector.matches(
            "creeper",
            Some([3.0, 64.0, 0.0]),
            dim,
            None,
            Some(&src)
        ));
        assert!(!selector.matches(
            "creeper",
            Some([2.0, 64.0, 0.0]),
            dim,
            None,
            Some(&src)
        ));
        assert!(selector.matches("creeper", Some(near), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some(far), dim, None, Some(&src)));

        let selector = at("@e[distance=5]");
        assert!(selector.matches("creeper", Some(near), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some(far), dim, None, Some(&src)));
    }

    #[test]
    fn selector_boxes_use_deltas_and_absolute_coordinates() {
        let at = |text: &str| EntitySelector::parse(text).unwrap();
        let src = source([0.0, 64.0, 0.0]);
        let dim = "minecraft:overworld";

        let selector = at("@e[dx=5,dy=2,dz=5]");
        assert!(selector.matches("creeper", Some([0.0, 64.0, 0.0]), dim, None, Some(&src)));
        assert!(selector.matches("creeper", Some([5.0, 66.0, 5.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([5.1, 66.0, 5.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([-0.1, 64.0, 0.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([0.0, 64.0, 0.0]), dim, None, None));
        assert!(!selector.matches("creeper", None, dim, None, Some(&src)));

        let selector = at("@e[x=10,y=20,z=30,dx=2,dy=2,dz=2]");
        assert!(selector.matches("creeper", Some([10.0, 20.0, 30.0]), dim, None, Some(&src)));
        assert!(selector.matches("creeper", Some([12.0, 22.0, 32.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([9.0, 21.0, 31.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([12.1, 22.0, 32.0]), dim, None, Some(&src)));

        // Missing x/y/z default to the source position and missing deltas to zero.
        let selector = at("@e[x=10]");
        assert!(selector.matches("creeper", Some([10.0, 64.0, 0.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([11.0, 64.0, 0.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([10.0, 65.0, 0.0]), dim, None, Some(&src)));

        let selector = at("@e[x=10,z=5]");
        assert!(selector.matches("creeper", Some([10.0, 64.0, 5.0]), dim, None, Some(&src)));
        assert!(!selector.matches("creeper", Some([10.0, 64.0, 6.0]), dim, None, Some(&src)));

        // No positional options: no box restriction and no dimension restriction.
        let selector = at("@e");
        assert!(selector.matches(
            "creeper",
            Some([999.0, -5.0, 999.0]),
            "minecraft:the_nether",
            None,
            None
        ));
        let selector = at("@e[type=creeper]");
        assert!(selector.matches(
            "creeper",
            None,
            "minecraft:the_nether",
            None,
            Some(&src)
        ));
    }

    #[test]
    fn selector_names_and_player_kinds() {
        let at = |text: &str| EntitySelector::parse(text).unwrap();
        let dim = "minecraft:overworld";

        let selector = at("@e[name=Bob]");
        assert!(selector.matches("creeper", None, dim, Some("Bob"), None));
        assert!(!selector.matches("creeper", None, dim, Some("Alice"), None));
        assert!(!selector.matches("creeper", None, dim, None, None));

        let selector = at("@e[name=\"Bob Smith\"]");
        assert!(selector.matches("player", None, dim, Some("Bob Smith"), None));
        assert!(!selector.matches("player", None, dim, Some("Bob"), None));

        let selector = at("@e[ name = 'Bob, Jr' ]");
        assert!(selector.matches("player", None, dim, Some("Bob, Jr"), None));

        let selector = at("@a");
        assert!(selector.matches("player", None, dim, None, None));
        assert!(selector.matches("minecraft:player", None, dim, None, None));
        assert!(!selector.matches("creeper", None, dim, None, None));
        for text in ["@p", "@r", "@s"] {
            let selector = at(text);
            assert!(selector.matches("player", None, dim, None, None));
            assert!(!selector.matches("creeper", None, dim, None, None));
        }

        let selector = at("@e");
        assert!(selector.matches("creeper", None, dim, None, None));
        assert!(selector.matches("player", None, dim, None, None));

        let selector = at("@a[type=player]");
        assert!(selector.matches("player", None, dim, None, None));
        assert!(!selector.matches("zombie", None, dim, None, None));
    }

    #[test]
    fn selector_unsupported_options_and_invalid_syntax() {
        for key in [
            "tag",
            "nbt",
            "scores",
            "gamemode",
            "team",
            "level",
            "predicate",
            "advancements",
        ] {
            let text = format!("@e[{key}=x]");
            assert_eq!(
                EntitySelector::parse(&text),
                Err(format!("Unsupported selector option: {key}")),
                "{text}"
            );
        }
        assert_eq!(
            EntitySelector::parse("@e[type=#minecraft:creeper]"),
            Err("Unsupported selector option: type".to_owned())
        );
        assert_eq!(
            EntitySelector::parse("@e[type=creeper,#minecraft:zombie]"),
            Err("Unsupported selector option: type".to_owned())
        );

        for text in [
            "",
            "   ",
            "@",
            "@x",
            "creeper",
            "Steve",
            "@e[",
            "@e[type=creeper",
            "@e]",
            "@e[type=creeper]]",
            "@e[]",
            "@e[ ]",
            "@e[,]",
            "@e[type=creeper,]",
            "@e[=x]",
            "@e[foo=bar]",
            "@e[type=]",
            "@e[type=!]",
            "@e[type=,zombie]",
            "@e[distance=]",
            "@e[distance=..]",
            "@e[distance=5..2]",
            "@e[distance=1..2..3]",
            "@e[distance=abc]",
            "@e[distance=-1]",
            "@e[x=abc]",
            "@e[x=NaN]",
            "@e[name=]",
            "@e[name=\"unterminated]",
        ] {
            assert!(
                EntitySelector::parse(text).is_err(),
                "expected error for {text:?}"
            );
        }

        let selector = EntitySelector::parse("@e[limit=1,sort=nearest,type=creeper]").unwrap();
        assert!(selector.matches("creeper", None, "minecraft:overworld", None, None));
        assert!(EntitySelector::parse("@e[ limit = 1 , sort = nearest ]").is_ok());
        assert_eq!(validate_selector("@e"), Ok(()));
        assert!(validate_selector("creeper").is_err());
    }

    #[test]
    fn selector_limit_and_sort_are_validated_like_vanilla() {
        let at = |text: &str| EntitySelector::parse(text).unwrap();
        // Valid values are accepted (and ignored for per-entity matching).
        let selector = at("@e[limit=1,sort=nearest,type=creeper]");
        assert!(selector.matches("creeper", None, "minecraft:overworld", None, None));
        for sort in ["nearest", "furthest", "random", "arbitrary"] {
            let selector = at(&format!("@e[sort={sort}]"));
            assert!(selector.matches("zombie", None, "minecraft:overworld", None, None));
        }
        for limit in ["1", "64", "2147483647", "01"] {
            let selector = at(&format!("@e[limit={limit}]"));
            assert!(selector.matches("zombie", None, "minecraft:overworld", None, None));
        }

        // Invalid limit: non-positive, non-integer, empty or overflowing.
        for text in [
            "@e[limit=0]",
            "@e[limit=-1]",
            "@e[limit=abc]",
            "@e[limit=1.5]",
            "@e[limit=]",
            "@e[limit=+1]",
            "@e[limit=2147483648]",
        ] {
            assert!(
                EntitySelector::parse(text).is_err(),
                "expected error for {text:?}"
            );
        }
        assert_eq!(
            EntitySelector::parse("@e[limit=0]"),
            Err("Invalid limit in selector option: 0".to_owned())
        );
        assert_eq!(
            EntitySelector::parse("@e[limit=]"),
            Err("Missing value for selector option: limit".to_owned())
        );

        // Invalid sort: only the exact lowercase vanilla names are accepted.
        for text in [
            "@e[sort=far]",
            "@e[sort=near]",
            "@e[sort=Nearest]",
            "@e[sort=randomly]",
            "@e[sort=]",
        ] {
            assert!(
                EntitySelector::parse(text).is_err(),
                "expected error for {text:?}"
            );
        }
        assert_eq!(
            EntitySelector::parse("@e[sort=far]"),
            Err("Invalid sort order in selector option: far".to_owned())
        );
    }

    #[test]
    fn command_filter_validates_and_stores_parsed_and_source() {
        let mut tr = Tracker::default();
        let c = ctx(0, 0);
        let origin = source([0.0, 64.0, 0.0]);

        let out = tr.command_with_source(
            "filter global set @e[distance=..10]",
            &c,
            Some(origin.clone()),
        );
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].plain(),
            "Entity filter of Global is set to @e[distance=..10]"
        );
        assert_eq!(tr.filters["global"], vec!["@e[distance=..10]".to_owned()]);
        assert_eq!(tr.parsed_filters["global"].len(), 1);
        assert_eq!(tr.filter_sources["global"], origin);
        assert!(tr.passes_filter(
            "creeper",
            Some([1.0, 64.0, 0.0]),
            "minecraft:overworld",
            None
        ));
        assert!(!tr.passes_filter(
            "creeper",
            Some([20.0, 64.0, 0.0]),
            "minecraft:overworld",
            None
        ));
        assert!(!tr.passes_filter(
            "creeper",
            Some([1.0, 64.0, 0.0]),
            "minecraft:the_nether",
            None
        ));

        // An invalid selector rejects the whole set without changing the stored filter.
        let replacement = source([100.0, 64.0, 0.0]);
        let out = tr.command_with_source(
            "filter global set @e[distance=..20] @e[distance=]",
            &c,
            Some(replacement),
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].plain(), "Invalid entity selector: @e[distance=]");
        assert_eq!(out[0].0[0].style.color, Some(color::RED));
        assert_eq!(tr.filters["global"], vec!["@e[distance=..10]".to_owned()]);
        assert_eq!(tr.parsed_filters["global"].len(), 1);
        assert_eq!(tr.filter_sources["global"], origin);

        // Setting without a source stores parsed selectors and no source.
        let out = tr.command("filter creeper set @e[type=creeper]", &c);
        assert_eq!(
            out[0].plain(),
            "Entity filter of creeper is set to @e[type=creeper]"
        );
        assert_eq!(tr.parsed_filters["creeper"].len(), 1);
        assert!(!tr.filter_sources.contains_key("creeper"));

        let out = tr.command_with_source("filter creeper set @e[name=Bob]", &c, Some(origin.clone()));
        assert_eq!(
            out[0].plain(),
            "Entity filter of creeper is set to @e[name=Bob]"
        );
        assert_eq!(tr.filter_sources["creeper"], origin);
        // Re-setting without a source removes the previous source.
        let out = tr.command("filter creeper set @e[name=Alice]", &c);
        assert_eq!(
            out[0].plain(),
            "Entity filter of creeper is set to @e[name=Alice]"
        );
        assert!(!tr.filter_sources.contains_key("creeper"));
        assert_eq!(tr.parsed_filters["creeper"].len(), 1);

        // Per-type keys are stored as given, including a minecraft: namespace.
        let out = tr.command_with_source(
            "filter minecraft:zombie set @e[distance=..5]",
            &c,
            Some(origin.clone()),
        );
        assert_eq!(
            out[0].plain(),
            "Entity filter of minecraft:zombie is set to @e[distance=..5]"
        );
        assert!(tr.parsed_filters.contains_key("minecraft:zombie"));
        assert_eq!(tr.filter_sources["minecraft:zombie"], origin);
        assert!(tr.passes_filter(
            "zombie",
            Some([1.0, 64.0, 0.0]),
            "minecraft:overworld",
            None
        ));
        assert!(!tr.passes_filter(
            "zombie",
            Some([10.0, 64.0, 0.0]),
            "minecraft:overworld",
            None
        ));

        // Spaces inside brackets and quoted names stay one selector in the command.
        let out = tr.command_with_source(
            "filter skeleton set @e[ type = skeleton , name = \"Bone Smith\" ]",
            &c,
            Some(origin.clone()),
        );
        assert_eq!(
            out[0].plain(),
            "Entity filter of skeleton is set to @e[ type = skeleton , name = \"Bone Smith\" ]"
        );
        assert_eq!(tr.parsed_filters["skeleton"].len(), 1);
        assert!(tr.passes_filter(
            "skeleton",
            Some([0.0, 64.0, 0.0]),
            "minecraft:overworld",
            Some("Bone Smith")
        ));
        assert!(!tr.passes_filter(
            "skeleton",
            Some([0.0, 64.0, 0.0]),
            "minecraft:overworld",
            Some("Bone")
        ));

        // Clear removes the raw selectors, parsed selectors and source.
        let out = tr.command("filter global clear", &c);
        assert_eq!(out[0].plain(), "Entity filter of Global removed");
        assert!(!tr.filters.contains_key("global"));
        assert!(!tr.parsed_filters.contains_key("global"));
        assert!(!tr.filter_sources.contains_key("global"));
        let out = tr.command("filter minecraft:zombie clear", &c);
        assert_eq!(out[0].plain(), "Entity filter of minecraft:zombie removed");
        assert!(!tr.filters.contains_key("minecraft:zombie"));
        assert!(!tr.parsed_filters.contains_key("minecraft:zombie"));
        assert!(!tr.filter_sources.contains_key("minecraft:zombie"));
    }

    #[test]
    fn passes_filter_combinations() {
        let mut tr = Tracker::default();
        let c = ctx(0, 0);
        assert!(tr.passes_filter("creeper", None, "minecraft:overworld", None));
        assert!(tr.passes_filter(
            "zombie",
            Some([1.0, 2.0, 3.0]),
            "minecraft:the_nether",
            Some("Zed")
        ));

        // Global only.
        tr.command("filter global set @e[type=creeper]", &c);
        assert!(tr.passes_filter("creeper", None, "minecraft:overworld", None));
        assert!(tr.passes_filter("minecraft:creeper", None, "minecraft:overworld", None));
        assert!(!tr.passes_filter("zombie", None, "minecraft:overworld", None));
        tr.command("filter global clear", &c);

        // Per-type only leaves unrelated entity types unaffected.
        tr.command("filter creeper set @e[name=Bob]", &c);
        assert!(tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));
        assert!(!tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Alice")
        ));
        assert!(!tr.passes_filter("creeper", None, "minecraft:overworld", None));
        assert!(tr.passes_filter("zombie", None, "minecraft:overworld", None));
        assert!(tr.passes_filter(
            "zombie",
            None,
            "minecraft:overworld",
            Some("Alice")
        ));

        // Global AND per-type: both must pass.
        tr.command("filter global set @e[type=!zombie]", &c);
        assert!(tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));
        assert!(!tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Alice")
        ));
        assert!(!tr.passes_filter(
            "zombie",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));
        assert!(tr.passes_filter("skeleton", None, "minecraft:overworld", None));
        tr.command("filter global set @e", &c);

        // A namespaced per-type key matches the bare entity type.
        tr.command("filter minecraft:creeper set @e[type=creeper]", &c);
        assert!(tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));
        assert!(tr.passes_filter(
            "minecraft:creeper",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));

        // Multiple matching per-type keys must all pass.
        tr.command("filter creeper set @e[name=Bob]", &c);
        tr.command("filter minecraft:creeper set @e[name=Bob]", &c);
        assert!(tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));
        assert!(!tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Alice")
        ));
        tr.command("filter minecraft:creeper set @e[name=Alice]", &c);
        assert!(!tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Bob")
        ));
        assert!(!tr.passes_filter(
            "creeper",
            None,
            "minecraft:overworld",
            Some("Alice")
        ));
        assert!(!tr.passes_filter("creeper", None, "minecraft:overworld", None));
    }

    #[test]
    fn record_spawn_checked_respects_filters_and_spawn_reasons() {
        let mut tr = Tracker::default();
        let c = ctx(0, 0);
        assert!(!tr.record_spawn_checked(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            None,
            None
        ));

        assert!(tr.start_tracking(0, 0));
        tr.command("filter global set @e[type=creeper]", &c);
        assert!(!tr.record_spawn_checked(
            "minecraft:overworld",
            "zombie",
            SpawnReason::Natural,
            Some([1.0; 3]),
            None
        ));
        assert!(tr
            .worlds
            .get("minecraft:overworld")
            .is_none_or(|world| !world.data.contains_key("zombie")));
        assert!(tr.record_spawn_checked(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            Some([1.0; 3]),
            None
        ));
        assert_eq!(
            tr.worlds["minecraft:overworld"].data["creeper"].spawning_count(),
            1
        );

        // record_spawn goes through the same filter check.
        tr.record_spawn("minecraft:overworld", "zombie", SpawnReason::Natural, None);
        assert!(!tr.worlds["minecraft:overworld"].data.contains_key("zombie"));

        // Name filters need the checked entry point.
        tr.command("filter creeper set @e[name=Bob]", &c);
        assert!(tr.record_spawn_checked(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            None,
            Some("Bob")
        ));
        assert!(!tr.record_spawn_checked(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            None,
            None
        ));
        assert_eq!(
            tr.worlds["minecraft:overworld"].data["creeper"].spawning_count(),
            2
        );
        tr.record_spawn("minecraft:overworld", "creeper", SpawnReason::Natural, None);
        assert_eq!(
            tr.worlds["minecraft:overworld"].data["creeper"].spawning_count(),
            2
        );

        // Mobcap-only spawn reasons are ignored unless considers_mobcap is enabled.
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        assert!(!tr.record_spawn_checked(
            "minecraft:overworld",
            "enderman",
            SpawnReason::PlaceBlock,
            None,
            None
        ));
        assert!(!tr.record_spawn_checked(
            "minecraft:overworld",
            "zombie",
            SpawnReason::VehicleDismounting,
            None,
            None
        ));
        assert!(tr.record_spawn_checked(
            "minecraft:overworld",
            "creeper",
            SpawnReason::Natural,
            None,
            None
        ));
        assert_eq!(tr.available_types(), vec!["creeper".to_owned()]);
        tr.record_spawn("minecraft:overworld", "enderman", SpawnReason::PlaceBlock, None);
        assert!(!tr.worlds["minecraft:overworld"].data.contains_key("enderman"));

        tr.set_considers_mobcap(true);
        assert!(tr.record_spawn_checked(
            "minecraft:overworld",
            "enderman",
            SpawnReason::PlaceBlock,
            None,
            None
        ));
        assert!(tr.record_spawn_checked(
            "minecraft:overworld",
            "zombie",
            SpawnReason::VehicleDismounting,
            None,
            None
        ));
        assert_eq!(
            tr.worlds["minecraft:overworld"].data["enderman"].spawning_count(),
            1
        );
        assert_eq!(
            tr.worlds["minecraft:overworld"].data["zombie"].spawning_count(),
            1
        );
    }

    #[test]
    fn record_removal_gates_mobcap_related_reasons() {
        let mut tr = Tracker::default();
        assert!(tr.start_tracking(0, 0));
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::Death(None),
            10,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::DespawnRandomly,
            20,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "villager",
            RemovalReason::Persistent,
            30,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "enderman",
            RemovalReason::PickupBlock,
            40,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "zombie",
            RemovalReason::VehicleMounting,
            50,
            None,
            None,
        );
        let data = &tr.worlds["minecraft:overworld"].data;
        assert_eq!(data["creeper"].removal_count(), 2);
        assert!(!data.contains_key("villager"));
        assert!(!data.contains_key("enderman"));
        assert!(!data.contains_key("zombie"));

        tr.set_considers_mobcap(true);
        tr.record_removal(
            "minecraft:overworld",
            "villager",
            RemovalReason::Persistent,
            30,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "enderman",
            RemovalReason::PickupBlock,
            40,
            None,
            None,
        );
        tr.record_removal(
            "minecraft:overworld",
            "zombie",
            RemovalReason::VehicleMounting,
            50,
            None,
            None,
        );
        let data = &tr.worlds["minecraft:overworld"].data;
        assert_eq!(data["villager"].removal_count(), 1);
        assert_eq!(data["enderman"].removal_count(), 1);
        assert_eq!(data["zombie"].removal_count(), 1);
        assert!(
            data["villager"]
                .removal_reasons
                .contains_key(&RemovalReason::Persistent)
        );
        assert!(
            data["enderman"]
                .removal_reasons
                .contains_key(&RemovalReason::PickupBlock)
        );
        assert!(
            data["zombie"]
                .removal_reasons
                .contains_key(&RemovalReason::VehicleMounting)
        );

        // Not tracking ignores removals entirely.
        let mut tr = Tracker::default();
        tr.record_removal(
            "minecraft:overworld",
            "creeper",
            RemovalReason::Death(None),
            10,
            None,
            None,
        );
        assert!(tr.worlds.is_empty());
    }

    #[test]
    fn mobcap_reason_and_count_helpers() {
        for reason in [
            SpawnReason::BlockDrop,
            SpawnReason::Breeding,
            SpawnReason::Command,
            SpawnReason::Natural,
            SpawnReason::Spawner,
            SpawnReason::Summon,
            SpawnReason::MobDrop("cow".to_owned()),
        ] {
            assert!(spawn_reason_valid(&reason, false), "{reason:?}");
            assert!(spawn_reason_valid(&reason, true), "{reason:?}");
        }
        for reason in [SpawnReason::PlaceBlock, SpawnReason::VehicleDismounting] {
            assert!(!spawn_reason_valid(&reason, false), "{reason:?}");
            assert!(spawn_reason_valid(&reason, true), "{reason:?}");
        }

        for reason in [
            RemovalReason::DespawnRandomly,
            RemovalReason::DespawnImmediately,
            RemovalReason::Death(None),
            RemovalReason::Void,
            RemovalReason::TransDimension(None),
            RemovalReason::PlayerLogout,
        ] {
            assert!(removal_reason_valid(&reason, false), "{reason:?}");
            assert!(removal_reason_valid(&reason, true), "{reason:?}");
        }
        for reason in [
            RemovalReason::Persistent,
            RemovalReason::PickupBlock,
            RemovalReason::VehicleMounting,
        ] {
            assert!(!removal_reason_valid(&reason, false), "{reason:?}");
            assert!(removal_reason_valid(&reason, true), "{reason:?}");
        }

        assert!(counts_towards_mobcap(false, false));
        assert!(!counts_towards_mobcap(true, false));
        assert!(!counts_towards_mobcap(false, true));
        assert!(!counts_towards_mobcap(true, true));

        let mut tr = Tracker::default();
        assert!(!tr.considers_mobcap);
        tr.set_considers_mobcap(true);
        assert!(tr.considers_mobcap);
        tr.set_considers_mobcap(false);
        assert!(!tr.considers_mobcap);
    }

    #[test]
    fn dimension_display_names() {
        assert_eq!(dimension_display("minecraft:overworld"), "Overworld");
        assert_eq!(dimension_display("minecraft:the_nether"), "The Nether");
        assert_eq!(dimension_display("minecraft:the_end"), "The End");
        assert_eq!(dimension_display("custom:dim"), "custom:dim");
    }
}
