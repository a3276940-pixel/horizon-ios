//! Carpet's rules for the dedicated server: the rule table, `carpet.conf`, the `/carpet`
//! command with Carpet 1.4.169's replies, and the mapping to [`ActiveRules`].
//!
//! Source of everything below (decompiled, `horizon-1.21.5-data/modsrc`):
//!
//! - rules, descriptions, categories, options, validators: Carpet 1.4.169
//!   (`carpet/src/CarpetSettings.java`; `StackableShulkerBoxValidator`, `ViewDistanceValidator`,
//!   `SimulationDistanceValidator`, `CarpetPermissionLevel`), `Validators.CommandLevel` for the
//!   rules in the `command` category;
//! - `opPlayerNoCheat`, `optimizedFastEntityMovement`, `optimizedHardHitBoxEntityCollision`,
//!   `dustTrapdoorReintroduced`, `commandLifeTime`, `lifeTimeTrackerConsidersMobcap`,
//!   `HUDLoggerUpdateInterval`, `syncServerMsptMetricsData`, `tiscmNetworkProtocol`: Carpet
//!   TIS Addition 1.71.1 (`CarpetTISAdditionSettings`, `TISCMProtocolRuleListener`, texts
//!   from its `en_us`, plus its `SettingsMigration` and rule-disabling notes), which also
//!   adds the `Carpet TIS Addition version:` line;
//! - ShulkerFix 1.7.4's seven rules (`ShulkerFixSettings`, texts from `shulkerfix/lang/en_us.json`);
//! - `/carpet`, `carpet.conf`: `carpet.api.settings.SettingsManager`, `ParsedRule`, `Validator`,
//!   `RuleHelper`, `Messenger`, `Translations`.
//!
//! Which rules exist depends on the enabled modules ([`Modules`]): a rule of a module that is
//! off is an unknown rule, as with the mod not installed. Only the rules this server uses are
//! here; every other Carpet rule is unknown (the conf warns, as Carpet does for a bad name).

use std::collections::HashMap;

use crate::active::ActiveRules;
use crate::messenger::{Field, Message, c};
use crate::shulker_fix::{self, SignalMode};

pub const CARPET_VERSION: &str = "1.4.169+v250325";
pub const TIS_VERSION: &str = "1.71.1";
const FANCY_NAME: &str = "Carpet Mod";

/// Which mods' rules are registered (`horizon-server-mods` in server.properties).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modules {
    pub carpet: bool,
    pub carpet_tis: bool,
    pub shulkerfix: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    Core,
    CarpetTis,
    ShulkerFix,
}

impl Modules {
    fn has(self, m: Module) -> bool {
        match m {
            Module::Core => self.carpet,
            Module::CarpetTis => self.carpet_tis,
            Module::ShulkerFix => self.shulkerfix,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Str,
}

/// A rule's own validator (`@Rule(validators = ...)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    None,
    Stackable,
    Distance(&'static str),
    CarpetPermission,
    /// TIS's `PositiveNumber` validator: an Int rule must be greater than 0.
    PositiveNumber,
}

/// Why a rule is disabled: TIS rule-disabling (`@Rule(…, disabled = …)`), shown as a note
/// at the top of the rule's menu instead of the rule being usable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisabledNote {
    pub message: &'static str,
    pub reasons: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct RuleDef {
    pub name: &'static str,
    pub module: Module,
    pub desc: &'static str,
    pub extra: &'static [&'static str],
    pub categories: &'static [&'static str],
    pub options: &'static [&'static str],
    pub strict: bool,
    pub kind: Kind,
    pub default: &'static str,
    check: Check,
    /// `<manager>.rule.<name>.name` exists: the menu shows `Name (rule)`.
    tr_name: Option<&'static str>,
    /// Set when the rule is disabled and its menu shows why.
    disabled: Option<DisabledNote>,
}

const BOOL: &[&str] = &["true", "false"];
/// `Validators.CommandLevel.OPTIONS`.
const COMMAND_OPTIONS: &[&str] = &["true", "false", "ops", "0", "1", "2", "3", "4"];

const fn rule(
    name: &'static str,
    module: Module,
    desc: &'static str,
    extra: &'static [&'static str],
    categories: &'static [&'static str],
    kind: Kind,
    default: &'static str,
) -> RuleDef {
    RuleDef {
        name,
        module,
        desc,
        extra,
        categories,
        options: if matches!(kind, Kind::Bool) {
            BOOL
        } else {
            &[]
        },
        strict: true,
        kind,
        default,
        check: Check::None,
        tr_name: None,
        disabled: None,
    }
}

const fn with_options(mut r: RuleDef, options: &'static [&'static str], strict: bool) -> RuleDef {
    r.options = options;
    r.strict = strict;
    r
}
const fn with_check(mut r: RuleDef, check: Check) -> RuleDef {
    r.check = check;
    r
}
const fn named(mut r: RuleDef, name: &'static str) -> RuleDef {
    r.tr_name = Some(name);
    r
}

use Kind::{Bool, Int, Str};
use Module::{CarpetTis, Core, ShulkerFix};

static RULES: &[RuleDef] = &[
    // Carpet 1.4.169
    with_check(
        with_options(
            rule(
                "carpetCommandPermissionLevel",
                Core,
                "Carpet command permission level. Can only be set via .conf file",
                &[],
                &["creative"],
                Str,
                "ops",
            ),
            &["ops", "2", "4"],
            true,
        ),
        Check::CarpetPermission,
    ),
    with_check(
        with_options(
            rule(
                "stackableShulkerBoxes",
                Core,
                "Empty shulker boxes can stack when thrown on the ground.",
                &[".. or when manipulated inside the inventories"],
                &["survival", "feature"],
                Str,
                "false",
            ),
            &["false", "true", "16"],
            false,
        ),
        Check::Stackable,
    ),
    rule(
        "fastRedstoneDust",
        Core,
        "Lag optimizations for redstone dust",
        &[
            "by Theosib",
            ".. also fixes some locational behaviours or vanilla redstone MC-11193",
            "so behaviour of locational vanilla contraptions is not guaranteed",
        ],
        &["experimental", "optimization"],
        Bool,
        "false",
    ),
    rule(
        "lagFreeSpawning",
        Core,
        "Spawning requires much less CPU and Memory",
        &[],
        &["optimization"],
        Bool,
        "false",
    ),
    with_options(
        rule(
            "commandLog",
            Core,
            "Enables /log command to monitor events via chat and overlays",
            &[],
            &["command"],
            Str,
            "true",
        ),
        COMMAND_OPTIONS,
        true,
    ),
    with_options(
        rule(
            "commandPlayer",
            Core,
            "Enables /player command to control/spawn players",
            &[],
            &["command"],
            Str,
            "ops",
        ),
        COMMAND_OPTIONS,
        true,
    ),
    with_check(
        with_options(
            rule(
                "viewDistance",
                Core,
                "Changes the view distance of the server.",
                &["Set to 0 to not override the value in server settings."],
                &["creative"],
                Int,
                "0",
            ),
            &["0", "12", "16", "32"],
            false,
        ),
        Check::Distance("view distance"),
    ),
    with_check(
        with_options(
            rule(
                "simulationDistance",
                Core,
                "Changes the simulation distance of the server.",
                &["Set to 0 to not override the value in server settings."],
                &["creative"],
                Int,
                "0",
            ),
            &["0", "12", "16", "32"],
            false,
        ),
        Check::Distance("simulation distance"),
    ),
    rule(
        "hopperCounters",
        Core,
        "hoppers pointing to wool will count items passing through them",
        &[
            "Enables /counter command, and actions while placing red and green carpets on wool blocks",
            "Use /counter <color?> reset to reset the counter, and /counter <color?> to query",
            "In survival, place green carpet on same color wool to query, red to reset the counters",
            "Counters are global and shared between players, 16 channels available",
            "Items counted are destroyed, count up to one stack per tick per hopper",
        ],
        &["command", "creative", "feature"],
        Bool,
        "false",
    ),
    rule(
        "allowSpawningOfflinePlayers",
        Core,
        "Spawn offline players in online mode if online-mode player with specified name does not exist",
        &[],
        &["command"],
        Bool,
        "true",
    ),
    rule(
        "allowListingFakePlayers",
        Core,
        "Allows listing fake players on the multiplayer screen",
        &[],
        &["command"],
        Bool,
        "false",
    ),
    with_options(
        rule(
            "defaultLoggers",
            Core,
            "sets these loggers in their default configurations for all new players",
            &["use csv, like 'tps,mobcaps' for multiple loggers, none for nothing"],
            &["creative", "survival"],
            Str,
            "none",
        ),
        &["none", "tps", "mobcaps,tps"],
        false,
    ),
    // Carpet TIS Addition 1.71.1
    named(
        rule(
            "dustTrapdoorReintroduced",
            CarpetTis,
            "Reintroduced the dust-trapdoor instant update looper",
            &[
                "This rule actually does the following two things:",
                "1. Makes opened trapdoors unable to redirect redstone dust (reintroducing the behavior before mc1.20)",
                "2. Makes redstone dust ignore state updates from below (reintroducing the behavior before mc1.20.3)",
            ],
            &["TIS", "feature", "porting"],
            Bool,
            "false",
        ),
        "dustTrapdoorReintroduced",
    ),
    named(
        rule(
            "opPlayerNoCheat",
            CarpetTis,
            "Disable some command to prevent accidentally cheating",
            &["Affects command list: /gamemode, /tp, /teleport, /give, /setblock, /summon"],
            &["TIS", "survival", "command"],
            Bool,
            "false",
        ),
        "opPlayerNoCheat",
    ),
    named(
        rule(
            "optimizedFastEntityMovement",
            CarpetTis,
            "Optimize fast entity movement by only checking block collisions on current moving axis",
            &[
                "Inspired by the fastMovingEntityOptimization rule in carpetmod112",
                "Use with rule optimizedTNT to greatly improve performance in cannons",
            ],
            &["TIS", "optimization", "experimental"],
            Bool,
            "false",
        ),
        "optimizedFastEntityMovement",
    ),
    named(
        rule(
            "optimizedHardHitBoxEntityCollision",
            CarpetTis,
            "Optimize entity colliding with entities with hard hit box",
            &[
                "It uses an extra separate list to store entities, that have a hard hit box including boat and shulker, in a chunk",
                "It reduces quite a lot of unnecessary iterating when an entity is moving and trying to search entities with hard hit box on the way,since the world is always not filled with boats and shulkers",
                "Enable it before loading the chunk to make it work. ~20% performance boost in portal mob farms",
                "Might not work with other mods that add new entities",
                "Known conflicted mods: async",
            ],
            &["TIS", "optimization", "experimental"],
            Bool,
            "false",
        ),
        "optimizedHardHitBoxEntityCollision",
    ),
    named(
        with_options(
            rule(
                "commandLifeTime",
                CarpetTis,
                "Enables /lifetime command to track entity lifetime and so on",
                &["Useful for mob farm debugging etc."],
                &["TIS", "command"],
                Str,
                "true",
            ),
            COMMAND_OPTIONS,
            true,
        ),
        "commandLifeTime",
    ),
    named(
        rule(
            "lifeTimeTrackerConsidersMobcap",
            CarpetTis,
            "Strategy for lifetime tracker to deal with mob that doesn't count towards mobcap",
            &[
                "true: Don't track mobs that don't count towards mobcap, and treat mobs as removal as soon as they don't affect mobcap e.g. right when they pick up some items. Good for mob farm designing",
                "false: Tracks everything it can track and mark mobs as removal when they actually get removed. Good for raid testing or non-mobfarms",
            ],
            &["TIS", "creative"],
            Bool,
            "true",
        ),
        "lifeTimeTrackerConsidersMobcap",
    ),
    named(
        with_options(
            rule(
                "HUDLoggerUpdateInterval",
                CarpetTis,
                "Overwrite HUD loggers update interval (gametick)",
                &[],
                &["TIS", "carpet_mod"],
                Int,
                "20",
            ),
            &["1", "5", "20", "100"],
            false,
        ),
        "HUDLoggerUpdateInterval",
    ),
    named(
        rule(
            "syncServerMsptMetricsData",
            CarpetTis,
            "Sync server's mspt metrics data to the client, so players can see that in the debug screen with F3 + ALT",
            &["Carpet TIS Addition is required to be installed on the client"],
            &["TIS", "TISCM_protocol"],
            Bool,
            "false",
        ),
        "syncServerMsptMetricsData",
    ),
    named(
        rule(
            "tiscmNetworkProtocol",
            CarpetTis,
            "The switch of the TISCM network protocol",
            &[],
            &["TIS", "TISCM_protocol"],
            Bool,
            "false",
        ),
        "tiscmNetworkProtocol",
    ),
    named(
        with_options(
            rule(
                "commandSpeedTest",
                CarpetTis,
                "Enables /speedtest command for network speed test",
                &[
                    "You can change the maximum allowed test size with rule speedTestCommandMaxTestSize",
                ],
                &["TIS", "command", "TISCM_protocol"],
                Str,
                "false",
            ),
            COMMAND_OPTIONS,
            true,
        ),
        "commandSpeedTest",
    ),
    named(
        with_check(
            with_options(
                rule(
                    "speedTestCommandMaxTestSize",
                    CarpetTis,
                    "The max test size in MiB when using the /speedtest command for network speed test",
                    &[],
                    &["TIS", "command"],
                    Int,
                    "10",
                ),
                &["10", "100", "1024", "10240"],
                false,
            ),
            Check::PositiveNumber,
        ),
        "speedTestCommandMaxTestSize",
    ),
    // ShulkerFix 1.7.4
    named(
        rule(
            "hopperShulkerStacking",
            ShulkerFix,
            "Enables hopper transfers to stack empty shulker boxes when 'stackableShulkerBoxes' rule is enabled.\nIn the default state this rule prevents shulker box stacking for compatibility reasons.",
            &[],
            &["shulkerfix", "intrusive", "bugfix"],
            Bool,
            "false",
        ),
        "Hopper Shulker Box Stacking",
    ),
    named(
        rule(
            "clientShulkerSync",
            ShulkerFix,
            "Fixes displayed shulker amount on vanilla clients. See issue #1899 in Carpet's repo.",
            &[],
            &["shulkerfix", "bugfix", "experimental"],
            Bool,
            "false",
        ),
        "Sync Stacked Shulker Count",
    ),
    named(
        rule(
            "legacyShulkerItemMerging",
            ShulkerFix,
            "Enables shulker box item merging logic Carpet used prior to the 1.20.5 update.\nIt allows partial item merging (i.e. 48 + 32 -> 64 + 16) and resets merging cooldown on every attempt.\nSome contraptions like shulker box colour sorters relied on this behaviour and are broken without this rule.",
            &[],
            &["shulkerfix", "bugfix", "experimental"],
            Bool,
            "false",
        ),
        "Legacy Shulker Item Merging",
    ),
    named(
        rule(
            "hopperCollectSingleShulkers",
            ShulkerFix,
            "Prevents hoppers from picking up a whole item entity stack at once.\nSee also: 'minecartCollectSingleShulkers'.",
            &[],
            &["shulkerfix", "feature", "experimental"],
            Bool,
            "false",
        ),
        "Hoppers Collect Single Shulkers",
    ),
    named(
        rule(
            "minecartCollectSingleShulkers",
            ShulkerFix,
            "Prevents hopper minecarts from picking up a whole item entity stack at once.\nSee also: 'hopperCollectSingleShulkers'.",
            &[],
            &["shulkerfix", "feature", "experimental"],
            Bool,
            "false",
        ),
        "Hopper Minecarts Collect Single Shulkers",
    ),
    named(
        rule(
            "overstackedMinecartSlowdown",
            ShulkerFix,
            "Changes behaviour of hopper and chest minecarts with stacked shulkers.\nWhen enabled, minecarts with overstacked items will receive additional slowdown.\nThis functionality is affected by 'overstackedShulkerSignalStrength', \nwhich when set to 'false' will prevent minecart slowdown as well.",
            &[],
            &["shulkerfix", "feature", "experimental"],
            Bool,
            "true",
        ),
        "Overstacked Minecart Slowdown",
    ),
    named(
        with_options(
            rule(
                "overstackedShulkerSignalStrength",
                ShulkerFix,
                "Changes how stacked shulker boxes affect comparator output:\n- 'true': Shulkers have signal strength of unstackable items, allowing comparator signal up to 897 (AKA OSS/HSS).\n- 'false': Shulkers have signal strength of stackable items, reaching 15 when all slots are full (hoppers won't be able to fill over SS1).\n- 'capped': Shulkers have signal strength of unstackable items, but the resulting output is capped at 15. This implementation preserves overstacked item filters.\n- 'normalized': Any amount of shulkers in a slot is counted as a single unstackable item. This limits the output to signal strength 15 and patches overstacked item filters.",
                &[],
                &["shulkerfix", "intrusive", "bugfix"],
                Str,
                "true",
            ),
            &["true", "false", "capped", "normalized"],
            true,
        ),
        "Overstacked Shulker Signal Strength",
    ),
];

