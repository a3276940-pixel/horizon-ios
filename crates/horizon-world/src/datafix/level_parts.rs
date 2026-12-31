//! What 1.21.5 keeps in level.dat's `Data` and 26.x saves as files of their own
//! (`data/minecraft/weather.dat`, `world_clocks.dat`, ... since 4772's
//! `LevelDatToSavedDataFileFix`). Horizon's code reads and writes these in 26.3's
//! form; a 1.21.5 world holds them in level.dat. [`read`] is 26.x's own upgrade
//! (the Level fixes up to 4771, then the saved data's to 26.3); [`write`] undoes
//! it, field by field, into 1.21.5's keys (PrimaryLevelData.setTagData).
use super::dynamic::{
    as_bool, as_double, as_int, as_long, as_str, boolean, remove, rename, set, stream, string,
};
use super::fixes_c::{Conv, GAME_RULES};
use super::schema::Ty;
use super::{CURRENT, update};
use crate::nbt::Tag;

/// The version of `LevelDatToSavedDataFileFix`, which moves the parts out.
const SPLIT: i32 = 4772;
/// The version Horizon's code reads them in (26.3).
const HORIZON: i32 = 5023;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Weather,
    WorldClocks,
    GameRules,
    WorldGenSettings,
    /// The Overworld's border (1.21.5 has one, the Nether's follows it scaled).
    WorldBorder,
    DragonFight,
    CustomBossEvents,
    ScheduledEvents,
    WanderingTrader,
}

impl Part {
    /// The key the Level fixes up to 4771 leave the part under, and its saved data type.
    fn split(self) -> (&'static str, Ty) {
        match self {
            Part::Weather => ("weather_data", Ty::SavedWeather),
            Part::WorldClocks => ("world_clocks", Ty::SavedWorldClocks),
            Part::GameRules => ("game_rules", Ty::SavedGameRules),
            Part::WorldGenSettings => ("world_gen_settings", Ty::SavedWorldGenSettings),
            Part::WorldBorder => ("world_border", Ty::SavedWorldBorder),
            Part::DragonFight => ("dragon_fight", Ty::SavedEnderDragonFight),
            Part::CustomBossEvents => ("CustomBossEvents", Ty::SavedCustomBossEvents),
            Part::ScheduledEvents => ("scheduled_events", Ty::SavedScheduledEvents),
            Part::WanderingTrader => ("wandering_trader_migration_data", Ty::SavedWanderingTrader),
        }
    }
    /// The 1.21.5 keys of `Data` the part is made of.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Part::Weather => &[
                "clearWeatherTime",
                "rainTime",
                "thunderTime",
                "raining",
                "thundering",
            ],
            Part::WorldClocks => &["DayTime"],
            Part::GameRules => &["GameRules"],
            Part::WorldGenSettings => &["WorldGenSettings"],
            Part::WorldBorder => &[
                "BorderCenterX",
                "BorderCenterZ",
                "BorderSize",
                "BorderSizeLerpTime",
                "BorderSizeLerpTarget",
                "BorderSafeZone",
                "BorderDamagePerBlock",
                "BorderWarningBlocks",
                "BorderWarningTime",
            ],
            Part::DragonFight => &["DragonFight"],
            Part::CustomBossEvents => &["CustomBossEvents"],
            Part::ScheduledEvents => &["ScheduledEvents"],
            Part::WanderingTrader => &["WanderingTraderSpawnDelay", "WanderingTraderSpawnChance"],
        }
    }
}

/// Whether 1.21.5's `Data` holds the part (the fixes make some from defaults).
pub fn has(data: &Tag, part: Part) -> bool {
    part.keys().iter().any(|k| data.get(k).is_some())
}

