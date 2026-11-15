//! Game rules (26.3 `GameRules`): the registered rules with their category,
//! type, default and bounds, a value map, and persistence in the world's
//! level.dat (1.21.5's `GameRules`, converted by `level_parts`).
use horizon_world::{
    DATA_VERSION,
    compression::Compression,
    datafix::level_parts,
    nbt::{self, Limits, NamedTag, Tag},
};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Int(i32),
}
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(i) => write!(f, "{i}"),
        }
    }
}
pub struct Rule {
    pub name: &'static str,
    pub category: &'static str,
    pub default: Value,
    pub min: i32,
    pub max: i32,
}
const fn b(name: &'static str, category: &'static str, default: bool) -> Rule {
    Rule {
        name,
        category,
        default: Value::Bool(default),
        min: 0,
        max: 0,
    }
}
const fn i(name: &'static str, category: &'static str, default: i32, min: i32, max: i32) -> Rule {
    Rule {
        name,
        category,
        default: Value::Int(default),
        min,
        max,
    }
}
/// Every rule available without experimental features, in registration order.
pub const RULES: &[Rule] = &[
    b("advance_time", "updates", true),
    b("advance_weather", "updates", true),
    b("allow_entering_nether_using_portals", "misc", true),
    b("block_drops", "drops", true),
    b("block_explosion_drop_decay", "drops", true),
    b("command_blocks_work", "misc", true),
    b("command_block_output", "chat", true),
    b("drowning_damage", "player", true),
    b("elytra_movement_check", "player", true),
    b("ender_pearls_vanish_on_death", "player", true),
    b("entity_drops", "drops", true),
    b("fall_damage", "player", true),
    b("fire_damage", "player", true),
    i(
        "fire_spread_radius_around_player",
        "updates",
        128,
        -1,
        i32::MAX,
    ),
    b("forgive_dead_players", "mobs", true),
    b("freeze_damage", "player", true),
    b("global_sound_events", "misc", true),
    b("immediate_respawn", "player", false),
    b("keep_inventory", "player", false),
    b("lava_source_conversion", "updates", false),
    b("limited_crafting", "player", false),
    b("locator_bar", "player", true),
    b("log_admin_commands", "chat", true),
    i("max_block_modifications", "misc", 32768, 1, i32::MAX),
    i("max_command_forks", "misc", 65536, 0, i32::MAX),
    i("max_command_sequence_length", "misc", 65536, 0, i32::MAX),
    i("max_entity_cramming", "mobs", 24, 0, i32::MAX),
    i("max_snow_accumulation_height", "updates", 1, 0, 8),
    b("mob_drops", "drops", true),
    b("mob_explosion_drop_decay", "drops", true),
    b("mob_griefing", "mobs", true),
    b("natural_health_regeneration", "player", true),
    b("player_movement_check", "player", true),
    i(
        "players_nether_portal_creative_delay",
        "player",
        0,
        0,
        i32::MAX,
    ),
    i(
        "players_nether_portal_default_delay",
        "player",
        80,
        0,
        i32::MAX,
    ),
    i("players_sleeping_percentage", "player", 100, 0, i32::MAX),
    b("projectiles_can_break_blocks", "drops", true),
    b("pvp", "player", true),
    b("raids", "mobs", true),
    i("random_tick_speed", "updates", 3, 0, i32::MAX),
    b("reduced_debug_info", "misc", false),
    i("respawn_radius", "player", 10, 0, i32::MAX),
    b("send_command_feedback", "chat", true),
    b("show_advancement_messages", "chat", true),
    b("show_death_messages", "chat", true),
    b("spawner_blocks_work", "misc", true),
    b("spawn_mobs", "spawning", true),
    b("spawn_monsters", "spawning", true),
    b("spawn_patrols", "spawning", true),
    b("spawn_phantoms", "spawning", true),
    b("spawn_wandering_traders", "spawning", true),
    b("spawn_wardens", "spawning", true),
    b("spectators_generate_chunks", "player", true),
    b("spread_vines", "updates", true),
    b("tnt_explodes", "misc", true),
    b("tnt_explosion_drop_decay", "drops", false),
    b("universal_anger", "mobs", false),
    b("water_source_conversion", "updates", true),
];
/// GameRules.MAX_MINECART_SPEED (26.3), available with minecart improvements.
pub const MAX_MINECART_SPEED: Rule = i("max_minecart_speed", "misc", 8, 1, 1000);
pub const MINECART_IMPROVEMENTS: &str = "minecraft:minecart_improvements";