/// Every category of each mod (not only of the rules above), for `Browse categories`.
const CARPET_CATEGORIES: &[&str] = &[
    "bugfix",
    "client",
    "command",
    "creative",
    "dispenser",
    "experimental",
    "feature",
    "optimization",
    "scarpet",
    "survival",
    "tnt",
];
const TIS_CATEGORIES: &[&str] = &[
    "TIS",
    "TISCM_protocol",
    "bugfix",
    "carpet_mod",
    "client",
    "command",
    "creative",
    "dispenser",
    "experimental",
    "feature",
    "logger",
    "optimization",
    "porting",
    "survival",
];
const SHULKERFIX_CATEGORIES: &[&str] = &[
    "shulkerfix",
    "intrusive",
    "bugfix",
    "experimental",
    "feature",
];

/// `carpet.category.<raw>` translations (Carpet's, TIS's and ShulkerFix's `en_us`): a category
/// not listed shows as itself.
fn translated_category(raw: &str) -> &str {
    match raw {
        "tnt" => "TNT",
        "porting" => "Porting",
        "TISCM_protocol" => "TISCM Network Protocol",
        "carpet_mod" => "CARPET MOD",
        "shulkerfix" => "ShulkerFix",
        other => other,
    }
}

/// `String.hashCode()` (UTF-16 code units).
fn java_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)))
}

/// Iteration order of a `java.util.HashSet<String>` after inserting `items` in order
/// (`Collectors.toSet()`): buckets by `(h ^ h >>> 16) & (n - 1)`, the table doubling when
/// more than three quarters full, entries of a bucket in insertion order.
fn hash_set_order<'a>(items: &[&'a str]) -> Vec<&'a str> {
    let index = |s: &str, n: usize| {
        let h = java_hash(s) as u32;
        ((h ^ (h >> 16)) as usize) & (n - 1)
    };
    let mut n = 16usize;
    let mut buckets: Vec<Vec<&str>> = vec![Vec::new(); n];
    let mut size = 0usize;
    for &item in items {
        if buckets.iter().any(|b| b.contains(&item)) {
            continue;
        }
        buckets[index(item, n)].push(item);
        size += 1;
        if size > n * 3 / 4 {
            let old = std::mem::take(&mut buckets);
            n *= 2;
            buckets = vec![Vec::new(); n];
            for b in old {
                for s in b {
                    buckets[index(s, n)].push(s);
                }
            }
        }
    }
    buckets.into_iter().flatten().collect()
}

/// Who runs a command (`CommandSourceStack`), as far as Carpet looks.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub permission: u8,
}

/// `carpet.conf` on disk.
pub trait ConfIo {
    fn read(&mut self) -> Option<String>;
    fn write(&mut self, text: &str);
}

/// A line the server logs while loading `carpet.conf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log {
    /// `"INFO"`, `"WARN"` or `"ERROR"`.
    pub level: &'static str,
    pub text: String,
}

/// A `/carpet` completion: the byte range of the argument text that the suggestions replace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub start: usize,
    pub suggestions: Vec<String>,
}

pub struct Carpet {
    modules: Modules,
    defs: Vec<&'static RuleDef>,
    values: HashMap<&'static str, String>,
    locked: bool,
}

/// What `RuleHelper.toRuleString` shows and `ParsedRule` stores: a canonical text.
fn canonical(kind: Kind, text: &str) -> Option<String> {
    match kind {
        Kind::Bool => match text {
            "true" | "false" => Some(text.to_owned()),
            _ => None,
        },
        Kind::Int => text.parse::<i32>().ok().map(|n| n.to_string()),
        Kind::Str => Some(text.to_owned()),
    }
}

/// TIS `SettingsMigration`: names in `carpet.conf` that were renamed (the old spelling is
/// replaced by the new one when Carpet TIS is on).
fn migrate_rule_name(name: &str) -> &str {
    match name {
        "natualSpawningUse13Heightmap" => "naturalSpawningUse13Heightmap",
        other => other,
    }
}

/// `StringReader.isAllowedInUnquotedString`.
fn word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+')
}

fn red(text: &str) -> Message {
    c([format!("r {text}")])
}

/// What Brigadier says for input that does not fit the command: the error and the context
/// (`...tail<--[HERE]`).
fn syntax_error(input: &str, incomplete: bool) -> Vec<Message> {
    let head = if incomplete {
        "Unknown or incomplete command, see below for error"
    } else {
        "Incorrect argument for command"
    };
    let chars: Vec<char> = input.chars().collect();
    let cut = chars.len().saturating_sub(10);
    let tail: String = chars[cut..].iter().collect();
    vec![
        red(head),
        c([
            format!("r {}{}", if cut > 0 { "..." } else { "" }, tail),
            "ri <--[HERE]".into(),
        ]),
    ]
}

impl Carpet {
    pub fn new(modules: Modules) -> Carpet {
        let mut defs: Vec<&'static RuleDef> =
            RULES.iter().filter(|r| modules.has(r.module)).collect();
        defs.sort_by_key(|r| r.name);
        let values = defs
            .iter()
            .map(|r| (r.name, r.default.to_owned()))
            .collect();
        Carpet {
            modules,
            defs,
            values,
            locked: false,
        }
    }