/// The part of 1.21.5's level.dat `Data` in 26.3's form: what 26.3 reads from
/// its own file after upgrading this level.dat. `None` when `Data` lacks it.
pub fn read(data: &Tag, part: Part) -> Option<Tag> {
    if !has(data, part) {
        return None;
    }
    let mut level = data.clone();
    remove(&mut level, "Player");
    let from = as_int(level.get("DataVersion"), CURRENT).min(CURRENT);
    update(Ty::Level, &mut level, from, SPLIT - 1);
    let (key, ty) = part.split();
    let value = remove(&mut level, key)?;
    // The saved data's fixes see the file: `{data: ..., DataVersion}`.
    let mut file = Tag::compound([("data", value), ("DataVersion", Tag::Int(SPLIT))]);
    update(ty, &mut file, SPLIT, HORIZON);
    let mut value = remove(&mut file, "data")?;
    if part == Part::GameRules
        && let Some(rules) = data.get("GameRules")
    {
        // 1.21.5's rules 26.3 lacks (GameRules keeps them for the game rule command).
        // (the default 2 stays implicit).
        let radius = rules.get("spawnChunkRadius").and_then(|t| as_str(Some(t)));
        if let Some(r) = radius.and_then(|r| r.parse::<i32>().ok()).filter(|r| *r != 2) {
            set(&mut value, "spawnChunkRadius", Tag::Int(r));
        }
        let fire = rules.get("doFireTick").and_then(|t| as_str(Some(t)));
        if fire.as_deref() == Some("false")
            && let Some(away) = rules
                .get("allowFireTicksAwayFromPlayer")
                .and_then(|t| as_str(Some(t)))
        {
            set(
                &mut value,
                "allowFireTicksAwayFromPlayer",
                Tag::Byte(i8::from(away == "true")),
            );
        }
    }
    if part == Part::WorldBorder {
        // 1.21.5 counts the warning in seconds (an int read from a double), 26.3 in
        // ticks: 26.x's own conversion (4657) predates the file and never sees it.
        let seconds = as_int(value.get("warning_time"), 15);
        set(
            &mut value,
            "warning_time",
            Tag::Int(seconds.wrapping_mul(20)),
        );
    }
    Some(value)
}

/// Writes `value`, the part in 26.3's form, into 1.21.5's `Data`, keeping the
/// keys 26.3 has no place for (1.21.5's own game rules, the trader's id).
pub fn write(data: &mut Tag, part: Part, value: &Tag) {
    let d = |t: &Tag, k: &str, def: f64| Tag::Double(as_double(t.get(k), def).to_bits());
    match part {
        Part::Weather => {
            for (old, new) in [
                ("clearWeatherTime", "clear_weather_time"),
                ("rainTime", "rain_time"),
                ("thunderTime", "thunder_time"),
            ] {
                set(data, old, Tag::Int(as_int(value.get(new), 0)));
            }
            for k in ["raining", "thundering"] {
                set(data, k, boolean(as_bool(value.get(k), false)));
            }
        }
        Part::WorldClocks => {
            if let Some(ticks) = value
                .get("minecraft:overworld")
                .and_then(|c| c.get("total_ticks"))
            {
                set(data, "DayTime", Tag::Long(as_long(Some(ticks), 0)));
            }
        }
        Part::GameRules => {
            let mut rules = match data.get("GameRules") {
                Some(r @ Tag::Compound(_)) => r.clone(),
                _ => Tag::Compound(Default::default()),
            };
            write_game_rules(&mut rules, value);
            set(data, "GameRules", rules);
        }
        Part::WorldGenSettings => {
            let mut s = value.clone();
            rename(&mut s, "generate_structures", "generate_features");
            set(data, "WorldGenSettings", s);
        }
        Part::WorldBorder => {
            set(data, "BorderCenterX", d(value, "center_x", 0.0));
            set(data, "BorderCenterZ", d(value, "center_z", 0.0));
            set(data, "BorderSize", d(value, "size", 5.999997E7));
            set(
                data,
                "BorderSizeLerpTime",
                Tag::Long(as_long(value.get("lerp_time"), 0)),
            );
            set(data, "BorderSizeLerpTarget", d(value, "lerp_target", 0.0));
            set(data, "BorderSafeZone", d(value, "safe_zone", 5.0));
            set(
                data,
                "BorderDamagePerBlock",
                d(value, "damage_per_block", 0.2),
            );
            set(
                data,
                "BorderWarningBlocks",
                Tag::Double(f64::from(as_int(value.get("warning_blocks"), 5)).to_bits()),
            );
            // 26.x counts the warning in ticks (4657), 1.21.5 in seconds.
            set(
                data,
                "BorderWarningTime",
                Tag::Double((f64::from(as_int(value.get("warning_time"), 300)) / 20.0).to_bits()),
            );
        }
        Part::DragonFight => {
            let mut fight = Tag::Compound(Default::default());
            for (new, old) in [
                ("needs_state_scanning", "NeedsStateScanning"),
                ("dragon_killed", "DragonKilled"),
                ("previously_killed", "PreviouslyKilled"),
            ] {
                let default = new == "needs_state_scanning";
                set(&mut fight, old, boolean(as_bool(value.get(new), default)));
            }
            // EndDragonFight.Data: IsRespawning is written only when true.
            if value.get("respawn_stage").is_some() {
                set(&mut fight, "IsRespawning", boolean(true));
            }
            for (new, old) in [
                ("dragon_uuid", "Dragon"),
                ("exit_portal_location", "ExitPortalLocation"),
                ("gateways", "Gateways"),
            ] {
                if let Some(v) = value.get(new) {
                    set(&mut fight, old, v.clone());
                }
            }
            set(data, "DragonFight", fight);
        }
        Part::CustomBossEvents => set(data, "CustomBossEvents", value.clone()),
        Part::ScheduledEvents => {
            let events = stream(value.get("events"))
                .into_iter()
                .map(|mut e| {
                    rename(&mut e, "id", "Name");
                    rename(&mut e, "trigger_time", "TriggerTime");
                    if let Some(mut c) = remove(&mut e, "callback") {
                        rename(&mut c, "type", "Type");
                        rename(&mut c, "id", "Name");
                        set(&mut e, "Callback", c);
                    }
                    e
                })
                .collect();
            set(data, "ScheduledEvents", Tag::List(events));
        }
        Part::WanderingTrader => {
            set(
                data,
                "WanderingTraderSpawnDelay",
                Tag::Int(as_int(value.get("spawn_delay"), 24000)),
            );
            set(
                data,
                "WanderingTraderSpawnChance",
                Tag::Int(as_int(value.get("spawn_chance"), 25)),
            );
        }
    }
}