pub fn available_rules(minecart_improvements: bool) -> impl Iterator<Item = &'static Rule> {
    RULES
        .iter()
        .chain(minecart_improvements.then_some(&MAX_MINECART_SPEED))
}

pub fn rule(name: &str) -> Option<&'static Rule> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    available_rules(true).find(|r| r.name == name)
}

/// How a 1.21.5 game rule (`GameRules` 1.21.5, by its camelCase id) maps onto the rules
/// Horizon keeps (26.3's, by name).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind1215 {
    /// The same value.
    Same(&'static str),
    /// A boolean that is the negation (`disableRaids` is `!raids`).
    Not(&'static str),
    /// `doFireTick`: `fire_spread_radius_around_player` is not 0.
    DoFireTick,
    /// `allowFireTicksAwayFromPlayer`: `fire_spread_radius_around_player` is -1 (kept on
    /// its own while fire ticks are off).
    FireTicksAway,
    /// `spawnChunkRadius` (0..=32, default 2): kept in level.dat; drives the `START` ticket (spawn chunks) as 1.21.5 does.
    SpawnChunkRadius,
}
/// A 1.21.5 game rule: its id, how Horizon keeps it and its command argument's bounds
/// (1.21.5's IntegerValue arguments are unbounded but for `spawnChunkRadius` and
/// `minecartMaxSpeed`).
pub struct Rule1215 {
    pub name: &'static str,
    /// GameRules.Category (1.21.5), lower case: `gamerule.category.<category>`.
    pub category: &'static str,
    pub kind: Kind1215,
    pub bool: bool,
    pub min: i32,
    pub max: i32,
}
const fn rb(name: &'static str, category: &'static str, kind: Kind1215) -> Rule1215 {
    Rule1215 {
        name,
        category,
        kind,
        bool: true,
        min: 0,
        max: 0,
    }
}
const fn ri(name: &'static str, category: &'static str, kind: Kind1215) -> Rule1215 {
    Rule1215 {
        name,
        category,
        kind,
        bool: false,
        min: i32::MIN,
        max: i32::MAX,
    }
}
/// 1.21.5's game rules (GameRules.GAME_RULE_TYPES, sorted by id as `visitGameRuleTypes`
/// visits them), without the experimental `minecartMaxSpeed`.
pub const RULES_1215: &[Rule1215] = {
    use Kind1215::*;
    &[
        rb("allowFireTicksAwayFromPlayer", "updates", FireTicksAway),
        rb("announceAdvancements", "chat", Same("show_advancement_messages")),
        rb("blockExplosionDropDecay", "drops", Same("block_explosion_drop_decay"),
        ),
        rb("commandBlockOutput", "chat", Same("command_block_output")),
        ri("commandModificationBlockLimit", "misc", Same("max_block_modifications"),
        ),
        rb("disableElytraMovementCheck", "player", Not("elytra_movement_check")),
        rb("disablePlayerMovementCheck", "player", Not("player_movement_check")),
        rb("disableRaids", "mobs", Not("raids")),
        rb("doDaylightCycle", "updates", Same("advance_time")),
        rb("doEntityDrops", "drops", Same("entity_drops")),
        rb("doFireTick", "updates", DoFireTick),
        rb("doImmediateRespawn", "player", Same("immediate_respawn")),
        rb("doInsomnia", "spawning", Same("spawn_phantoms")),
        rb("doLimitedCrafting", "player", Same("limited_crafting")),
        rb("doMobLoot", "drops", Same("mob_drops")),
        rb("doMobSpawning", "spawning", Same("spawn_mobs")),
        rb("doPatrolSpawning", "spawning", Same("spawn_patrols")),
        rb("doTileDrops", "drops", Same("block_drops")),
        rb("doTraderSpawning", "spawning", Same("spawn_wandering_traders")),
        rb("doVinesSpread", "updates", Same("spread_vines")),
        rb("doWardenSpawning", "spawning", Same("spawn_wardens")),
        rb("doWeatherCycle", "updates", Same("advance_weather")),
        rb("drowningDamage", "player", Same("drowning_damage")),
        rb("enderPearlsVanishOnDeath", "player", Same("ender_pearls_vanish_on_death"),
        ),
        rb("fallDamage", "player", Same("fall_damage")),
        rb("fireDamage", "player", Same("fire_damage")),
        rb("forgiveDeadPlayers", "mobs", Same("forgive_dead_players")),
        rb("freezeDamage", "player", Same("freeze_damage")),
        rb("globalSoundEvents", "misc", Same("global_sound_events")),
        rb("keepInventory", "player", Same("keep_inventory")),
        rb("lavaSourceConversion", "updates", Same("lava_source_conversion")),
        rb("logAdminCommands", "chat", Same("log_admin_commands")),
        ri("maxCommandChainLength", "misc", Same("max_command_sequence_length")),
        ri("maxCommandForkCount", "misc", Same("max_command_forks")),
        ri("maxEntityCramming", "mobs", Same("max_entity_cramming")),
        rb("mobExplosionDropDecay", "drops", Same("mob_explosion_drop_decay")),
        rb("mobGriefing", "mobs", Same("mob_griefing")),
        rb("naturalRegeneration", "player", Same("natural_health_regeneration")),
        ri("playersNetherPortalCreativeDelay", "player", Same("players_nether_portal_creative_delay"),
        ),
        ri("playersNetherPortalDefaultDelay", "player", Same("players_nether_portal_default_delay"),
        ),
        ri("playersSleepingPercentage", "player", Same("players_sleeping_percentage"),
        ),
        rb("projectilesCanBreakBlocks", "drops", Same("projectiles_can_break_blocks"),
        ),
        ri("randomTickSpeed", "updates", Same("random_tick_speed")),
        rb("reducedDebugInfo", "misc", Same("reduced_debug_info")),
        rb("sendCommandFeedback", "chat", Same("send_command_feedback")),
        rb("showDeathMessages", "chat", Same("show_death_messages")),
        ri("snowAccumulationHeight", "updates", Same("max_snow_accumulation_height"),
        ),
        Rule1215 {
            name: "spawnChunkRadius",
            category: "misc",
            kind: SpawnChunkRadius,
            bool: false,
            min: 0,
            max: 32,
        },
        ri("spawnRadius", "player", Same("respawn_radius")),
        rb("spectatorsGenerateChunks", "player", Same("spectators_generate_chunks"),
        ),
        rb("tntExplodes", "misc", Same("tnt_explodes")),
        rb("tntExplosionDropDecay", "drops", Same("tnt_explosion_drop_decay")),
        rb("universalAnger", "mobs", Same("universal_anger")),
        rb("waterSourceConversion", "updates", Same("water_source_conversion")),
    ]
};
/// 1.21.5's `minecartMaxSpeed` (experimental minecart improvements), between
/// `maxEntityCramming` and `mobExplosionDropDecay` in id order.
pub const MINECART_MAX_SPEED_1215: Rule1215 = Rule1215 {
    name: "minecartMaxSpeed",
    category: "misc",
    kind: Kind1215::Same("max_minecart_speed"),
    bool: false,
    min: 1,
    max: 1000,
};
/// The 1.21.5 rules a world has, in id order.
pub fn rules_1215(minecart_improvements: bool) -> impl Iterator<Item = &'static Rule1215> {
    RULES_1215.iter().flat_map(move |r| {
        let speed = (minecart_improvements && r.name == "mobExplosionDropDecay")
            .then_some(&MINECART_MAX_SPEED_1215);
        speed.into_iter().chain(std::iter::once(r))
    })
}
pub fn rule_1215(name: &str) -> Option<&'static Rule1215> {
    rules_1215(true).find(|r| r.name == name)
}