    pub fn rules(&self) -> &[&'static RuleDef] {
        &self.defs
    }

    pub fn def(&self, name: &str) -> Option<&'static RuleDef> {
        self.defs.iter().copied().find(|r| r.name == name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn locked(&self) -> bool {
        self.locked
    }

    fn value(&self, def: &RuleDef) -> &str {
        &self.values[def.name]
    }

    fn is_default(&self, def: &RuleDef) -> bool {
        self.value(def) == def.default
    }

    /// `RuleHelper.getBooleanValue`.
    fn boolean_value(&self, def: &RuleDef) -> bool {
        let v = self.value(def);
        match def.kind {
            Kind::Bool => v == "true",
            Kind::Int => v.parse::<i32>().is_ok_and(|n| n > 0),
            Kind::Str => false,
        }
    }

    fn translated_name(def: &RuleDef) -> String {
        match def.tr_name {
            Some(tr) => format!("{tr} ({})", def.name),
            None => def.name.to_owned(),
        }
    }

    /// `CommandHelper.canUseCommand(source, carpetCommandPermissionLevel)` and the command not
    /// being locked: whether `/carpet` exists for a source of `permission`.
    pub fn can_use(&self, permission: u8) -> bool {
        if self.locked {
            return false;
        }
        match self
            .values
            .get("carpetCommandPermissionLevel")
            .map_or("ops", String::as_str)
        {
            "true" => true,
            "false" => false,
            "ops" => permission >= 2,
            n @ ("0" | "1" | "2" | "3" | "4") => permission >= n.parse::<u8>().unwrap_or(5),
            _ => false,
        }
    }

    /// `ParsedRule.set(source, text)`: the converter, then the validators in order. Lines the
    /// validators say go to `out`; an `Err` is an `InvalidRuleValueException` (its message, if
    /// it has one, is what `notifySource` prints).
    fn set(
        &mut self,
        def: &'static RuleDef,
        source: Option<Source>,
        input: &str,
        out: &mut Vec<Message>,
    ) -> Result<(), Option<String>> {
        let value = canonical(def.kind, input).ok_or_else(|| {
            Some(
                match def.kind {
                    Kind::Bool => "Invalid boolean value",
                    _ => "Invalid number for rule",
                }
                .to_owned(),
            )
        })?;
        // `Validator.notifyFailure`.
        let fail = |out: &mut Vec<Message>, description: Option<&str>| {
            if source.is_some() {
                out.push(red(&format!("Wrong value for {}: {input}", def.name)));
                if let Some(d) = description {
                    out.push(red(d));
                }
            }
            Err(None)
        };
        if def.strict && !def.options.is_empty() && !def.options.contains(&input) {
            out.push(red(&format!("Valid options: [{}]", def.options.join(", "))));
            return fail(out, None);
        }
        match def.check {
            Check::None => {}
            Check::Stackable => {
                if shulker_fix::parse_stackable_shulker_boxes(&value).is_none() {
                    return fail(
                        out,
                        Some("Value must either be true, false, or a number between 2-64"),
                    );
                }
            }
            Check::Distance(label) => {
                if source.is_some() && self.value(def) != value {
                    let n: i32 = value.parse().unwrap_or(-1);
                    if !(0..=32).contains(&n) {
                        out.push(red(&format!("{label} has to be between 0 and 32")));
                        return fail(
                            out,
                            Some("You must choose a value from 0 (use server settings) to 32"),
                        );
                    }
                }
            }
            Check::CarpetPermission => {
                if source.is_some_and(|s| s.permission < 4) {
                    return fail(
                        out,
                        Some("This setting can only be set by admins with op level 4"),
                    );
                }
            }
            Check::PositiveNumber => {
                if !value.parse::<i32>().is_ok_and(|n| n > 0) {
                    return fail(out, Some("Must be a positive number"));
                }
            }
        }
        // TIS `TISCMProtocolRuleListener` (attached to every `TISCM_protocol` rule): a
        // boolean rule there other than `tiscmNetworkProtocol` turning on while
        // `tiscmNetworkProtocol` is off warns the source (`tiscm_protocol.protocol_not_enabled`
        // in TIS's en_us, shown gray italic).
        if source.is_some()
            && def.kind == Kind::Bool
            && value.as_str() == "true"
            && def.name != "tiscmNetworkProtocol"
            && def.categories.contains(&"TISCM_protocol")
            && self.get("tiscmNetworkProtocol") != Some("true")
        {
            out.push(c([format!(
                "gi [Warning] TISCM network protocol is not enabled. You need to set rule tiscmNetworkProtocol to true to make rule {} work",
                def.name
            )]));
        }
        if source.is_none() || self.value(def) != value {
            self.values.insert(def.name, value);
        }
        Ok(())
    }

    /// `SettingsManager.readSettingsFromConf`: the rules the text sets, in file order, and
    /// whether it is locked; unknown names are logged and dropped.
    fn read_conf(&self, text: &str, log: &mut Vec<Log>) -> (Vec<(String, String)>, bool) {
        let mut rules: Vec<(String, String)> = Vec::new();
        let mut locked = false;
        for line in text.lines() {
            if line.eq_ignore_ascii_case("locked") {
                locked = true;
            }
            let (raw_name, value) = match line.find(char::is_whitespace) {
                Some(_) => {
                    // `line.split("\\s+", 2)`: a leading run of whitespace gives an empty name.
                    let end = line.find(char::is_whitespace).unwrap_or(line.len());
                    let rest = line[end..].trim_start();
                    (&line[..end], rest)
                }
                None => continue,
            };
            if value.is_empty() {
                continue;
            }
            // TIS's `SettingsMigration` applies only when the TIS module is on.
            let name = if self.modules.carpet_tis {
                migrate_rule_name(raw_name)
            } else {
                raw_name
            };
            if (rules.is_empty() && name.starts_with('#')) || value.starts_with('#') {
                continue;
            }
            if self.def(name).is_none() {
                log.push(Log {
                    level: "ERROR",
                    text: format!(
                        "[CM]: {FANCY_NAME} Setting {name} is not a valid rule - ignoring..."
                    ),
                });
            } else if let Some(slot) = rules.iter_mut().find(|(n, _)| n == name) {
                slot.1 = value.to_owned();
            } else {
                rules.push((name.to_owned(), value.to_owned()));
            }
        }
        (rules, locked)
    }

    /// `SettingsManager.loadConfigurationFromConf`: every rule back to its default, then the
    /// conf's (`None`: no file). Returns what Carpet logs.
    pub fn load_conf(&mut self, text: Option<&str>) -> Vec<Log> {
        let mut log = Vec::new();
        let defs = self.defs.clone();
        let console = Source { permission: 4 };
        let mut sink = Vec::new();
        for def in &defs {
            let _ = self.set(def, Some(console), def.default, &mut sink);
        }
        let (rules, locked) = match text {
            Some(t) => self.read_conf(t, &mut log),
            None => (Vec::new(), false),
        };
        self.locked = false;
        if locked {
            log.push(Log {
                level: "INFO",
                text: format!("[CM]: {FANCY_NAME} features are locked by the administrator"),
            });
            for def in &defs {
                if def.categories.contains(&"command") {
                    if def.options.contains(&"false") {
                        let _ = self.set(def, Some(console), "false", &mut sink);
                    } else {
                        log.push(Log {
                            level: "WARN",
                            text: format!(
                                "Couldn't disable command rule {}: it doesn't suggest false as a valid option",
                                def.name
                            ),
                        });
                    }
                }
            }
        }
        let mut loaded = 0;
        for (name, value) in &rules {
            let Some(def) = self.def(name) else { continue };
            let mut said = Vec::new();
            match self.set(def, Some(console), value, &mut said) {
                Ok(()) => loaded += 1,
                Err(message) => {
                    let mut text = format!("[CM Error]: Failed to load setting: {name}");
                    for line in &said {
                        text.push_str(&format!("\n{}", line.plain()));
                    }
                    if let Some(m) = message {
                        text.push_str(&format!("\n{m}"));
                    }
                    log.push(Log {
                        level: "ERROR",
                        text,
                    });
                }
            }
        }
        if loaded > 0 {
            log.push(Log {
                level: "INFO",
                text: format!("[CM] Loaded {loaded} settings from carpet.conf"),
            });
        }
        self.locked = locked;
        log
    }

    // ----- /carpet -----

    /// A rule's `/carpet <rule>` button (`makeSetRuleButton`).
    fn button(&self, def: &RuleDef, option: &str, brackets: bool) -> Message {
        let current = self.value(def);
        let mut style = if self.is_default(def) {
            "g"
        } else if option.eq_ignore_ascii_case(def.default) {
            "e"
        } else {
            "y"
        }
        .to_owned();
        let is_current = option.eq_ignore_ascii_case(current);
        if is_current {
            style.push('u');
            if option.eq_ignore_ascii_case(def.default) {
                style.push('b');
            }
        }
        let component = format!(
            "{style}{}{option}{}",
            if brackets { " [" } else { " " },
            if brackets { "]" } else { "" }
        );
        if is_current {
            c([component])
        } else {
            c([
                component,
                format!(
                    "^g Switch to {option}{}",
                    if option == def.default {
                        " (default)"
                    } else {
                        ""
                    }
                ),
                format!("?/carpet {} {option}", def.name),
            ])
        }
    }

    /// `displayInteractiveSetting`.
    fn interactive_setting(&self, def: &RuleDef) -> Message {
        let mut args: Vec<Field> = vec![
            format!("w - {} ", Self::translated_name(def)).into(),
            format!("!/carpet {}", def.name).into(),
            format!("^y {}", def.desc).into(),
        ];
        for option in def.options {
            args.push(self.button(def, option, true).into());
            args.push("w  ".into());
        }
        if !def.options.contains(&self.value(def)) {
            args.push(self.button(def, self.value(def), true).into());
            args.push("w  ".into());
        }
        args.pop();
        c(args)
    }

    fn list_settings(&self, title: &str, rules: &[&'static RuleDef]) -> Vec<Message> {
        let mut out = vec![c([format!("wb {title}:")])];
        out.extend(rules.iter().map(|d| self.interactive_setting(d)));
        out
    }

    /// The categories in `getCategories()` order.
    fn categories(&self) -> Vec<&'static str> {
        let mut all: Vec<&'static str> = Vec::new();
        if self.modules.carpet {
            all.extend(CARPET_CATEGORIES);
        }
        if self.modules.carpet_tis {
            all.extend(TIS_CATEGORIES);
        }
        if self.modules.shulkerfix {
            all.extend(SHULKERFIX_CATEGORIES);
        }
        hash_set_order(&all)
    }

    fn list_all(&self) -> Vec<Message> {
        let non_default: Vec<&'static RuleDef> = self
            .defs
            .iter()
            .copied()
            .filter(|d| !self.is_default(d))
            .collect();
        let mut out = self.list_settings(&format!("Current {FANCY_NAME} settings"), &non_default);
        out.push(c([format!("g {FANCY_NAME} version: {CARPET_VERSION}")]));
        if self.modules.carpet_tis {
            out.push(c([
                "g Carpet TIS Addition ".to_owned(),
                "g version: ".to_owned(),
                format!("g {TIS_VERSION}"),
            ]));
        }
        let mut tags: Vec<Field> = vec!["w Browse categories:\n".into()];
        for t in self.categories() {
            let translated = translated_category(t);
            let plus = if translated != t {
                format!("{translated} ({t})")
            } else {
                t.to_owned()
            };
            tags.push(format!("c [{translated}]").into());
            tags.push(format!("^g list all {plus} settings").into());
            tags.push(format!("!/carpet list {t}").into());
            tags.push("w  ".into());
        }
        tags.pop();
        out.push(c(tags));
        out
    }

    /// `displayRuleMenu`.
    fn rule_menu(&self, def: &'static RuleDef) -> Vec<Message> {
        let mut out = Vec::new();
        if let Some(note) = def.disabled {
            out.push(c([format!("r {}", note.message)]));
            for reason in note.reasons {
                out.push(c([format!("n - {reason}")]));
            }
        }
        out.push(c([""]));
        out.push(c([
            format!("wb {}", Self::translated_name(def)),
            format!("!/carpet {}", def.name),
            "^g refresh".into(),
        ]));
        out.push(c([format!("w {}", def.desc)]));
        out.extend(def.extra.iter().map(|e| c([format!("g {e}")])));
        let mut tags: Vec<Field> = vec![c(["w Tags: "]).into()];
        for t in def.categories {
            let translated = translated_category(t);
            tags.push(
                c([
                    format!("c [{translated}]"),
                    format!("^g list all {translated} settings"),
                    format!("!/carpet list {t}"),
                ])
                .into(),
            );
            tags.push(c(["w , "]).into());
        }
        tags.pop();
        out.push(c(tags));
        out.push(c([
            "w current value: ".to_owned(),
            format!(
                "{} {} ({} value)",
                if self.boolean_value(def) { "lb" } else { "nb" },
                self.value(def),
                if self.is_default(def) {
                    "default"
                } else {
                    "modified"
                }
            ),
        ]));
        let mut options: Vec<Field> = vec![c(["w Options: ", "y [ "]).into()];
        for o in def.options {
            options.push(self.button(def, o, false).into());
            options.push(c(["w  "]).into());
        }
        options.pop();
        options.push(c(["y  ]"]).into());
        out.push(c(options));
        out
    }

    /// `getRulesMatching`.
    fn rules_matching(&self, search: &str) -> Vec<&'static RuleDef> {
        let lc = search.to_lowercase();
        self.defs
            .iter()
            .copied()
            .filter(|r| {
                r.name.to_lowercase().contains(&lc)
                    || r.categories.contains(&search)
                    || r.desc
                        .to_lowercase()
                        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                        .any(|w| w == lc)
            })
            .collect()
    }