/// 1.21.5's game rules (GameRules, without the experimental `minecartMaxSpeed`,
/// which is kept only when the world has it).
const RULES_1215: &[&str] = &[
    "announceAdvancements",
    "blockExplosionDropDecay",
    "commandBlockOutput",
    "commandModificationBlockLimit",
    "disableElytraMovementCheck",
    "disablePlayerMovementCheck",
    "disableRaids",
    "doDaylightCycle",
    "doEntityDrops",
    "doImmediateRespawn",
    "doInsomnia",
    "doLimitedCrafting",
    "doMobLoot",
    "doMobSpawning",
    "doPatrolSpawning",
    "doTileDrops",
    "doTraderSpawning",
    "doVinesSpread",
    "doWardenSpawning",
    "doWeatherCycle",
    "drowningDamage",
    "enderPearlsVanishOnDeath",
    "fallDamage",
    "fireDamage",
    "forgiveDeadPlayers",
    "freezeDamage",
    "globalSoundEvents",
    "keepInventory",
    "lavaSourceConversion",
    "logAdminCommands",
    "maxCommandChainLength",
    "maxCommandForkCount",
    "maxEntityCramming",
    "mobExplosionDropDecay",
    "mobGriefing",
    "naturalRegeneration",
    "playersNetherPortalCreativeDelay",
    "playersNetherPortalDefaultDelay",
    "playersSleepingPercentage",
    "projectilesCanBreakBlocks",
    "randomTickSpeed",
    "reducedDebugInfo",
    "sendCommandFeedback",
    "showDeathMessages",
    "snowAccumulationHeight",
    "spawnRadius",
    "spectatorsGenerateChunks",
    "tntExplodes",
    "tntExplosionDropDecay",
    "universalAnger",
    "waterSourceConversion",
];