/// Current values (defaults unless set).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameRules {
    values: BTreeMap<&'static str, Value>,
    minecart_improvements: bool,
    /// 1.21.5's `spawnChunkRadius` once loaded or set (else the default 2).
    spawn_chunk_radius: Option<i32>,
    /// 1.21.5's `allowFireTicksAwayFromPlayer` while fire ticks are off (the radius is 0).
    fire_ticks_away: Option<bool>,
}
impl GameRules {
    pub fn with_features(features: &[String]) -> Self {
        Self {
            minecart_improvements: features.iter().any(|f| f == MINECART_IMPROVEMENTS),
            ..Self::default()
        }
    }
    /// GameRules.copy(enabledFeatures): keep available values, add defaults for
    /// newly enabled rules and discard rules absent from the target feature set.
    pub fn copy_with_features(&self, features: &[String]) -> Self {
        let mut rules = Self::with_features(features);
        for (&name, &value) in &self.values {
            rules.set(name, value);
        }
        rules
    }
    pub fn available_rules(&self) -> impl Iterator<Item = &'static Rule> + use<> {
        available_rules(self.minecart_improvements)
    }
    pub fn get(&self, name: &str) -> Option<Value> {
        let r = rule(name)?;
        if r.name == MAX_MINECART_SPEED.name && !self.minecart_improvements {
            return None;
        }
        Some(self.values.get(r.name).copied().unwrap_or(r.default))
    }
    pub fn bool(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Value::Bool(true)))
    }
    /// Parse a network rule value, retaining type and range validation.
    pub fn set_string(&mut self, name: &str, text: &str) -> bool {
        let value = match self.get(name) {
            Some(Value::Bool(_)) => text.parse::<bool>().ok().map(Value::Bool),
            Some(Value::Int(_)) => text.parse::<i32>().ok().map(Value::Int),
            None => None,
        };
        value.is_some_and(|v| self.set(name, v))
    }
    pub fn int(&self, name: &str) -> i32 {
        match self.get(name) {
            Some(Value::Int(v)) => v,
            _ => 0,
        }
    }
    /// Set a rule; false if the name or value type is wrong.
    pub fn set(&mut self, name: &str, value: Value) -> bool {
        let Some(r) = rule(name).filter(|r| self.get(r.name).is_some()) else {
            return false;
        };
        let ok = match (r.default, value) {
            (Value::Bool(_), Value::Bool(_)) => true,
            (Value::Int(_), Value::Int(v)) => (r.min..=r.max).contains(&v),
            _ => false,
        };
        if ok && value == r.default {
            self.values.remove(r.name);
        } else if ok {
            self.values.insert(r.name, value);
        }
        ok
    }
    /// A 1.21.5 rule's value (GameRules.getRule), None when the world lacks it.
    pub fn get_1215(&self, name: &str) -> Option<Value> {
        let r = rule_1215(name)?;
        let radius = || self.int("fire_spread_radius_around_player");
        Some(match r.kind {
            Kind1215::Same(n) => self.get(n)?,
            Kind1215::Not(n) => Value::Bool(!self.bool(n)),
            Kind1215::DoFireTick => Value::Bool(radius() != 0),
            Kind1215::FireTicksAway => Value::Bool(match radius() {
                0 => self.fire_ticks_away.unwrap_or(false),
                r => r < 0,
            }),
            Kind1215::SpawnChunkRadius => Value::Int(self.spawn_chunk_radius.unwrap_or(2)),
        })
    }
    /// Sets a 1.21.5 rule (`Value.setFromArgument`: no range check beyond the argument's);
    /// returns the Horizon rule that changed, if any, for its callbacks.
    pub fn set_1215(&mut self, name: &str, value: Value) -> Option<&'static Rule> {
        let r = rule_1215(name)?;
        let fire = |rules: &mut Self, on: bool, away: bool| {
            rules.fire_ticks_away = (!on).then_some(away);
            let radius = match (on, away) {
                (false, _) => 0,
                (true, true) => -1,
                (true, false) => 128,
            };
            rules.set_unchecked("fire_spread_radius_around_player", Value::Int(radius));
            rule("fire_spread_radius_around_player")
        };
        let on = |rules: &Self, n: &str| matches!(rules.get_1215(n), Some(Value::Bool(true)));
        match (r.kind, value) {
            (Kind1215::Same(n), v) => {
                self.set_unchecked(n, v);
                rule(n)
            }
            (Kind1215::Not(n), Value::Bool(b)) => {
                self.set_unchecked(n, Value::Bool(!b));
                rule(n)
            }
            (Kind1215::DoFireTick, Value::Bool(b)) => {
                let away = on(self, "allowFireTicksAwayFromPlayer");
                fire(self, b, away)
            }
            (Kind1215::FireTicksAway, Value::Bool(away)) => {
                let ticking = on(self, "doFireTick");
                fire(self, ticking, away)
            }
            (Kind1215::SpawnChunkRadius, Value::Int(v)) => {
                self.spawn_chunk_radius = Some(v);
                None
            }
            _ => None,
        }
    }
    /// [`GameRules::set`] checking only the value's type: 1.21.5's integer rules take any int.
    pub fn set_unchecked(&mut self, name: &str, value: Value) -> bool {
        let Some(r) = rule(name).filter(|r| self.get(r.name).is_some()) else {
            return false;
        };
        let ok = matches!(
            (r.default, value),
            (Value::Bool(_), Value::Bool(_)) | (Value::Int(_), Value::Int(_))
        );
        if ok && value == r.default {
            self.values.remove(r.name);
        } else if ok {
            self.values.insert(r.name, value);
        }
        ok
    }
    /// Every rule's value by name without namespace, as `save::Level` holds
    /// them (booleans as 0 or 1).
    pub fn by_name(&self) -> BTreeMap<String, i32> {
        self.available_rules()
            .map(|r| {
                let v = match self.values.get(r.name).copied().unwrap_or(r.default) {
                    Value::Bool(b) => i32::from(b),
                    Value::Int(i) => i,
                };
                (r.name.to_owned(), v)
            })
            .collect()
    }
    /// GameRuleMap codec: `{data: {"minecraft:<rule>": value...}, DataVersion}`.
    pub fn to_nbt(&self) -> NamedTag {
        let data: Vec<(horizon_world::nbt::JavaString, Tag)> = self
            .available_rules()
            .map(|r| {
                let v = self.values.get(r.name).copied().unwrap_or(r.default);
                let tag = match v {
                    Value::Bool(b) => Tag::Byte(i8::from(b)),
                    Value::Int(i) => Tag::Int(i),
                };
                (
                    horizon_world::nbt::JavaString::from(format!("minecraft:{}", r.name).as_str()),
                    tag,
                )
            })
            .collect();
        let mut data = data;
        // 1.21.5's rules without a 26.3 counterpart, by their 1.21.5 ids (`level_parts`
        // writes them back into level.dat).
        if let Some(r) = self.spawn_chunk_radius {
            data.push(("spawnChunkRadius".into(), Tag::Int(r)));
        }
        if let Some(away) = self.fire_ticks_away {
            data.push((
                "allowFireTicksAwayFromPlayer".into(),
                Tag::Byte(i8::from(away)),
            ));
        }
        NamedTag {
            name: "".into(),
            tag: Tag::compound([
                ("data", Tag::compound(data)),
                ("DataVersion", Tag::Int(DATA_VERSION)),
            ]),
        }
    }
    pub fn from_nbt(root: &Tag) -> Self {
        Self::from_nbt_with_features(root, &[])
    }
    pub fn from_nbt_with_features(root: &Tag, features: &[String]) -> Self {
        let mut rules = Self::with_features(features);
        let Some(data) = root.get("data") else {
            return rules;
        };
        if let Some(Tag::Int(r)) = data.get("spawnChunkRadius") {
            rules.spawn_chunk_radius = Some(*r);
        }
        if let Some(Tag::Byte(b)) = data.get("allowFireTicksAwayFromPlayer") {
            rules.fire_ticks_away = Some(*b != 0);
        }
        for r in rules.available_rules() {
            let key = format!("minecraft:{}", r.name);
            let value = data.get(&key).or_else(|| data.get(r.name));
            match (r.default, value) {
                (Value::Bool(_), Some(Tag::Byte(v))) => {
                    rules.set(r.name, Value::Bool(*v != 0));
                }
                (Value::Int(_), Some(Tag::Int(v))) => {
                    rules.set(r.name, Value::Int(*v));
                }
                _ => {}
            }
        }
        rules
    }
    /// The world's level.dat `GameRules` (1.21.5's string values), in 26.3's rules.
    pub fn load(world: &Path) -> Self {
        Self::load_with_features(world, &[])
    }
    pub fn load_with_features(world: &Path, features: &[String]) -> Self {
        let Some(level) = read_level(world) else {
            return Self::with_features(features);
        };
        let Some(rules) = level
            .get("Data")
            .and_then(|d| level_parts::read(d, level_parts::Part::GameRules))
        else {
            return Self::with_features(features);
        };
        Self::from_nbt_with_features(&Tag::compound([("data", rules)]), features)
    }
    /// Writes the rules into the world's level.dat (keeping its other keys and
    /// 1.21.5's rules 26.3 has no counterpart for).
    pub fn save(&self, world: &Path) -> crate::Result<()> {
        let mut level = read_level(world)
            .unwrap_or_else(|| Tag::compound([("Data", Tag::Compound(Default::default()))]));
        let rules = self
            .to_nbt()
            .tag
            .get("data")
            .cloned()
            .unwrap_or(Tag::Compound(Default::default()));
        if let Tag::Compound(root) = &mut level {
            let data = root
                .entry("Data".into())
                .or_insert_with(|| Tag::Compound(Default::default()));
            level_parts::write(data, level_parts::Part::GameRules, &rules);
        }
        fs::create_dir_all(world)?;
        let bytes = nbt::write_named(
            &NamedTag {
                name: "".into(),
                tag: level,
            },
            Limits::default(),
        )
        .map_err(|e| e.to_string())?;
        fs::write(world.join("level.dat"), Compression::Gzip.encode(&bytes)?)?;
        Ok(())
    }
}