    fn unknown_rule(name: &str) -> Vec<Message> {
        vec![c([format!("rb Unknown rule: {name}")])]
    }

    /// `/carpet <args>`: `args` is the text after `carpet` (empty, or starting with a space).
    /// `Ok` lines are sent as the command's feedback, `Err` lines as its failure.
    pub fn command(
        &mut self,
        args: &str,
        source: Source,
        io: &mut dyn ConfIo,
    ) -> Result<Vec<Message>, Vec<Message>> {
        let full = format!("carpet{args}");
        let trailing = || syntax_error(&full, false);
        let incomplete = || syntax_error(&full, true);
        let Some(s) = (if args.is_empty() {
            Some("")
        } else {
            args.strip_prefix(' ')
        }) else {
            return Err(trailing());
        };
        if s.is_empty() {
            return Ok(self.list_all());
        }
        let word =
            |text: &str| -> String { text.chars().take_while(|&ch| word_char(ch)).collect() };
        let w1 = word(s);
        if w1.is_empty() {
            return Err(trailing());
        }
        let after1 = &s[w1.len()..];
        if !after1.is_empty() && (!after1.starts_with(' ') || after1.len() < 2) {
            return Err(trailing());
        }
        // The text after the single space that follows the first word.
        let rest = after1.strip_prefix(' ').unwrap_or("");
        match w1.as_str() {
            "list" => {
                if rest.is_empty() {
                    let all: Vec<_> = self.defs.clone();
                    return Ok(self.list_settings(&format!("All {FANCY_NAME} settings"), &all));
                }
                let w2 = word(rest);
                if w2.is_empty() || w2.len() != rest.len() {
                    return Err(trailing());
                }
                if w2 == "defaults" {
                    let mut ignore = Vec::new();
                    let (names, _) = match io.read() {
                        Some(t) => self.read_conf(&t, &mut ignore),
                        None => (Vec::new(), false),
                    };
                    let rules: Vec<_> = self
                        .defs
                        .iter()
                        .copied()
                        .filter(|d| names.iter().any(|(n, _)| n == d.name))
                        .collect();
                    return Ok(self.list_settings(
                        &format!("Current {FANCY_NAME} Startup Settings from carpet.conf"),
                        &rules,
                    ));
                }
                let rules = self.rules_matching(&w2);
                Ok(self.list_settings(
                    &format!(
                        "{FANCY_NAME} settings matching \"{}\" ",
                        translated_category(&w2)
                    ),
                    &rules,
                ))
            }
            "removeDefault" => {
                if rest.is_empty() {
                    return Err(incomplete());
                }
                let w2 = word(rest);
                if w2.is_empty() || w2.len() != rest.len() {
                    return Err(trailing());
                }
                let def = self.def(&w2).ok_or_else(|| Self::unknown_rule(&w2))?;
                if self.locked {
                    return Ok(Vec::new());
                }
                self.rewrite_conf(io, |rules| rules.retain(|(n, _)| n != def.name));
                let mut out = Vec::new();
                let default = def.default;
                let _ = self.set(def, Some(source), default, &mut out);
                out.push(c([format!(
                    "gi Rule {} will no longer be set on restart",
                    Self::translated_name(def)
                )]));
                Ok(out)
            }
            "setDefault" => {
                if rest.is_empty() {
                    return Err(incomplete());
                }
                let w2 = word(rest);
                if w2.is_empty() {
                    return Err(trailing());
                }
                let after2 = &rest[w2.len()..];
                if after2.is_empty() {
                    return Err(incomplete());
                }
                if !after2.starts_with(' ') {
                    return Err(trailing());
                }
                let value = &after2[1..];
                if value.is_empty() {
                    return Err(trailing());
                }
                let def = self.def(&w2).ok_or_else(|| Self::unknown_rule(&w2))?;
                if self.locked {
                    return Ok(Vec::new());
                }
                // Written before the value is checked, as Carpet does.
                let (name, value_owned) = (def.name.to_owned(), value.to_owned());
                self.rewrite_conf(io, |rules| {
                    match rules.iter_mut().find(|(n, _)| *n == name) {
                        Some(slot) => slot.1 = value_owned,
                        None => rules.push((name, value_owned)),
                    }
                });
                let mut out = Vec::new();
                match self.set(def, Some(source), value, &mut out) {
                    Ok(()) => out.push(c([format!(
                        "gi Rule {} will now default to {value}",
                        Self::translated_name(def)
                    )])),
                    Err(Some(message)) => out.push(red(&format!(
                        "Couldn't set value for rule {}: {message}",
                        def.name
                    ))),
                    Err(None) => {}
                }
                Ok(out)
            }
            _ => {
                let def = self.def(&w1).ok_or_else(|| Self::unknown_rule(&w1))?;
                if rest.is_empty() {
                    return Ok(self.rule_menu(def));
                }
                let mut out = Vec::new();
                match self.set(def, Some(source), rest, &mut out) {
                    Ok(()) => out.push(c([
                        format!("w {}: {}, ", def.name, self.value(def)),
                        "c [Change permanently?]".into(),
                        "^w click to keep the settings in carpet.conf to save across restarts"
                            .into(),
                        format!("?/carpet setDefault {} {}", def.name, self.value(def)),
                    ])),
                    Err(Some(message)) => out.push(red(&format!(
                        "Couldn't set value for rule {}: {message}",
                        def.name
                    ))),
                    Err(None) => {}
                }
                Ok(out)
            }
        }
    }

    /// Reads the conf, lets `edit` change its rules, writes it back (rules sorted by name;
    /// comments and `locked` are not kept, as in Carpet's `writeSettingsToConf`).
    fn rewrite_conf(&self, io: &mut dyn ConfIo, edit: impl FnOnce(&mut Vec<(String, String)>)) {
        let mut ignore = Vec::new();
        let mut rules = match io.read() {
            Some(t) => self.read_conf(&t, &mut ignore).0,
            None => Vec::new(),
        };
        edit(&mut rules);
        rules.sort();
        let mut text = String::new();
        for (name, value) in rules {
            text.push_str(&format!("{name} {value}\n"));
        }
        io.write(&text);
    }

    /// Suggestions for `/carpet <args>` (the text after `carpet`, as typed so far), for the
    /// nodes Carpet suggests on: the rule names, the tags, a rule's options.
    pub fn complete(&self, args: &str) -> Option<Completion> {
        let s = args.strip_prefix(' ')?;
        let base = 1;
        let prefix = |items: &[&str], start: usize, typed: &str| {
            let t = typed.to_lowercase();
            Some(Completion {
                start,
                suggestions: items
                    .iter()
                    .filter(|i| i.to_lowercase().starts_with(&t))
                    .map(|i| (*i).to_owned())
                    .collect(),
            })
        };
        // `suggestMatchingContains`: names containing the text, or whose camel-case tail starts with it.
        let rule_names = |start: usize, typed: &str| {
            let q = typed.to_lowercase();
            let mut regular = Vec::new();
            let mut smart = Vec::new();
            for d in &self.defs {
                let lower = d.name.to_lowercase();
                // Words split before each capital letter (not at the start).
                let mut words: Vec<String> = Vec::new();
                for (i, ch) in d.name.chars().enumerate() {
                    if ch.is_uppercase() && i > 0 {
                        words.push(String::new());
                    }
                    if words.is_empty() {
                        words.push(String::new());
                    }
                    words.last_mut().unwrap().extend(ch.to_lowercase());
                }
                if (0..words.len()).any(|i| words[i..].concat().starts_with(&q)) {
                    smart.push(d.name.to_owned());
                }
                // `SharedSuggestionProvider.matchesSubStr`: the text at the start or after `.`/`_`/`/`.
                let mut i = 0;
                let mut hit = false;
                while !hit && i <= lower.len() {
                    if lower[i..].starts_with(&q) {
                        hit = true;
                    }
                    match lower[i..].find(['.', '_', '/']) {
                        Some(at) => i += at + 1,
                        None => break,
                    }
                }
                if hit {
                    regular.push(d.name.to_owned());
                }
            }
            Some(Completion {
                start,
                suggestions: if regular.is_empty() { smart } else { regular },
            })
        };
        let words: Vec<&str> = s.split(' ').collect();
        let offset = |index: usize| -> usize {
            base + words[..index].iter().map(|w| w.len() + 1).sum::<usize>()
        };
        match words.as_slice() {
            [typed] => {
                let mut all = rule_names(base, typed)?;
                for lit in ["list", "removeDefault", "setDefault"] {
                    if lit.to_lowercase().starts_with(&typed.to_lowercase()) {
                        all.suggestions.push(lit.to_owned());
                    }
                }
                Some(all)
            }
            ["list", typed] => {
                let cats = self.categories();
                let mut items: Vec<&str> = vec!["defaults"];
                items.extend(cats);
                prefix(&items, offset(1), typed)
            }
            ["removeDefault" | "setDefault", typed] => rule_names(offset(1), typed),
            ["setDefault", name, _typed] => {
                let def = self.def(name)?;
                let typed = words.get(2).copied().unwrap_or("");
                let mut items: Vec<&str> = def.options.to_vec();
                if items.is_empty() && def.kind == Kind::Bool {
                    items = BOOL.to_vec();
                }
                prefix(&items, offset(2), typed)
            }
            [name, _typed] => {
                let def = self.def(name)?;
                let typed = words.get(1).copied().unwrap_or("");
                prefix(def.options, offset(1), typed)
            }
            _ => None,
        }
    }