/// 26.3's `{minecraft:<rule>: value}` as 1.21.5's string values
/// (GameRules.createTag), the inverse of 4658's `GameRuleRegistryFix`.
fn write_game_rules(rules: &mut Tag, value: &Tag) {
    for (old, new, conv) in GAME_RULES {
        let known =
            RULES_1215.contains(old) || (*old == "minecartMaxSpeed" && rules.get(old).is_some());
        let Some(v) = value.get(new).filter(|_| known) else {
            continue;
        };
        let text = match conv {
            Conv::Bool => as_bool(Some(v), false).to_string(),
            Conv::NotBool => (!as_bool(Some(v), false)).to_string(),
            Conv::Int(..) => as_int(Some(v), 0).to_string(),
        };
        set(rules, old, string(&text));
    }
    // 26.x's fire spread radius: 0 is no fire tick, -1 any distance, else near players
    // (with fire ticks off, `allowFireTicksAwayFromPlayer` as the game rule command left it).
    let radius = as_int(value.get("minecraft:fire_spread_radius_around_player"), 128);
    set(rules, "doFireTick", string(&(radius != 0).to_string()));
    let away = match value.get("allowFireTicksAwayFromPlayer") {
        Some(t) if radius == 0 => as_bool(Some(t), false),
        _ => radius < 0,
    };
    set(
        rules,
        "allowFireTicksAwayFromPlayer",
        string(&away.to_string()),
    );
    match value.get("spawnChunkRadius") {
        Some(t) => set(
            rules,
            "spawnChunkRadius",
            string(&as_int(Some(t), 2).to_string()),
        ),
        None if rules.get("spawnChunkRadius").is_none() => {
            set(rules, "spawnChunkRadius", string("2"))
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level() -> Tag {
        Tag::compound([
            ("DataVersion", Tag::Int(4325)),
            ("clearWeatherTime", Tag::Int(119950)),
            ("rainTime", Tag::Int(1)),
            ("thunderTime", Tag::Int(1)),
            ("raining", Tag::Byte(0)),
            ("thundering", Tag::Byte(0)),
            ("DayTime", Tag::Long(58284)),
            ("Time", Tag::Long(126794)),
            ("BorderCenterX", Tag::Double(0f64.to_bits())),
            ("BorderCenterZ", Tag::Double(0f64.to_bits())),
            ("BorderSize", Tag::Double(10000f64.to_bits())),
            ("BorderSizeLerpTime", Tag::Long(0)),
            ("BorderSizeLerpTarget", Tag::Double(10000f64.to_bits())),
            ("BorderSafeZone", Tag::Double(5f64.to_bits())),
            ("BorderDamagePerBlock", Tag::Double(0.2f64.to_bits())),
            ("BorderWarningBlocks", Tag::Double(5f64.to_bits())),
            ("BorderWarningTime", Tag::Double(15f64.to_bits())),
            (
                "GameRules",
                Tag::compound([
                    ("keepInventory", string("true")),
                    ("disableRaids", string("false")),
                    ("randomTickSpeed", string("7")),
                    ("doFireTick", string("true")),
                    ("allowFireTicksAwayFromPlayer", string("false")),
                    ("spawnChunkRadius", string("4")),
                ]),
            ),
            (
                "DragonFight",
                Tag::compound([
                    ("NeedsStateScanning", Tag::Byte(1)),
                    ("DragonKilled", Tag::Byte(0)),
                    ("PreviouslyKilled", Tag::Byte(0)),
                    ("Gateways", Tag::List(vec![Tag::Int(12), Tag::Int(5)])),
                ]),
            ),
            ("WanderingTraderSpawnDelay", Tag::Int(18000)),
            ("WanderingTraderSpawnChance", Tag::Int(75)),
            (
                "ScheduledEvents",
                Tag::List(vec![Tag::compound([
                    ("TriggerTime", Tag::Long(200)),
                    ("Name", string("minecraft:f")),
                    (
                        "Callback",
                        Tag::compound([
                            ("Type", string("function")),
                            ("Name", string("minecraft:f")),
                        ]),
                    ),
                ])]),
            ),
        ])
    }

    /// Every part read the 26.x way and written back gives 1.21.5's keys again.
    #[test]
    fn parts_go_back_to_the_level_keys() {
        let original = level();
        for part in [
            Part::Weather,
            Part::WorldClocks,
            Part::GameRules,
            Part::WorldBorder,
            Part::DragonFight,
            Part::ScheduledEvents,
            Part::WanderingTrader,
        ] {
            let value = read(&original, part).unwrap_or_else(|| panic!("{part:?}"));
            let mut out = Tag::Compound(Default::default());
            if part == Part::GameRules {
                set(
                    &mut out,
                    "GameRules",
                    original.get("GameRules").unwrap().clone(),
                );
            }
            write(&mut out, part, &value);
            for k in part.keys() {
                assert_eq!(out.get(k), original.get(k), "{part:?} {k}");
            }
        }
        assert!(read(&original, Part::CustomBossEvents).is_none());
    }

    #[test]
    fn game_rules_read_in_26_3_names() {
        let rules = read(&level(), Part::GameRules).unwrap();
        assert_eq!(rules.get("minecraft:keep_inventory"), Some(&Tag::Byte(1)));
        assert_eq!(rules.get("minecraft:raids"), Some(&Tag::Byte(1)));
        assert_eq!(rules.get("minecraft:random_tick_speed"), Some(&Tag::Int(7)));
    }
}