fn read_level(world: &Path) -> Option<Tag> {
    let bytes = fs::read(world.join("level.dat")).ok()?;
    let raw = Compression::Gzip.decode(&bytes, 64 << 20).ok()?;
    Some(nbt::read_named(&raw, Limits::default()).ok()?.0.tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_values_validate_rule_names_types_and_bounds() {
        let mut rules = GameRules::default();
        assert!(rules.set_string("minecraft:keep_inventory", "true"));
        assert!(rules.bool("keep_inventory"));
        assert!(!rules.set_string("minecraft:keep_inventory", "1"));
        assert!(rules.bool("keep_inventory"));
        assert!(rules.set_string("minecraft:random_tick_speed", "7"));
        assert_eq!(rules.int("random_tick_speed"), 7);
        assert!(!rules.set_string("minecraft:random_tick_speed", "-1"));
        assert!(!rules.set_string("minecraft:random_tick_speed", "999999999999"));
        assert!(!rules.set_string("minecraft:unknown", "true"));
        assert!(!rules.set_string("other:keep_inventory", "false"));
        assert_eq!(rules.int("random_tick_speed"), 7);
    }
    #[test]
    fn defaults_bounds_and_round_trip() {
        let mut rules = GameRules::default();
        assert!(rules.bool("advance_time"));
        assert_eq!(rules.int("random_tick_speed"), 3);
        assert!(!rules.set("random_tick_speed", Value::Bool(true)));
        assert!(!rules.set("max_snow_accumulation_height", Value::Int(9)));
        assert!(rules.set("keep_inventory", Value::Bool(true)));
        assert!(rules.set("minecraft:random_tick_speed", Value::Int(10)));
        let back = GameRules::from_nbt(&rules.to_nbt().tag);
        assert_eq!(back, rules);
        assert!(back.bool("keep_inventory"));
        let dir = std::env::temp_dir().join(format!("horizon-gamerules-{}", std::process::id()));
        rules.save(&dir).unwrap();
        assert_eq!(GameRules::load(&dir), rules);
        let _ = fs::remove_dir_all(dir);
    }
}