    // ----- the rules the game reads -----

    /// The rule values as [`ActiveRules`] (`alternate_current` is left to the caller).
    pub fn active_rules(&self) -> ActiveRules {
        let flag = |name: &str| self.values.get(name).is_some_and(|v| v == "true");
        let mut a = ActiveRules::default();
        if let Some(v) = self.values.get("stackableShulkerBoxes") {
            a.shulker.shulker_box_stack_size =
                shulker_fix::parse_stackable_shulker_boxes(v).unwrap_or(1);
        }
        if self.modules.shulkerfix {
            let s = &mut a.shulker;
            s.hopper_shulker_stacking = flag("hopperShulkerStacking");
            s.client_shulker_sync = flag("clientShulkerSync");
            s.legacy_shulker_item_merging = flag("legacyShulkerItemMerging");
            s.hopper_collect_single_shulkers = flag("hopperCollectSingleShulkers");
            s.minecart_collect_single_shulkers = flag("minecartCollectSingleShulkers");
            s.overstacked_minecart_slowdown = flag("overstackedMinecartSlowdown");
            s.overstacked_shulker_signal_strength =
                match self.get("overstackedShulkerSignalStrength") {
                    Some("false") => SignalMode::False,
                    Some("capped") => SignalMode::Capped,
                    Some("normalized") => SignalMode::Normalized,
                    _ => SignalMode::True,
                };
        }
        let dust = flag("dustTrapdoorReintroduced");
        a.wire_ignores_trapdoors = dust;
        a.wire_survives_anywhere = dust;
        a.fast_redstone_dust = flag("fastRedstoneDust");
        a.hopper_counters = self.hopper_counters();
        a.op_player_no_cheat = self.op_player_no_cheat();
        a.life_time_tracker_considers_mobcap = self.lifetime_considers_mobcap();
        a
    }

    /// Carpet `hopperCounters`.
    pub fn hopper_counters(&self) -> bool {
        self.get("hopperCounters") == Some("true")
    }

    /// TIS `opPlayerNoCheat`.
    pub fn op_player_no_cheat(&self) -> bool {
        self.get("opPlayerNoCheat") == Some("true")
    }

    /// Carpet `allowSpawningOfflinePlayers` (true when the rule is absent).
    pub fn allow_spawning_offline_players(&self) -> bool {
        self.get("allowSpawningOfflinePlayers")
            .is_none_or(|v| v == "true")
    }

    /// Carpet `allowListingFakePlayers`.
    pub fn allow_listing_fake_players(&self) -> bool {
        self.get("allowListingFakePlayers") == Some("true")
    }

    /// Carpet `defaultLoggers` (`"none"` when the rule is absent).
    pub fn default_loggers(&self) -> &str {
        self.get("defaultLoggers").unwrap_or("none")
    }

    /// TIS `HUDLoggerUpdateInterval` in gameticks (20 when the rule is absent).
    pub fn hud_logger_update_interval(&self) -> i32 {
        self.get("HUDLoggerUpdateInterval")
            .and_then(|v| v.parse().ok())
            .unwrap_or(20)
    }

    /// TIS `lifeTimeTrackerConsidersMobcap` (true when the rule is absent).
    pub fn lifetime_considers_mobcap(&self) -> bool {
        self.get("lifeTimeTrackerConsidersMobcap")
            .is_none_or(|v| v == "true")
    }

    /// TIS `tiscmNetworkProtocol`.
    pub fn tiscm_network_protocol(&self) -> bool {
        self.get("tiscmNetworkProtocol") == Some("true")
    }

    /// TIS `syncServerMsptMetricsData`.
    pub fn sync_server_mspt_metrics_data(&self) -> bool {
        self.get("syncServerMsptMetricsData") == Some("true")
    }

    /// TIS `speedTestCommandMaxTestSize` (10 when the rule is absent or not a positive number).
    pub fn speed_test_command_max_test_size(&self) -> i32 {
        self.get("speedTestCommandMaxTestSize")
            .and_then(|v| v.parse().ok())
            .filter(|n| *n > 0)
            .unwrap_or(10)
    }

    /// `viewDistance` as set (0: use server.properties).
    pub fn view_distance(&self) -> i32 {
        self.get("viewDistance")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// `simulationDistance` as set (0: use server.properties).
    pub fn simulation_distance(&self) -> i32 {
        self.get("simulationDistance")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// `commandPlayer`, `commandLog`: whether a source of `permission` may use the command
    /// (`CommandHelper.canUseCommand`).
    pub fn command_rule_allows(&self, rule: &str, permission: u8) -> bool {
        match self.get(rule).unwrap_or("false") {
            "true" => true,
            "ops" => permission >= 2,
            n @ ("0" | "1" | "2" | "3" | "4") => permission >= n.parse::<u8>().unwrap_or(5),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The user's `carpet.conf` (Desktop/server/_/carpet.conf).
    const USER_CONF: &str = "fastRedstoneDust true\noptimizedFastEntityMovement true\ndustTrapdoorReintroduced true\nstackableShulkerBoxes 64\nopPlayerNoCheat true\ncommandLog 0\ncommandPlayer 0\noptimizedHardHitBoxEntityCollision true\nsimulationDistance 16\nlagFreeSpawning true\nviewDistance 16\n";

    const ALL: Modules = Modules {
        carpet: true,
        carpet_tis: true,
        shulkerfix: true,
    };

    #[derive(Default)]
    struct Mem {
        text: Option<String>,
    }
    impl ConfIo for Mem {
        fn read(&mut self) -> Option<String> {
            self.text.clone()
        }
        fn write(&mut self, text: &str) {
            self.text = Some(text.to_owned());
        }
    }

    const OP: Source = Source { permission: 4 };

    fn plain(lines: &[Message]) -> String {
        lines
            .iter()
            .map(|m| m.plain())
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn user_conf_loads_without_warnings() {
        let mut carpet = Carpet::new(ALL);
        let log = carpet.load_conf(Some(USER_CONF));
        assert_eq!(
            log,
            vec![Log {
                level: "INFO",
                text: "[CM] Loaded 11 settings from carpet.conf".into()
            }]
        );
        let a = carpet.active_rules();
        assert_eq!(a.shulker.shulker_box_stack_size, 64);
        assert!(a.fast_redstone_dust);
        assert!(a.wire_ignores_trapdoors && a.wire_survives_anywhere);
        assert_eq!(a.alternate_current, None);
        // ShulkerFix's own rules are at their defaults.
        assert_eq!(
            a.shulker.overstacked_shulker_signal_strength,
            SignalMode::True
        );
        assert!(a.shulker.overstacked_minecart_slowdown);
        assert!(!a.shulker.hopper_shulker_stacking);
        assert_eq!(carpet.view_distance(), 16);
        assert_eq!(carpet.simulation_distance(), 16);
        assert_eq!(carpet.get("commandPlayer"), Some("0"));
        assert!(carpet.command_rule_allows("commandPlayer", 0));
        assert!(carpet.get("optimizedFastEntityMovement") == Some("true"));
        // The new rules keep their defaults (or the conf's value: opPlayerNoCheat true).
        assert!(!a.hopper_counters);
        assert!(a.op_player_no_cheat);
        assert!(a.life_time_tracker_considers_mobcap);
        assert!(!carpet.hopper_counters());
        assert!(carpet.op_player_no_cheat());
        assert!(carpet.allow_spawning_offline_players());
        assert!(!carpet.allow_listing_fake_players());
        assert_eq!(carpet.default_loggers(), "none");
        assert_eq!(carpet.hud_logger_update_interval(), 20);
        assert!(carpet.lifetime_considers_mobcap());
        assert!(!carpet.tiscm_network_protocol());
        assert!(!carpet.sync_server_mspt_metrics_data());
    }

    #[test]
    fn modules_decide_which_rules_exist() {
        let mut carpet = Carpet::new(Modules {
            carpet: true,
            ..Modules::default()
        });
        let log = carpet.load_conf(Some(USER_CONF));
        let errors: Vec<_> = log.iter().filter(|l| l.level == "ERROR").collect();
        // The four TIS rules are unknown without carpet-tis.
        assert_eq!(errors.len(), 4);
        assert!(errors[0].text.contains("is not a valid rule - ignoring..."));
        let a = carpet.active_rules();
        assert!(!a.wire_ignores_trapdoors);
        assert_eq!(a.shulker.shulker_box_stack_size, 64);
        assert!(carpet.def("hopperShulkerStacking").is_none());
        // New core rules exist, the new TIS rules do not.
        assert!(carpet.def("hopperCounters").is_some());
        assert!(carpet.def("allowSpawningOfflinePlayers").is_some());
        assert!(carpet.def("allowListingFakePlayers").is_some());
        assert!(carpet.def("defaultLoggers").is_some());
        assert!(carpet.def("commandLifeTime").is_none());
        assert!(carpet.def("lifeTimeTrackerConsidersMobcap").is_none());
        assert!(carpet.def("HUDLoggerUpdateInterval").is_none());
        assert!(carpet.def("syncServerMsptMetricsData").is_none());
        assert!(carpet.def("tiscmNetworkProtocol").is_none());
        assert!(carpet.def("commandSpeedTest").is_none());
        assert!(carpet.def("speedTestCommandMaxTestSize").is_none());
    }

    #[test]
    fn modules_gate_the_new_rules() {
        let core_only = Carpet::new(Modules {
            carpet: true,
            ..Modules::default()
        });
        assert!(core_only.def("hopperCounters").is_some());
        assert!(core_only.def("defaultLoggers").is_some());
        assert!(core_only.def("commandLifeTime").is_none());
        assert!(core_only.def("lifeTimeTrackerConsidersMobcap").is_none());
        assert!(core_only.def("HUDLoggerUpdateInterval").is_none());
        assert!(core_only.def("syncServerMsptMetricsData").is_none());
        assert!(core_only.def("tiscmNetworkProtocol").is_none());
        assert!(core_only.def("commandSpeedTest").is_none());
        assert!(core_only.def("speedTestCommandMaxTestSize").is_none());

        let tis_only = Carpet::new(Modules {
            carpet_tis: true,
            ..Modules::default()
        });
        assert!(tis_only.def("commandLifeTime").is_some());
        assert!(tis_only.def("lifeTimeTrackerConsidersMobcap").is_some());
        assert!(tis_only.def("HUDLoggerUpdateInterval").is_some());
        assert!(tis_only.def("opPlayerNoCheat").is_some());
        assert!(tis_only.def("syncServerMsptMetricsData").is_some());
        assert!(tis_only.def("tiscmNetworkProtocol").is_some());
        assert!(tis_only.def("commandSpeedTest").is_some());
        assert!(tis_only.def("speedTestCommandMaxTestSize").is_some());
        assert!(tis_only.def("hopperCounters").is_none());
        assert!(tis_only.def("defaultLoggers").is_none());
    }

    #[test]
    fn new_rules_keep_their_metadata() {
        let carpet = Carpet::new(ALL);
        let hopper = carpet.def("hopperCounters").unwrap();
        assert_eq!(hopper.kind, Bool);
        assert_eq!(hopper.default, "false");
        assert_eq!(
            hopper.desc,
            "hoppers pointing to wool will count items passing through them"
        );
        assert_eq!(hopper.extra.len(), 5);
        assert_eq!(hopper.categories, &["command", "creative", "feature"][..]);
        assert_eq!(hopper.options, BOOL);
        assert!(hopper.strict);
        assert_eq!(hopper.tr_name, None);

        let offline = carpet.def("allowSpawningOfflinePlayers").unwrap();
        assert_eq!(offline.kind, Bool);
        assert_eq!(offline.default, "true");
        assert_eq!(
            offline.desc,
            "Spawn offline players in online mode if online-mode player with specified name does not exist"
        );
        assert!(offline.extra.is_empty());
        assert_eq!(offline.categories, &["command"][..]);

        let fake = carpet.def("allowListingFakePlayers").unwrap();
        assert_eq!(fake.kind, Bool);
        assert_eq!(fake.default, "false");
        assert_eq!(
            fake.desc,
            "Allows listing fake players on the multiplayer screen"
        );
        assert!(fake.extra.is_empty());
        assert_eq!(fake.categories, &["command"][..]);

        let loggers = carpet.def("defaultLoggers").unwrap();
        assert_eq!(loggers.kind, Str);
        assert_eq!(loggers.default, "none");
        assert_eq!(
            loggers.desc,
            "sets these loggers in their default configurations for all new players"
        );
        assert_eq!(
            loggers.extra,
            &["use csv, like 'tps,mobcaps' for multiple loggers, none for nothing"][..]
        );
        assert_eq!(loggers.categories, &["creative", "survival"][..]);
        assert_eq!(loggers.options, &["none", "tps", "mobcaps,tps"][..]);
        assert!(!loggers.strict);
        assert_eq!(loggers.tr_name, None);

        let life_time_cmd = carpet.def("commandLifeTime").unwrap();
        assert_eq!(life_time_cmd.kind, Str);
        assert_eq!(life_time_cmd.default, "true");
        assert_eq!(
            life_time_cmd.desc,
            "Enables /lifetime command to track entity lifetime and so on"
        );
        assert_eq!(
            life_time_cmd.extra,
            &["Useful for mob farm debugging etc."][..]
        );
        assert_eq!(life_time_cmd.categories, &["TIS", "command"][..]);
        assert_eq!(life_time_cmd.options, COMMAND_OPTIONS);
        assert!(life_time_cmd.strict);
        assert_eq!(life_time_cmd.tr_name, Some("commandLifeTime"));

        let considers = carpet.def("lifeTimeTrackerConsidersMobcap").unwrap();
        assert_eq!(considers.kind, Bool);
        assert_eq!(considers.default, "true");
        assert_eq!(
            considers.desc,
            "Strategy for lifetime tracker to deal with mob that doesn't count towards mobcap"
        );
        assert_eq!(considers.extra.len(), 2);
        assert_eq!(considers.categories, &["TIS", "creative"][..]);
        assert_eq!(considers.options, BOOL);
        assert_eq!(considers.tr_name, Some("lifeTimeTrackerConsidersMobcap"));

        let hud = carpet.def("HUDLoggerUpdateInterval").unwrap();
        assert_eq!(hud.kind, Int);
        assert_eq!(hud.default, "20");
        assert_eq!(hud.desc, "Overwrite HUD loggers update interval (gametick)");
        assert!(hud.extra.is_empty());
        assert_eq!(hud.categories, &["TIS", "carpet_mod"][..]);
        assert_eq!(hud.options, &["1", "5", "20", "100"][..]);
        assert!(!hud.strict);
        assert_eq!(hud.tr_name, Some("HUDLoggerUpdateInterval"));

        let mspt_sync = carpet.def("syncServerMsptMetricsData").unwrap();
        assert_eq!(mspt_sync.kind, Bool);
        assert_eq!(mspt_sync.default, "false");
        assert_eq!(
            mspt_sync.desc,
            "Sync server's mspt metrics data to the client, so players can see that in the debug screen with F3 + ALT"
        );
        assert_eq!(
            mspt_sync.extra,
            &["Carpet TIS Addition is required to be installed on the client"][..]
        );
        assert_eq!(mspt_sync.categories, &["TIS", "TISCM_protocol"][..]);
        assert_eq!(mspt_sync.options, BOOL);
        assert!(mspt_sync.strict);
        assert_eq!(mspt_sync.tr_name, Some("syncServerMsptMetricsData"));

        let protocol = carpet.def("tiscmNetworkProtocol").unwrap();
        assert_eq!(protocol.kind, Bool);
        assert_eq!(protocol.default, "false");
        assert_eq!(protocol.desc, "The switch of the TISCM network protocol");
        assert!(protocol.extra.is_empty());
        assert_eq!(protocol.categories, &["TIS", "TISCM_protocol"][..]);
        assert_eq!(protocol.options, BOOL);
        assert!(protocol.strict);
        assert_eq!(protocol.tr_name, Some("tiscmNetworkProtocol"));

        let speed_test = carpet.def("commandSpeedTest").unwrap();
        assert_eq!(speed_test.kind, Str);
        assert_eq!(speed_test.default, "false");
        assert_eq!(
            speed_test.desc,
            "Enables /speedtest command for network speed test"
        );
        assert_eq!(
            speed_test.extra,
            &["You can change the maximum allowed test size with rule speedTestCommandMaxTestSize"]
                [..]
        );
        assert_eq!(
            speed_test.categories,
            &["TIS", "command", "TISCM_protocol"][..]
        );
        assert_eq!(speed_test.options, COMMAND_OPTIONS);
        assert!(speed_test.strict);
        assert_eq!(speed_test.tr_name, Some("commandSpeedTest"));

        let max_size = carpet.def("speedTestCommandMaxTestSize").unwrap();
        assert_eq!(max_size.kind, Int);
        assert_eq!(max_size.default, "10");
        assert_eq!(
            max_size.desc,
            "The max test size in MiB when using the /speedtest command for network speed test"
        );
        assert!(max_size.extra.is_empty());
        assert_eq!(max_size.categories, &["TIS", "command"][..]);
        assert_eq!(max_size.options, &["10", "100", "1024", "10240"][..]);
        assert!(!max_size.strict);
        assert_eq!(max_size.check, Check::PositiveNumber);
        assert_eq!(max_size.tr_name, Some("speedTestCommandMaxTestSize"));
        // No rule is disabled today.
        assert!(carpet.rules().iter().all(|r| r.disabled.is_none()));
    }

    #[test]
    fn new_rule_accessors_and_active_rules() {
        // With no modules/rules, missing rules fall back to their defaults.
        let none = Carpet::new(Modules::default());
        assert!(!none.hopper_counters());
        assert!(!none.op_player_no_cheat());
        assert!(none.allow_spawning_offline_players());
        assert!(!none.allow_listing_fake_players());
        assert_eq!(none.default_loggers(), "none");
        assert_eq!(none.hud_logger_update_interval(), 20);
        assert!(none.lifetime_considers_mobcap());
        assert!(!none.tiscm_network_protocol());
        assert!(!none.sync_server_mspt_metrics_data());
        assert_eq!(none.speed_test_command_max_test_size(), 10);
        let a = none.active_rules();
        assert!(!a.hopper_counters);
        assert!(!a.op_player_no_cheat);
        assert!(a.life_time_tracker_considers_mobcap);

        let mut carpet = Carpet::new(ALL);
        assert!(!carpet.hopper_counters());
        assert!(!carpet.op_player_no_cheat());
        assert!(carpet.allow_spawning_offline_players());
        assert!(!carpet.allow_listing_fake_players());
        assert_eq!(carpet.default_loggers(), "none");
        assert_eq!(carpet.hud_logger_update_interval(), 20);
        assert!(carpet.lifetime_considers_mobcap());
        assert!(!carpet.tiscm_network_protocol());
        assert!(!carpet.sync_server_mspt_metrics_data());
        assert_eq!(carpet.speed_test_command_max_test_size(), 10);

        let log = carpet.load_conf(Some(
            "hopperCounters true\nopPlayerNoCheat true\nallowSpawningOfflinePlayers false\nallowListingFakePlayers true\ndefaultLoggers mobcaps,tps\nHUDLoggerUpdateInterval 100\nlifeTimeTrackerConsidersMobcap false\n",
        ));
        assert_eq!(
            log,
            vec![Log {
                level: "INFO",
                text: "[CM] Loaded 7 settings from carpet.conf".into()
            }]
        );
        assert!(carpet.hopper_counters());
        assert!(carpet.op_player_no_cheat());
        assert!(!carpet.allow_spawning_offline_players());
        assert!(carpet.allow_listing_fake_players());
        assert_eq!(carpet.default_loggers(), "mobcaps,tps");
        assert_eq!(carpet.hud_logger_update_interval(), 100);
        assert!(!carpet.lifetime_considers_mobcap());
        assert_eq!(carpet.speed_test_command_max_test_size(), 10);
        let a = carpet.active_rules();
        assert!(a.hopper_counters);
        assert!(a.op_player_no_cheat);
        assert!(!a.life_time_tracker_considers_mobcap);

        // USER_CONF leaves hopperCounters false, sets opPlayerNoCheat true, lifetime true.
        let mut user = Carpet::new(ALL);
        user.load_conf(Some(USER_CONF));
        let a = user.active_rules();
        assert!(!a.hopper_counters);
        assert!(a.op_player_no_cheat);
        assert!(a.life_time_tracker_considers_mobcap);
    }

    #[test]
    fn new_rules_set_via_command() {
        let mut carpet = Carpet::new(ALL);
        let mut io = Mem::default();
        for (rule, value) in [
            ("hopperCounters", "true"),
            ("allowSpawningOfflinePlayers", "false"),
            ("allowListingFakePlayers", "true"),
            ("defaultLoggers", "mobcaps,tps"),
            ("commandLifeTime", "ops"),
            ("lifeTimeTrackerConsidersMobcap", "false"),
            ("HUDLoggerUpdateInterval", "100"),
        ] {
            let out = carpet
                .command(&format!(" {rule} {value}"), OP, &mut io)
                .unwrap();
            assert_eq!(
                plain(&out),
                format!("{rule}: {value}, [Change permanently?]")
            );
            assert_eq!(carpet.get(rule), Some(value));
        }
        assert!(carpet.hopper_counters());
        assert!(!carpet.allow_spawning_offline_players());
        assert!(carpet.allow_listing_fake_players());
        assert_eq!(carpet.default_loggers(), "mobcaps,tps");
        assert!(!carpet.lifetime_considers_mobcap());
        assert_eq!(carpet.hud_logger_update_interval(), 100);

        // A strict rule still refuses a value outside its options.
        let out = carpet.command(" commandLifeTime 7", OP, &mut io).unwrap();
        assert_eq!(
            plain(&out),
            "Valid options: [true, false, ops, 0, 1, 2, 3, 4]|Wrong value for commandLifeTime: 7"
        );
        // Non-strict rules accept any number / text.
        let out = carpet
            .command(" HUDLoggerUpdateInterval 40", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "HUDLoggerUpdateInterval: 40, [Change permanently?]"
        );
        assert_eq!(carpet.hud_logger_update_interval(), 40);
        let out = carpet
            .command(" defaultLoggers tps,mobcaps", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "defaultLoggers: tps,mobcaps, [Change permanently?]"
        );
        assert_eq!(carpet.default_loggers(), "tps,mobcaps");
    }

    #[test]
    fn settings_migration_renames_tis_rule() {
        assert_eq!(
            migrate_rule_name("natualSpawningUse13Heightmap"),
            "naturalSpawningUse13Heightmap"
        );
        assert_eq!(migrate_rule_name("hopperCounters"), "hopperCounters");

        let tis = Carpet::new(ALL);
        let mut log = Vec::new();
        let (rules, _) = tis.read_conf("natualSpawningUse13Heightmap true\n", &mut log);
        assert!(rules.is_empty());
        assert_eq!(log.len(), 1);
        assert!(
            log[0]
                .text
                .contains("Setting naturalSpawningUse13Heightmap is not a valid rule")
        );

        let no_tis = Carpet::new(Modules {
            carpet: true,
            ..Modules::default()
        });
        let mut log = Vec::new();
        let (rules, _) = no_tis.read_conf("natualSpawningUse13Heightmap true\n", &mut log);
        assert!(rules.is_empty());
        assert_eq!(log.len(), 1);
        assert!(
            log[0]
                .text
                .contains("Setting natualSpawningUse13Heightmap is not a valid rule")
        );
    }

    #[test]
    fn disabled_rule_menu_shows_the_note() {
        let carpet = Carpet::new(ALL);
        let base: RuleDef = (*carpet.def("fastRedstoneDust").unwrap()).clone();
        let def: &'static RuleDef = Box::leak(Box::new(RuleDef {
            disabled: Some(DisabledNote {
                message: "This rule is disabled",
                reasons: &["it is broken in this version", "use another rule instead"],
            }),
            ..base
        }));
        let lines = carpet.rule_menu(def);
        let plain_lines: Vec<String> = lines.iter().map(Message::plain).collect();
        assert_eq!(plain_lines[0], "This rule is disabled");
        assert_eq!(plain_lines[1], "- it is broken in this version");
        assert_eq!(plain_lines[2], "- use another rule instead");
        assert!(plain_lines[3].is_empty());
        assert_eq!(plain_lines[4], "fastRedstoneDust");
        assert_eq!(
            lines[0].0[0].style.color,
            Some(crate::messenger::color::RED)
        );
        assert_eq!(
            lines[1].0[0].style.color,
            Some(crate::messenger::color::DARK_RED)
        );
        assert_eq!(
            lines[2].0[0].style.color,
            Some(crate::messenger::color::DARK_RED)
        );
        // A rule with no disabled note starts with the usual blank line.
        let normal = carpet.def("lagFreeSpawning").unwrap();
        assert!(carpet.rule_menu(normal)[0].plain().is_empty());
    }

    #[test]
    fn list_all_has_new_rules_in_name_order() {
        let mut carpet = Carpet::new(ALL);
        let mut io = Mem::default();
        let out = carpet.command(" list", OP, &mut io).unwrap();
        let text = plain(&out);
        let lines: Vec<&str> = text.split('|').collect();
        assert_eq!(lines[0], "All Carpet Mod settings:");
        assert_eq!(lines.len(), RULES.len() + 1);
        assert!(lines[1..].iter().all(|l| l.starts_with("- ")));
        assert!(carpet.rules().windows(2).all(|w| w[0].name < w[1].name));
        for line in [
            "- HUDLoggerUpdateInterval (HUDLoggerUpdateInterval) [1] [5] [20] [100]",
            "- allowListingFakePlayers [true] [false]",
            "- allowSpawningOfflinePlayers [true] [false]",
            "- commandLifeTime (commandLifeTime) [true] [false] [ops] [0] [1] [2] [3] [4]",
            "- commandSpeedTest (commandSpeedTest) [true] [false] [ops] [0] [1] [2] [3] [4]",
            "- defaultLoggers [none] [tps] [mobcaps,tps]",
            "- hopperCounters [true] [false]",
            "- lifeTimeTrackerConsidersMobcap (lifeTimeTrackerConsidersMobcap) [true] [false]",
            "- speedTestCommandMaxTestSize (speedTestCommandMaxTestSize) [10] [100] [1024] [10240]",
            "- syncServerMsptMetricsData (syncServerMsptMetricsData) [true] [false]",
            "- tiscmNetworkProtocol (tiscmNetworkProtocol) [true] [false]",
        ] {
            assert!(lines.contains(&line), "missing {line}");
        }
    }

    #[test]
    fn tiscm_protocol_rules_set_from_command_and_conf() {
        let mut carpet = Carpet::new(ALL);
        let mut io = Mem::default();
        assert!(!carpet.tiscm_network_protocol());
        assert!(!carpet.sync_server_mspt_metrics_data());

        // Turning the mspt rule on while `tiscmNetworkProtocol` is off warns first, then
        // reports the set (TIS `TISCMProtocolRuleListener`), and the value is still stored.
        let out = carpet
            .command(" syncServerMsptMetricsData true", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "[Warning] TISCM network protocol is not enabled. You need to set rule tiscmNetworkProtocol to true to make rule syncServerMsptMetricsData work|syncServerMsptMetricsData: true, [Change permanently?]"
        );
        assert!(carpet.sync_server_mspt_metrics_data());
        assert_eq!(carpet.get("syncServerMsptMetricsData"), Some("true"));
        // The warning is gray italic, matching `Messenger.formatting(..., GRAY, ITALIC)`.
        let style = &out[0].0[0].style;
        assert_eq!(style.color, Some(crate::messenger::color::GRAY));
        assert!(style.italic);
        assert!(!style.bold);

        // `tiscmNetworkProtocol` itself never warns.
        let out = carpet
            .command(" tiscmNetworkProtocol true", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "tiscmNetworkProtocol: true, [Change permanently?]"
        );
        assert!(carpet.tiscm_network_protocol());

        // With the protocol on, turning the mspt rule on has no warning (even when set again).
        carpet
            .command(" syncServerMsptMetricsData false", OP, &mut io)
            .unwrap();
        let out = carpet
            .command(" syncServerMsptMetricsData true", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "syncServerMsptMetricsData: true, [Change permanently?]"
        );
        let out = carpet
            .command(" syncServerMsptMetricsData true", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "syncServerMsptMetricsData: true, [Change permanently?]"
        );

        // Both are strict boolean rules: only true/false parse.
        let out = carpet
            .command(" syncServerMsptMetricsData maybe", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Couldn't set value for rule syncServerMsptMetricsData: Invalid boolean value"
        );
        let out = carpet
            .command(" tiscmNetworkProtocol maybe", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Couldn't set value for rule tiscmNetworkProtocol: Invalid boolean value"
        );
        assert!(carpet.sync_server_mspt_metrics_data());
        assert!(carpet.tiscm_network_protocol());

        // The category listing and rule menus use TIS's texts.
        let out = carpet.command(" list TISCM_protocol", OP, &mut io).unwrap();
        assert_eq!(
            plain(&out),
            "Carpet Mod settings matching \"TISCM Network Protocol\" :|- commandSpeedTest (commandSpeedTest) [true] [false] [ops] [0] [1] [2] [3] [4]|- syncServerMsptMetricsData (syncServerMsptMetricsData) [true] [false]|- tiscmNetworkProtocol (tiscmNetworkProtocol) [true] [false]"
        );
        let out = carpet
            .command(" syncServerMsptMetricsData", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "|syncServerMsptMetricsData (syncServerMsptMetricsData)|Sync server's mspt metrics data to the client, so players can see that in the debug screen with F3 + ALT|Carpet TIS Addition is required to be installed on the client|Tags: [TIS], [TISCM Network Protocol]|current value: true (modified value)|Options: [ true false ]"
        );

        // `carpet.conf` loads them like any boolean rule (file order, so protocol first means
        // no warning line in the discarded output).
        let mut conf = Carpet::new(ALL);
        let log = conf.load_conf(Some(
            "tiscmNetworkProtocol true\nsyncServerMsptMetricsData true\n",
        ));
        assert_eq!(
            log,
            vec![Log {
                level: "INFO",
                text: "[CM] Loaded 2 settings from carpet.conf".into()
            }]
        );
        assert!(conf.tiscm_network_protocol());
        assert!(conf.sync_server_mspt_metrics_data());
        // A later load resets omitted rules back to their false defaults.
        let log = conf.load_conf(Some("syncServerMsptMetricsData true\n"));
        assert_eq!(
            log,
            vec![Log {
                level: "INFO",
                text: "[CM] Loaded 1 settings from carpet.conf".into()
            }]
        );
        assert!(!conf.tiscm_network_protocol());
        assert!(conf.sync_server_mspt_metrics_data());
    }

    #[test]
    fn speed_test_rules_set_and_validate() {
        let mut carpet = Carpet::new(ALL);
        let mut io = Mem::default();
        assert_eq!(carpet.get("commandSpeedTest"), Some("false"));
        assert_eq!(carpet.get("speedTestCommandMaxTestSize"), Some("10"));
        assert_eq!(carpet.speed_test_command_max_test_size(), 10);
        assert!(!carpet.command_rule_allows("commandSpeedTest", 4));
        assert!(!carpet.command_rule_allows("commandSpeedTest", 0));

        // commandSpeedTest is a String command rule: true/ops/levels parse, and unlike a
        // boolean TISCM_protocol rule it never emits the "protocol is not enabled" warning.
        for value in ["true", "false", "ops", "0", "4"] {
            let out = carpet
                .command(&format!(" commandSpeedTest {value}"), OP, &mut io)
                .unwrap();
            assert_eq!(
                plain(&out),
                format!("commandSpeedTest: {value}, [Change permanently?]")
            );
            assert!(!plain(&out).contains("[Warning]"), "value {value}");
            assert_eq!(carpet.get("commandSpeedTest"), Some(value));
        }
        let out = carpet
            .command(" commandSpeedTest ops", OP, &mut io)
            .unwrap();
        assert!(!plain(&out).contains("[Warning]"));
        assert!(carpet.command_rule_allows("commandSpeedTest", 2));
        assert!(!carpet.command_rule_allows("commandSpeedTest", 1));
        // The rule is strict about its command options.
        let out = carpet.command(" commandSpeedTest 7", OP, &mut io).unwrap();
        assert_eq!(
            plain(&out),
            "Valid options: [true, false, ops, 0, 1, 2, 3, 4]|Wrong value for commandSpeedTest: 7"
        );
        assert_eq!(carpet.get("commandSpeedTest"), Some("ops"));

        // speedTestCommandMaxTestSize accepts its listed values and any positive integer...
        for (value, expected) in [("100", 100), ("1024", 1024), ("10240", 10240), ("7", 7)] {
            let out = carpet
                .command(
                    &format!(" speedTestCommandMaxTestSize {value}"),
                    OP,
                    &mut io,
                )
                .unwrap();
            assert_eq!(
                plain(&out),
                format!("speedTestCommandMaxTestSize: {value}, [Change permanently?]")
            );
            assert_eq!(carpet.speed_test_command_max_test_size(), expected);
        }
        // ...but its positive-number validator rejects zero and negatives.
        for bad in ["0", "-1", "-100"] {
            let out = carpet
                .command(&format!(" speedTestCommandMaxTestSize {bad}"), OP, &mut io)
                .unwrap();
            assert_eq!(
                plain(&out),
                format!(
                    "Wrong value for speedTestCommandMaxTestSize: {bad}|Must be a positive number"
                ),
                "value {bad}"
            );
            assert_eq!(carpet.speed_test_command_max_test_size(), 7);
        }
        // Non-numbers are still rejected by the Int converter.
        let out = carpet
            .command(" speedTestCommandMaxTestSize abc", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Couldn't set value for rule speedTestCommandMaxTestSize: Invalid number for rule"
        );

        // carpet.conf keeps only valid values; an invalid one is an error and keeps the default.
        let mut conf = Carpet::new(ALL);
        let log = conf.load_conf(Some(
            "commandSpeedTest true\nspeedTestCommandMaxTestSize 1024\n",
        ));
        assert_eq!(
            log,
            vec![Log {
                level: "INFO",
                text: "[CM] Loaded 2 settings from carpet.conf".into()
            }]
        );
        assert_eq!(conf.get("commandSpeedTest"), Some("true"));
        assert_eq!(conf.speed_test_command_max_test_size(), 1024);

        let log = conf.load_conf(Some("speedTestCommandMaxTestSize 0\n"));
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].level, "ERROR");
        assert!(
            log[0]
                .text
                .contains("Failed to load setting: speedTestCommandMaxTestSize")
        );
        assert!(log[0].text.contains("Must be a positive number"));
        assert_eq!(conf.speed_test_command_max_test_size(), 10);

        // Defaults for a non-TIS module set: accessors fall back safely.
        let none = Carpet::new(Modules::default());
        assert_eq!(none.speed_test_command_max_test_size(), 10);
        assert!(!none.command_rule_allows("commandSpeedTest", 4));
    }

    #[test]
    fn bare_carpet_matches_the_oracle() {
        let mut carpet = Carpet::new(ALL);
        carpet.load_conf(Some(USER_CONF));
        let mut io = Mem::default();
        let out = carpet.command("", OP, &mut io).unwrap();
        let text = plain(&out);
        assert!(text.starts_with(
            "Current Carpet Mod settings:|- commandLog [true] [false] [ops] [0] [1] [2] [3] [4]|- commandPlayer [true] [false] [ops] [0] [1] [2] [3] [4]|- dustTrapdoorReintroduced (dustTrapdoorReintroduced) [true] [false]|- fastRedstoneDust [true] [false]|- lagFreeSpawning [true] [false]|- opPlayerNoCheat (opPlayerNoCheat) [true] [false]|- optimizedFastEntityMovement (optimizedFastEntityMovement) [true] [false]|- optimizedHardHitBoxEntityCollision (optimizedHardHitBoxEntityCollision) [true] [false]|- simulationDistance [0] [12] [16] [32]|- stackableShulkerBoxes [false] [true] [16] [64]|- viewDistance [0] [12] [16] [32]|Carpet Mod version: 1.4.169+v250325|Carpet TIS Addition version: 1.71.1|Browse categories:\n"
        ), "{text}");
        // The same order of categories as the real server shows (Java's HashSet order).
        let categories: Vec<String> = text
            .rsplit("Browse categories:\n")
            .next()
            .unwrap()
            .split("] [")
            .map(|s| s.trim_matches(['[', ']']).to_owned())
            .collect();
        assert_eq!(
            categories.join(", "),
            "Porting, intrusive, survival, logger, experimental, command, creative, dispenser, TISCM Network Protocol, CARPET MOD, feature, optimization, scarpet, client, ShulkerFix, TNT, bugfix, TIS"
        );
    }

    #[test]
    fn rule_menu_matches_the_oracle() {
        let mut carpet = Carpet::new(ALL);
        carpet.load_conf(Some(USER_CONF));
        let mut io = Mem::default();
        let out = carpet
            .command(" stackableShulkerBoxes", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "|stackableShulkerBoxes|Empty shulker boxes can stack when thrown on the ground.|.. or when manipulated inside the inventories|Tags: [survival], [feature]|current value: 64 (modified value)|Options: [ false true 16 ]"
        );
        let out = carpet
            .command(" dustTrapdoorReintroduced", OP, &mut io)
            .unwrap();
        assert!(
            plain(&out)
                .starts_with("|dustTrapdoorReintroduced (dustTrapdoorReintroduced)|Reintroduced")
        );
        assert!(plain(&out).ends_with("Tags: [TIS], [feature], [Porting]|current value: true (modified value)|Options: [ true false ]"));
        let out = carpet
            .command(" hopperShulkerStacking", OP, &mut io)
            .unwrap();
        assert!(plain(&out).contains("current value: false (default value)"));
    }

    #[test]
    fn errors_match_the_oracle() {
        let mut carpet = Carpet::new(ALL);
        carpet.load_conf(Some(USER_CONF));
        let mut io = Mem::default();
        let err = carpet.command(" nonexist", OP, &mut io).unwrap_err();
        assert_eq!(plain(&err), "Unknown rule: nonexist");
        let out = carpet
            .command(" stackableShulkerBoxes abc", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Wrong value for stackableShulkerBoxes: abc|Value must either be true, false, or a number between 2-64"
        );
        let out = carpet.command(" viewDistance 40", OP, &mut io).unwrap();
        assert_eq!(
            plain(&out),
            "view distance has to be between 0 and 32|Wrong value for viewDistance: 40|You must choose a value from 0 (use server settings) to 32"
        );
        let out = carpet.command(" commandPlayer 7", OP, &mut io).unwrap();
        assert_eq!(
            plain(&out),
            "Valid options: [true, false, ops, 0, 1, 2, 3, 4]|Wrong value for commandPlayer: 7"
        );
        let out = carpet
            .command(" lagFreeSpawning maybe", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Couldn't set value for rule lagFreeSpawning: Invalid boolean value"
        );
        assert_eq!(carpet.get("viewDistance"), Some("16"));
        let err = carpet.command(" setDefault", OP, &mut io).unwrap_err();
        assert!(plain(&err).starts_with("Unknown or incomplete command, see below for error"));
    }

    #[test]
    fn set_and_save() {
        let mut carpet = Carpet::new(ALL);
        let mut io = Mem {
            text: Some("# kept? no\nviewDistance 12\n".into()),
        };
        let out = carpet
            .command(" fastRedstoneDust true", OP, &mut io)
            .unwrap();
        assert_eq!(plain(&out), "fastRedstoneDust: true, [Change permanently?]");
        assert_eq!(carpet.get("fastRedstoneDust"), Some("true"));
        let out = carpet
            .command(" setDefault stackableShulkerBoxes 32", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Rule stackableShulkerBoxes will now default to 32"
        );
        assert_eq!(
            io.text.as_deref(),
            Some("stackableShulkerBoxes 32\nviewDistance 12\n")
        );
        assert_eq!(carpet.active_rules().shulker.shulker_box_stack_size, 32);
        let out = carpet
            .command(" removeDefault viewDistance", OP, &mut io)
            .unwrap();
        assert_eq!(
            plain(&out),
            "Rule viewDistance will no longer be set on restart"
        );
        assert_eq!(io.text.as_deref(), Some("stackableShulkerBoxes 32\n"));
    }

    #[test]
    fn locked_hides_the_command() {
        let mut carpet = Carpet::new(ALL);
        carpet.load_conf(Some("locked\nfastRedstoneDust true\n"));
        assert!(carpet.locked());
        assert!(!carpet.can_use(4));
        // A locked conf turns the command rules off.
        assert_eq!(carpet.get("commandPlayer"), Some("false"));
    }

    #[test]
    fn permission_level() {
        let mut carpet = Carpet::new(ALL);
        assert!(carpet.can_use(2) && !carpet.can_use(1));
        carpet.load_conf(Some("carpetCommandPermissionLevel 4\n"));
        assert!(!carpet.can_use(3) && carpet.can_use(4));
        let mut io = Mem::default();
        let out = carpet
            .command(
                " carpetCommandPermissionLevel 2",
                Source { permission: 3 },
                &mut io,
            )
            .unwrap();
        assert!(plain(&out).contains("This setting can only be set by admins with op level 4"));
    }

    #[test]
    fn list_and_tags() {
        let mut carpet = Carpet::new(ALL);
        let mut io = Mem::default();
        let out = carpet.command(" list shulkerfix", OP, &mut io).unwrap();
        assert_eq!(
            plain(&out),
            "Carpet Mod settings matching \"ShulkerFix\" :|- Sync Stacked Shulker Count (clientShulkerSync) [true] [false]|- Hoppers Collect Single Shulkers (hopperCollectSingleShulkers) [true] [false]|- Hopper Shulker Box Stacking (hopperShulkerStacking) [true] [false]|- Legacy Shulker Item Merging (legacyShulkerItemMerging) [true] [false]|- Hopper Minecarts Collect Single Shulkers (minecartCollectSingleShulkers) [true] [false]|- Overstacked Minecart Slowdown (overstackedMinecartSlowdown) [true] [false]|- Overstacked Shulker Signal Strength (overstackedShulkerSignalStrength) [true] [false] [capped] [normalized]"
        );
        let out = carpet.command(" list nocat", OP, &mut io).unwrap();
        assert_eq!(plain(&out), "Carpet Mod settings matching \"nocat\" :");
    }

    #[test]
    fn completion() {
        let carpet = Carpet::new(ALL);
        let c1 = carpet.complete(" stack").unwrap();
        assert_eq!(c1.start, 1);
        assert!(c1.suggestions.contains(&"stackableShulkerBoxes".to_owned()));
        let c2 = carpet.complete(" viewDistance ").unwrap();
        assert_eq!(c2.start, 14);
        assert_eq!(c2.suggestions, ["0", "12", "16", "32"]);
        let c3 = carpet.complete(" setDefault fast").unwrap();
        assert_eq!(c3.start, 12);
        assert_eq!(c3.suggestions, ["fastRedstoneDust"]);
    }
}
