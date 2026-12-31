//! Servux 0.6.1's server-side glue on the dedicated server: reads
//! `config/servux.json`, advertises the enabled providers' plugin channels,
//! tracks which guests listen on them, and answers their metadata, structure,
//! HUD, entity/block-entity, tweaks, debug-service and litematic requests from
//! the game and hub. It also runs `/servux` (status, config list/info/set,
//! reload/save, search and `sendmeta`), applies litematic (including the
//! `Litematic-Transmit*` file-transfer tasks) and entity/tweaks paste uploads,
//! serves the HUD recipe manager list (special recipes included) and
//! periodically syncs Tweakeroo's tweaks metadata.
//!
//! The debug service relays vanilla `minecraft:debug/*` payloads for
//! structures, raids, game events, neighbor updates and paths to registered
//! permitted clients and keeps sending the best-effort status compound every
//! 20 ticks (with `debug_data.permission_level`, default 2); POI (added,
//! removed, ticket count), village sections, worldgen attempt, game-event
//! listeners and game-test markers/clear have encoders in `servux::debug` but
//! no call sites yet (brain, goal, bee, breeze, hive and redstone debug
//! payloads are not encoded). Litematic paste places blocks in
//! the requesting guest's dimension and requires the guest to be in creative
//! mode, as Servux does; it applies
//! `PasteLayerBehavior`/`RenderLayerRange`, `SubRegions` and the
//! `none`/`with_non_air`/`all` replace modes, converts `vanilla_nbt` and
//! Sponge v2/v3 schematic file transfers and rejects `schematic`/`JSON` (as
//! Servux 0.6.1 does); `mob_caps` is sent for the level in place when its
//! spawn counts are known; and HUD metadata announces version 1, the version
//! MiniHUD 0.35.2 expects.

use super::super::{Dim, Game};
use super::commands::{Line, answer};
use crate::game::commands::{Target, place_summoned};
use crate::game::lan::LanHost;
use horizon_client::{
    crafting::{
        Cooking, CustomRecipe, Ingredient, Recipe, Special, Template, recipe_id, registration_key,
    },
    items::ItemStack,
    lan::{
        guest::{CREATIVE, Guest},
        plugin_channels,
    },
    snbt,
    stations::{Smithing, StationRecipes},
    text::Text,
};
use horizon_protocol::packets::{configuration::CustomPayload, play::Clientbound as C};
use horizon_server_mods::servux::{
    convert,
    debug::{self, DebugPacket, DebugStatus},
    entity_data::{self, EntityDataPacket},
    litematic::{
        self, Litematic, PasteLayerBehavior, PlaceSettings, RenderLayerRange, ReplaceMode,
        SubRegions,
    },
    litematics::{self, LitematicsPacket},
    nbt as remote_nbt,
    paste::{self, EntityPaste},
    protocol::{self, SplitterSession},
    structures::{self, StructureEntry, StructuresPacket},
    transmit::{self, FileTransmitPacket, TransmitEvent, TransmitSessions},
};
use horizon_world::nbt::{Compound, JavaString, Tag};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

// ---------------------------------------------------------------------------
// Channel names and packet types.

pub(crate) const CHANNEL_STRUCTURES: &str = "servux:structures";
pub(crate) const CHANNEL_HUD: &str = "servux:hud_metadata";
pub(crate) const CHANNEL_ENTITY: &str = "servux:entity_data";
pub(crate) const CHANNEL_TWEAKS: &str = "servux:tweaks";
pub(crate) const CHANNEL_LITEMATICS: &str = "servux:litematics";
pub(crate) const CHANNEL_DEBUG: &str = protocol::DEBUG_CHANNEL;

/// `servux:hud_metadata` packet types. Type 9 is unused; types 1..=8, 10 and 11 are
/// Servux 0.6.1's. MiniHUD 0.35.2 expects `version` 1 in the HUD metadata NBT, so the
/// HUD's provider NBT announces 1.
const HUD_VERSION: i32 = 1;
const HUD_METADATA: i32 = 1;
const HUD_METADATA_REQUEST: i32 = 2;
const HUD_SPAWN_METADATA: i32 = 3;
const HUD_SPAWN_REQUEST: i32 = 4;
const HUD_WEATHER_DATA: i32 = 5;
const HUD_RECIPE_MANAGER_REQUEST: i32 = 6;
const HUD_DATA_LOGGER: i32 = 7;
const HUD_DATA_LOGGER_REQUEST: i32 = 8;
#[allow(dead_code)]
const HUD_RECIPE_MANAGER: i32 = 10;
const HUD_SPLITTER: i32 = 11;

/// The largest reassembled paste upload a litematics splitter session accepts
/// (128 MiB).
const MAX_PASTE_SIZE: usize = 134_217_728;

/// Ticks between the per-subscriber `minecraft:debug/structures` scans.
const DEBUG_STRUCTURES_INTERVAL: u64 = 20;

// ---------------------------------------------------------------------------
// Configuration (`config/servux.json`).

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toggles {
    pub structure_bounding_boxes: bool,
    pub hud_data: bool,
    pub entity_data: bool,
    pub tweaks_data: bool,
    pub litematic_data: bool,
    /// `servux:debug_service` (off by default).
    pub debug_data: bool,
}

impl Default for Toggles {
    fn default() -> Self {
        Self {
            structure_bounding_boxes: true,
            hud_data: true,
            entity_data: true,
            tweaks_data: true,
            litematic_data: true,
            debug_data: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StructureConfig {
    pub permission_level: i32,
    pub structures_blacklist_enabled: bool,
    pub structures_whitelist_enabled: bool,
    pub structures_blacklist: Vec<String>,
    pub structures_whitelist: Vec<String>,
    pub update_interval: i32,
    pub timeout: i32,
}

impl Default for StructureConfig {
    fn default() -> Self {
        Self {
            permission_level: 0,
            structures_blacklist_enabled: false,
            structures_whitelist_enabled: false,
            structures_blacklist: vec![structures::DEFAULT_BLACKLIST[0].to_owned()],
            structures_whitelist: Vec::new(),
            update_interval: 40,
            timeout: 600,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HudConfig {
    pub permission_level: i32,
    pub update_interval: i32,
    pub share_weather_status: bool,
    pub weather_permission_level: i32,
    pub share_seed: bool,
    pub seed_permission_level: i32,
    pub loggers_enabled: bool,
    pub loggers_enable_list: Vec<String>,
    pub logger_permission_level: i32,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            permission_level: 0,
            update_interval: 40,
            share_weather_status: false,
            weather_permission_level: 0,
            share_seed: false,
            seed_permission_level: 2,
            loggers_enabled: false,
            loggers_enable_list: vec!["tps".to_owned(), "mob_caps".to_owned()],
            logger_permission_level: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EntityDataConfig {
    pub permission_level: i32,
    pub nbt_allow_player_inventory: bool,
    pub nbt_allow_player_ender_items: bool,
    pub player_inventory_permission_level: i32,
    pub player_ender_items_permission_level: i32,
    /// `nbt_query_override`: whether Servux's NBT query override applies.
    pub nbt_query_override: bool,
    /// `nbt_query_permission_level`: permission required for the override.
    pub nbt_query_permission_level: i32,
    /// `fix_allay_gathering`: whether Servux's allay gathering fix applies.
    pub fix_allay_gathering: bool,
}

impl Default for EntityDataConfig {
    fn default() -> Self {
        Self {
            permission_level: 0,
            nbt_allow_player_inventory: true,
            nbt_allow_player_ender_items: true,
            player_inventory_permission_level: 2,
            player_ender_items_permission_level: 2,
            nbt_query_override: false,
            nbt_query_permission_level: 2,
            fix_allay_gathering: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TweaksConfig {
    pub permission_level: i32,
    pub stackable_shulkers: bool,
    pub stackable_shulkers_count: i32,
    /// `stackable_shulkers_fix`: Servux's stackable-shulker compatibility fix.
    pub stackable_shulkers_fix: bool,
    /// Ticks between periodic tweak metadata sends to registered tweaks
    /// clients (default 120).
    pub update_interval: i32,
}

impl Default for TweaksConfig {
    fn default() -> Self {
        Self {
            permission_level: 0,
            stackable_shulkers: false,
            stackable_shulkers_count: 64,
            stackable_shulkers_fix: true,
            update_interval: 120,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LitematicConfig {
    pub permission_level: i32,
    pub permission_level_paste: i32,
    /// `fix_rail_rotations`: fix rail shape rotations when pasting (default true).
    pub fix_rail_rotations: bool,
    /// `fix_stairs_mirror`: fix stairs shape mirroring when pasting (default true).
    pub fix_stairs_mirror: bool,
    /// `fix_chest_mirror`: fix chest type mirroring when pasting (default true).
    pub fix_chest_mirror: bool,
}

impl Default for LitematicConfig {
    fn default() -> Self {
        Self {
            permission_level: 0,
            permission_level_paste: 0,
            fix_rail_rotations: true,
            fix_stairs_mirror: true,
            fix_chest_mirror: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DebugConfig {
    /// `debug_data.permission_level`: the permission required to receive the
    /// debug service (default 2, per Servux's `DebugDataProvider`).
    pub permission_level: i32,
}

impl Default for DebugConfig {
    fn default() -> Self {
        Self {
            permission_level: 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ServuxMainConfig {
    pub permission_level: i32,
    pub permission_level_admin: i32,
    pub permission_level_easy_place: i32,
    pub easy_place_validator_enabled: bool,
    pub default_language: String,
    pub debug_log: bool,
}

impl Default for ServuxMainConfig {
    fn default() -> Self {
        Self {
            permission_level: 0,
            permission_level_admin: 3,
            permission_level_easy_place: 0,
            easy_place_validator_enabled: true,
            default_language: "en_us".to_owned(),
            debug_log: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Config {
    pub toggles: Toggles,
    pub structure_bounding_boxes: StructureConfig,
    pub hud_data: HudConfig,
    pub entity_data: EntityDataConfig,
    pub tweaks_data: TweaksConfig,
    pub litematic_data: LitematicConfig,
    pub debug_data: DebugConfig,
    pub servux_main: ServuxMainConfig,
}

fn bool_value(obj: &serde_json::Map<String, serde_json::Value>, key: &str, default: bool) -> bool {
    obj.get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(default)
}

fn int_value(obj: &serde_json::Map<String, serde_json::Value>, key: &str, default: i32) -> i32 {
    obj.get(key)
        .and_then(serde_json::Value::as_i64)
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(default)
}

fn string_value(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: &str,
) -> String {
    obj.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| default.to_owned())
}

fn string_list(
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: &[&str],
) -> Vec<String> {
    match obj.get(key) {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => default.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// Parses `config/servux.json`'s text. Missing or invalid files fall back to
/// the defaults (every provider on except `debug_data`); in a valid file a
/// provider absent from `DataProviderToggles` is off, `debug_data` follows
/// its toggle and `servux_main` overrides the main settings' defaults.
pub(crate) fn parse_config(text: Option<&str>, path: &Path) -> (Config, Vec<String>) {
    let Some(text) = text else {
        return (Config::default(), Vec::new());
    };
    let root = match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(root)) => root,
        Ok(_) => {
            return (
                Config::default(),
                vec![format!(
                    "Servux: {}: expected a JSON object; using defaults",
                    path.display()
                )],
            );
        }
        Err(e) => {
            return (
                Config::default(),
                vec![format!(
                    "Servux: {}: invalid JSON ({e}); using defaults",
                    path.display()
                )],
            );
        }
    };
    let mut toggles = Toggles {
        structure_bounding_boxes: false,
        hud_data: false,
        entity_data: false,
        tweaks_data: false,
        litematic_data: false,
        debug_data: false,
    };
    if let Some(serde_json::Value::Object(obj)) = root.get("DataProviderToggles") {
        toggles.structure_bounding_boxes = bool_value(obj, "structure_bounding_boxes", false);
        toggles.hud_data = bool_value(obj, "hud_data", false);
        toggles.entity_data = bool_value(obj, "entity_data", false);
        toggles.tweaks_data = bool_value(obj, "tweaks_data", false);
        toggles.litematic_data = bool_value(obj, "litematic_data", false);
        toggles.debug_data = bool_value(obj, "debug_data", false);
        // `servux_main` is always enabled and ignored here.
    }
    let mut config = Config {
        toggles,
        ..Config::default()
    };

    if let Some(serde_json::Value::Object(obj)) = root.get("structure_bounding_boxes") {
        let defaults = StructureConfig::default();
        let s = &mut config.structure_bounding_boxes;
        s.permission_level = int_value(obj, "permission_level", defaults.permission_level);
        s.structures_blacklist_enabled = bool_value(
            obj,
            "structures_blacklist_enabled",
            defaults.structures_blacklist_enabled,
        );
        s.structures_whitelist_enabled = bool_value(
            obj,
            "structures_whitelist_enabled",
            defaults.structures_whitelist_enabled,
        );
        s.structures_blacklist = string_list(
            obj,
            "structures_blacklist",
            &[structures::DEFAULT_BLACKLIST[0]],
        );
        s.structures_whitelist = string_list(obj, "structures_whitelist", &[]);
        s.update_interval = int_value(obj, "update_interval", defaults.update_interval);
        s.timeout = int_value(obj, "timeout", defaults.timeout);
    }
    if let Some(serde_json::Value::Object(obj)) = root.get("hud_data") {
        let defaults = HudConfig::default();
        let h = &mut config.hud_data;
        h.permission_level = int_value(obj, "permission_level", defaults.permission_level);
        h.update_interval = int_value(obj, "update_interval", defaults.update_interval);
        h.share_weather_status =
            bool_value(obj, "share_weather_status", defaults.share_weather_status);
        h.weather_permission_level = int_value(
            obj,
            "weather_permission_level",
            defaults.weather_permission_level,
        );
        h.share_seed = bool_value(obj, "share_seed", defaults.share_seed);
        h.seed_permission_level =
            int_value(obj, "seed_permission_level", defaults.seed_permission_level);
        h.loggers_enabled = bool_value(obj, "loggers_enabled", defaults.loggers_enabled);
        h.loggers_enable_list = string_list(obj, "loggers_enable_list", &["tps", "mob_caps"]);
        h.logger_permission_level = int_value(
            obj,
            "logger_permission_level",
            defaults.logger_permission_level,
        );
    }
    if let Some(serde_json::Value::Object(obj)) = root.get("entity_data") {
        let defaults = EntityDataConfig::default();
        let e = &mut config.entity_data;
        e.permission_level = int_value(obj, "permission_level", defaults.permission_level);
        e.nbt_allow_player_inventory = bool_value(
            obj,
            "nbt_allow_player_inventory",
            defaults.nbt_allow_player_inventory,
        );
        e.nbt_allow_player_ender_items = bool_value(
            obj,
            "nbt_allow_player_ender_items",
            defaults.nbt_allow_player_ender_items,
        );
        e.player_inventory_permission_level = int_value(
            obj,
            "player_inventory_permission_level",
            defaults.player_inventory_permission_level,
        );
        e.player_ender_items_permission_level = int_value(
            obj,
            "player_ender_items_permission_level",
            defaults.player_ender_items_permission_level,
        );
        e.nbt_query_override = bool_value(obj, "nbt_query_override", defaults.nbt_query_override);
        e.nbt_query_permission_level = int_value(
            obj,
            "nbt_query_permission_level",
            defaults.nbt_query_permission_level,
        );
        e.fix_allay_gathering =
            bool_value(obj, "fix_allay_gathering", defaults.fix_allay_gathering);
    }
    if let Some(serde_json::Value::Object(obj)) = root.get("tweaks_data") {
        let defaults = TweaksConfig::default();
        let t = &mut config.tweaks_data;
        t.permission_level = int_value(obj, "permission_level", defaults.permission_level);
        t.stackable_shulkers = bool_value(obj, "stackable_shulkers", defaults.stackable_shulkers);
        t.stackable_shulkers_count = int_value(
            obj,
            "stackable_shulkers_count",
            defaults.stackable_shulkers_count,
        );
        t.stackable_shulkers_fix = bool_value(
            obj,
            "stackable_shulkers_fix",
            defaults.stackable_shulkers_fix,
        );
        t.update_interval = int_value(obj, "update_interval", defaults.update_interval);
    }
    if let Some(serde_json::Value::Object(obj)) = root.get("litematic_data") {
        let defaults = LitematicConfig::default();
        let l = &mut config.litematic_data;
        l.permission_level = int_value(obj, "permission_level", defaults.permission_level);
        l.permission_level_paste = int_value(
            obj,
            "permission_level_paste",
            defaults.permission_level_paste,
        );
        l.fix_rail_rotations = bool_value(obj, "fix_rail_rotations", defaults.fix_rail_rotations);
        l.fix_stairs_mirror = bool_value(obj, "fix_stairs_mirror", defaults.fix_stairs_mirror);
        l.fix_chest_mirror = bool_value(obj, "fix_chest_mirror", defaults.fix_chest_mirror);
    }
    if let Some(serde_json::Value::Object(obj)) = root.get("debug_data") {
        let defaults = DebugConfig::default();
        config.debug_data.permission_level =
            int_value(obj, "permission_level", defaults.permission_level);
    }
    if let Some(serde_json::Value::Object(obj)) = root.get("servux_main") {
        let defaults = ServuxMainConfig::default();
        let m = &mut config.servux_main;
        m.permission_level = int_value(obj, "permission_level", defaults.permission_level);
        m.permission_level_admin = int_value(
            obj,
            "permission_level_admin",
            defaults.permission_level_admin,
        );
        m.permission_level_easy_place = int_value(
            obj,
            "permission_level_easy_place",
            defaults.permission_level_easy_place,
        );
        m.easy_place_validator_enabled = bool_value(
            obj,
            "easy_place_validator_enabled",
            defaults.easy_place_validator_enabled,
        );
        m.default_language = string_value(obj, "default_language", &defaults.default_language);
        m.debug_log = bool_value(obj, "debug_log", defaults.debug_log);
    }
    (config, Vec::new())
}

impl Config {
    pub(crate) fn parse(text: Option<&str>, path: &Path) -> (Config, Vec<String>) {
        parse_config(text, path)
    }
}

fn strings_json(items: &[String]) -> serde_json::Value {
    serde_json::Value::Array(
        items
            .iter()
            .cloned()
            .map(serde_json::Value::String)
            .collect(),
    )
}

/// The full `config/servux.json` value for `config`, in Servux's writer shape.
fn config_to_json(config: &Config) -> serde_json::Value {
    serde_json::json!({
        "DataProviderToggles": {
            "structure_bounding_boxes": config.toggles.structure_bounding_boxes,
            "hud_data": config.toggles.hud_data,
            "entity_data": config.toggles.entity_data,
            "tweaks_data": config.toggles.tweaks_data,
            "litematic_data": config.toggles.litematic_data,
            "debug_data": config.toggles.debug_data,
            "servux_main": true
        },
        "structure_bounding_boxes": {
            "permission_level": config.structure_bounding_boxes.permission_level,
            "structures_blacklist_enabled": config.structure_bounding_boxes.structures_blacklist_enabled,
            "structures_whitelist_enabled": config.structure_bounding_boxes.structures_whitelist_enabled,
            "structures_blacklist": strings_json(&config.structure_bounding_boxes.structures_blacklist),
            "structures_whitelist": strings_json(&config.structure_bounding_boxes.structures_whitelist),
            "update_interval": config.structure_bounding_boxes.update_interval,
            "timeout": config.structure_bounding_boxes.timeout
        },
        "hud_data": {
            "permission_level": config.hud_data.permission_level,
            "update_interval": config.hud_data.update_interval,
            "share_weather_status": config.hud_data.share_weather_status,
            "weather_permission_level": config.hud_data.weather_permission_level,
            "share_seed": config.hud_data.share_seed,
            "seed_permission_level": config.hud_data.seed_permission_level,
            "loggers_enabled": config.hud_data.loggers_enabled,
            "loggers_enable_list": strings_json(&config.hud_data.loggers_enable_list),
            "logger_permission_level": config.hud_data.logger_permission_level
        },
        "entity_data": {
            "permission_level": config.entity_data.permission_level,
            "nbt_allow_player_inventory": config.entity_data.nbt_allow_player_inventory,
            "nbt_allow_player_ender_items": config.entity_data.nbt_allow_player_ender_items,
            "player_inventory_permission_level": config.entity_data.player_inventory_permission_level,
            "player_ender_items_permission_level": config.entity_data.player_ender_items_permission_level,
            "nbt_query_override": config.entity_data.nbt_query_override,
            "nbt_query_permission_level": config.entity_data.nbt_query_permission_level,
            "fix_allay_gathering": config.entity_data.fix_allay_gathering
        },
        "tweaks_data": {
            "permission_level": config.tweaks_data.permission_level,
            "stackable_shulkers": config.tweaks_data.stackable_shulkers,
            "stackable_shulkers_count": config.tweaks_data.stackable_shulkers_count,
            "stackable_shulkers_fix": config.tweaks_data.stackable_shulkers_fix,
            "update_interval": config.tweaks_data.update_interval
        },
        "litematic_data": {
            "permission_level": config.litematic_data.permission_level,
            "permission_level_paste": config.litematic_data.permission_level_paste,
            "fix_rail_rotations": config.litematic_data.fix_rail_rotations,
            "fix_stairs_mirror": config.litematic_data.fix_stairs_mirror,
            "fix_chest_mirror": config.litematic_data.fix_chest_mirror
        },
        "debug_data": {
            "permission_level": config.debug_data.permission_level
        },
        "servux_main": {
            "permission_level": config.servux_main.permission_level,
            "permission_level_admin": config.servux_main.permission_level_admin,
            "permission_level_easy_place": config.servux_main.permission_level_easy_place,
            "easy_place_validator_enabled": config.servux_main.easy_place_validator_enabled,
            "default_language": config.servux_main.default_language.clone(),
            "debug_log": config.servux_main.debug_log
        }
    })
}

fn save_config_file(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let value = config_to_json(config);
    let mut text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The channels of the enabled providers, in the order Servux registers them.
pub(crate) fn enabled_channels(config: &Config) -> Vec<String> {
    let mut out = Vec::new();
    if config.toggles.structure_bounding_boxes {
        out.push(CHANNEL_STRUCTURES.to_owned());
    }
    if config.toggles.hud_data {
        out.push(CHANNEL_HUD.to_owned());
    }
    if config.toggles.entity_data {
        out.push(CHANNEL_ENTITY.to_owned());
    }
    if config.toggles.tweaks_data {
        out.push(CHANNEL_TWEAKS.to_owned());
    }
    if config.toggles.litematic_data {
        out.push(CHANNEL_LITEMATICS.to_owned());
    }
    if config.toggles.debug_data {
        out.push(CHANNEL_DEBUG.to_owned());
    }
    out
}

// ---------------------------------------------------------------------------
// `/servux` settings registry and command helpers.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingKind {
    Int { min: i32, max: i32 },
    Bool,
    String,
    List,
}

#[derive(Clone, Copy, Debug)]
struct SettingDef {
    provider: &'static str,
    name: &'static str,
    kind: SettingKind,
    description: &'static str,
    examples: &'static [&'static str],
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SettingView {
    provider: &'static str,
    name: &'static str,
    kind: SettingKind,
    value: String,
    default: String,
    description: &'static str,
    examples: &'static [&'static str],
}

const PERMISSION_EXAMPLES: &[&str] = &["0", "1", "2", "3", "4"];
const BOOL_EXAMPLES: &[&str] = &["true", "false"];
const STRUCTURES: &str = "structure_bounding_boxes";
const HUD: &str = "hud_data";
const ENTITY: &str = "entity_data";
const TWEAKS: &str = "tweaks_data";
const LITEMATIC: &str = "litematic_data";
const DEBUG: &str = "debug_data";
const MAIN: &str = "servux_main";

const SETTINGS: &[SettingDef] = &[
    SettingDef {
        provider: STRUCTURES,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive structure bounding boxes",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: STRUCTURES,
        name: "structures_blacklist_enabled",
        kind: SettingKind::Bool,
        description: "Whether structures in structures_blacklist are filtered out",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: STRUCTURES,
        name: "structures_whitelist_enabled",
        kind: SettingKind::Bool,
        description: "Whether only structures in structures_whitelist are sent",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: STRUCTURES,
        name: "structures_blacklist",
        kind: SettingKind::List,
        description: "Structure ids filtered out when the blacklist is enabled (comma-separated)",
        examples: &["minecraft:buried_treasure", "minecraft:fortress"],
    },
    SettingDef {
        provider: STRUCTURES,
        name: "structures_whitelist",
        kind: SettingKind::List,
        description: "Structure ids sent when the whitelist is enabled (comma-separated)",
        examples: &["minecraft:village_plains"],
    },
    SettingDef {
        provider: STRUCTURES,
        name: "update_interval",
        kind: SettingKind::Int { min: 1, max: 72000 },
        description: "Ticks between structure bounding box updates",
        examples: &["20", "40", "100"],
    },
    SettingDef {
        provider: STRUCTURES,
        name: "timeout",
        kind: SettingKind::Int { min: 0, max: 86400 },
        description: "Seconds before a structure bounding box is sent again",
        examples: &["0", "600"],
    },
    SettingDef {
        provider: HUD,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive HUD metadata",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: HUD,
        name: "update_interval",
        kind: SettingKind::Int { min: 1, max: 72000 },
        description: "Ticks between HUD metadata updates",
        examples: &["20", "40"],
    },
    SettingDef {
        provider: HUD,
        name: "share_weather_status",
        kind: SettingKind::Bool,
        description: "Whether weather changes are shared with HUD clients",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: HUD,
        name: "weather_permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive weather status",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: HUD,
        name: "share_seed",
        kind: SettingKind::Bool,
        description: "Whether the world seed is shared with HUD clients",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: HUD,
        name: "seed_permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive the world seed",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: HUD,
        name: "loggers_enabled",
        kind: SettingKind::Bool,
        description: "Whether HUD data loggers are enabled",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: HUD,
        name: "loggers_enable_list",
        kind: SettingKind::List,
        description: "HUD loggers allowed to run (comma-separated: tps, mob_caps)",
        examples: &["tps", "mob_caps", "tps,mob_caps"],
    },
    SettingDef {
        provider: HUD,
        name: "logger_permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive HUD logger data",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive entity data",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "nbt_allow_player_inventory",
        kind: SettingKind::Bool,
        description: "Whether player inventory NBT is shared with entity data clients",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "nbt_allow_player_ender_items",
        kind: SettingKind::Bool,
        description: "Whether player ender chest NBT is shared with entity data clients",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "player_inventory_permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive player inventory NBT",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "player_ender_items_permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive player ender chest NBT",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "nbt_query_override",
        kind: SettingKind::Bool,
        description: "Whether Servux overrides vanilla NBT query handling for entity data",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "nbt_query_permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required for the NBT query override",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: ENTITY,
        name: "fix_allay_gathering",
        kind: SettingKind::Bool,
        description: "Whether Servux's allay gathering fix is applied",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: TWEAKS,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive tweaks metadata",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: TWEAKS,
        name: "stackable_shulkers",
        kind: SettingKind::Bool,
        description: "Whether Tweakeroo clients may stack shulker boxes",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: TWEAKS,
        name: "stackable_shulkers_count",
        kind: SettingKind::Int { min: 1, max: 99 },
        description: "Maximum shulker box stack size shared with Tweakeroo clients",
        examples: &["1", "16", "64", "99"],
    },
    SettingDef {
        provider: TWEAKS,
        name: "stackable_shulkers_fix",
        kind: SettingKind::Bool,
        description: "Whether Servux's stackable shulker compatibility fix is applied",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: TWEAKS,
        name: "update_interval",
        kind: SettingKind::Int { min: 40, max: 1200 },
        description: "Ticks between periodic tweaks metadata syncs",
        examples: &["40", "120", "600", "1200"],
    },
    SettingDef {
        provider: LITEMATIC,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to query litematic data",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: LITEMATIC,
        name: "permission_level_paste",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to paste litematics",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: LITEMATIC,
        name: "fix_rail_rotations",
        kind: SettingKind::Bool,
        description: "Fix rail shape rotations when pasting litematic schematics",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: LITEMATIC,
        name: "fix_stairs_mirror",
        kind: SettingKind::Bool,
        description: "Fix stairs shape mirroring when pasting litematic schematics",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: LITEMATIC,
        name: "fix_chest_mirror",
        kind: SettingKind::Bool,
        description: "Fix chest type mirroring when pasting litematic schematics",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: DEBUG,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Minimum permission level required to receive the debug service",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: MAIN,
        name: "permission_level",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Base permission level of the Servux main provider",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: MAIN,
        name: "permission_level_admin",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Permission level required for Servux status and sendmeta",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: MAIN,
        name: "permission_level_easy_place",
        kind: SettingKind::Int { min: 0, max: 4 },
        description: "Permission level required for easy place validation",
        examples: PERMISSION_EXAMPLES,
    },
    SettingDef {
        provider: MAIN,
        name: "easy_place_validator_enabled",
        kind: SettingKind::Bool,
        description: "Whether the easy place validator is enabled",
        examples: BOOL_EXAMPLES,
    },
    SettingDef {
        provider: MAIN,
        name: "default_language",
        kind: SettingKind::String,
        description: "Default language Servux uses for its messages",
        examples: &["en_us"],
    },
    SettingDef {
        provider: MAIN,
        name: "debug_log",
        kind: SettingKind::Bool,
        description: "Whether Servux debug logging is enabled",
        examples: BOOL_EXAMPLES,
    },
];

fn provider_names() -> &'static [&'static str] {
    &[STRUCTURES, HUD, ENTITY, TWEAKS, LITEMATIC, DEBUG, MAIN]
}

fn setting_by_id(id: &str) -> Result<&'static SettingDef, String> {
    if let Some((provider, name)) = id.split_once(':') {
        let provider = provider_names()
            .iter()
            .copied()
            .find(|p| p.eq_ignore_ascii_case(provider))
            .ok_or_else(|| format!("Unknown setting: {id}"))?;
        SETTINGS
            .iter()
            .find(|d| d.provider == provider && d.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("Unknown setting: {id}"))
    } else {
        let mut matches = SETTINGS.iter().filter(|d| d.name.eq_ignore_ascii_case(id));
        let first = matches
            .next()
            .ok_or_else(|| format!("Unknown setting: {id}"))?;
        if matches.next().is_some() {
            return Err(format!("Ambiguous setting: {id}; use <provider>:<name>"));
        }
        Ok(first)
    }
}

fn setting_value(config: &Config, def: &SettingDef) -> String {
    match (def.provider, def.name) {
        (STRUCTURES, "permission_level") => {
            config.structure_bounding_boxes.permission_level.to_string()
        }
        (STRUCTURES, "structures_blacklist_enabled") => config
            .structure_bounding_boxes
            .structures_blacklist_enabled
            .to_string(),
        (STRUCTURES, "structures_whitelist_enabled") => config
            .structure_bounding_boxes
            .structures_whitelist_enabled
            .to_string(),
        (STRUCTURES, "structures_blacklist") => config
            .structure_bounding_boxes
            .structures_blacklist
            .join(","),
        (STRUCTURES, "structures_whitelist") => config
            .structure_bounding_boxes
            .structures_whitelist
            .join(","),
        (STRUCTURES, "update_interval") => {
            config.structure_bounding_boxes.update_interval.to_string()
        }
        (STRUCTURES, "timeout") => config.structure_bounding_boxes.timeout.to_string(),
        (HUD, "permission_level") => config.hud_data.permission_level.to_string(),
        (HUD, "update_interval") => config.hud_data.update_interval.to_string(),
        (HUD, "share_weather_status") => config.hud_data.share_weather_status.to_string(),
        (HUD, "weather_permission_level") => config.hud_data.weather_permission_level.to_string(),
        (HUD, "share_seed") => config.hud_data.share_seed.to_string(),
        (HUD, "seed_permission_level") => config.hud_data.seed_permission_level.to_string(),
        (HUD, "loggers_enabled") => config.hud_data.loggers_enabled.to_string(),
        (HUD, "loggers_enable_list") => config.hud_data.loggers_enable_list.join(","),
        (HUD, "logger_permission_level") => config.hud_data.logger_permission_level.to_string(),
        (ENTITY, "permission_level") => config.entity_data.permission_level.to_string(),
        (ENTITY, "nbt_allow_player_inventory") => {
            config.entity_data.nbt_allow_player_inventory.to_string()
        }
        (ENTITY, "nbt_allow_player_ender_items") => {
            config.entity_data.nbt_allow_player_ender_items.to_string()
        }
        (ENTITY, "player_inventory_permission_level") => config
            .entity_data
            .player_inventory_permission_level
            .to_string(),
        (ENTITY, "player_ender_items_permission_level") => config
            .entity_data
            .player_ender_items_permission_level
            .to_string(),
        (ENTITY, "nbt_query_override") => config.entity_data.nbt_query_override.to_string(),
        (ENTITY, "nbt_query_permission_level") => {
            config.entity_data.nbt_query_permission_level.to_string()
        }
        (ENTITY, "fix_allay_gathering") => config.entity_data.fix_allay_gathering.to_string(),
        (TWEAKS, "permission_level") => config.tweaks_data.permission_level.to_string(),
        (TWEAKS, "stackable_shulkers") => config.tweaks_data.stackable_shulkers.to_string(),
        (TWEAKS, "stackable_shulkers_count") => {
            config.tweaks_data.stackable_shulkers_count.to_string()
        }
        (TWEAKS, "stackable_shulkers_fix") => config.tweaks_data.stackable_shulkers_fix.to_string(),
        (TWEAKS, "update_interval") => config.tweaks_data.update_interval.to_string(),
        (LITEMATIC, "permission_level") => config.litematic_data.permission_level.to_string(),
        (LITEMATIC, "permission_level_paste") => {
            config.litematic_data.permission_level_paste.to_string()
        }
        (LITEMATIC, "fix_rail_rotations") => config.litematic_data.fix_rail_rotations.to_string(),
        (LITEMATIC, "fix_stairs_mirror") => config.litematic_data.fix_stairs_mirror.to_string(),
        (LITEMATIC, "fix_chest_mirror") => config.litematic_data.fix_chest_mirror.to_string(),
        (DEBUG, "permission_level") => config.debug_data.permission_level.to_string(),
        (MAIN, "permission_level") => config.servux_main.permission_level.to_string(),
        (MAIN, "permission_level_admin") => config.servux_main.permission_level_admin.to_string(),
        (MAIN, "permission_level_easy_place") => {
            config.servux_main.permission_level_easy_place.to_string()
        }
        (MAIN, "easy_place_validator_enabled") => {
            config.servux_main.easy_place_validator_enabled.to_string()
        }
        (MAIN, "default_language") => config.servux_main.default_language.clone(),
        (MAIN, "debug_log") => config.servux_main.debug_log.to_string(),
        _ => String::new(),
    }
}

fn normalize_setting_value(def: &SettingDef, value: &str) -> Result<String, String> {
    let invalid = || format!("Invalid value: {value}");
    match def.kind {
        SettingKind::Int { min, max } => {
            let n: i32 = value.trim().parse().map_err(|_| invalid())?;
            if !(min..=max).contains(&n) {
                return Err(invalid());
            }
            Ok(n.to_string())
        }
        SettingKind::Bool => match value.trim().to_ascii_lowercase().as_str() {
            "true" => Ok("true".to_owned()),
            "false" => Ok("false".to_owned()),
            _ => Err(invalid()),
        },
        SettingKind::String => {
            let text = value.trim();
            if text.is_empty() {
                Err(invalid())
            } else {
                Ok(text.to_owned())
            }
        }
        SettingKind::List => {
            let items: Vec<&str> = value
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .collect();
            Ok(items.join(","))
        }
    }
}

fn store_setting_value(config: &mut Config, def: &SettingDef, canonical: &str) {
    let int = || canonical.parse::<i32>().unwrap_or(0);
    let bool = || canonical == "true";
    let list = || -> Vec<String> {
        if canonical.is_empty() {
            Vec::new()
        } else {
            canonical.split(',').map(str::to_owned).collect()
        }
    };
    match (def.provider, def.name) {
        (STRUCTURES, "permission_level") => {
            config.structure_bounding_boxes.permission_level = int()
        }
        (STRUCTURES, "structures_blacklist_enabled") => {
            config.structure_bounding_boxes.structures_blacklist_enabled = bool()
        }
        (STRUCTURES, "structures_whitelist_enabled") => {
            config.structure_bounding_boxes.structures_whitelist_enabled = bool()
        }
        (STRUCTURES, "structures_blacklist") => {
            config.structure_bounding_boxes.structures_blacklist = list()
        }
        (STRUCTURES, "structures_whitelist") => {
            config.structure_bounding_boxes.structures_whitelist = list()
        }
        (STRUCTURES, "update_interval") => config.structure_bounding_boxes.update_interval = int(),
        (STRUCTURES, "timeout") => config.structure_bounding_boxes.timeout = int(),
        (HUD, "permission_level") => config.hud_data.permission_level = int(),
        (HUD, "update_interval") => config.hud_data.update_interval = int(),
        (HUD, "share_weather_status") => config.hud_data.share_weather_status = bool(),
        (HUD, "weather_permission_level") => config.hud_data.weather_permission_level = int(),
        (HUD, "share_seed") => config.hud_data.share_seed = bool(),
        (HUD, "seed_permission_level") => config.hud_data.seed_permission_level = int(),
        (HUD, "loggers_enabled") => config.hud_data.loggers_enabled = bool(),
        (HUD, "loggers_enable_list") => config.hud_data.loggers_enable_list = list(),
        (HUD, "logger_permission_level") => config.hud_data.logger_permission_level = int(),
        (ENTITY, "permission_level") => config.entity_data.permission_level = int(),
        (ENTITY, "nbt_allow_player_inventory") => {
            config.entity_data.nbt_allow_player_inventory = bool()
        }
        (ENTITY, "nbt_allow_player_ender_items") => {
            config.entity_data.nbt_allow_player_ender_items = bool()
        }
        (ENTITY, "player_inventory_permission_level") => {
            config.entity_data.player_inventory_permission_level = int()
        }
        (ENTITY, "player_ender_items_permission_level") => {
            config.entity_data.player_ender_items_permission_level = int()
        }
        (ENTITY, "nbt_query_override") => config.entity_data.nbt_query_override = bool(),
        (ENTITY, "nbt_query_permission_level") => {
            config.entity_data.nbt_query_permission_level = int()
        }
        (ENTITY, "fix_allay_gathering") => config.entity_data.fix_allay_gathering = bool(),
        (TWEAKS, "permission_level") => config.tweaks_data.permission_level = int(),
        (TWEAKS, "stackable_shulkers") => config.tweaks_data.stackable_shulkers = bool(),
        (TWEAKS, "stackable_shulkers_count") => config.tweaks_data.stackable_shulkers_count = int(),
        (TWEAKS, "stackable_shulkers_fix") => config.tweaks_data.stackable_shulkers_fix = bool(),
        (TWEAKS, "update_interval") => config.tweaks_data.update_interval = int(),
        (LITEMATIC, "permission_level") => config.litematic_data.permission_level = int(),
        (LITEMATIC, "permission_level_paste") => {
            config.litematic_data.permission_level_paste = int()
        }
        (LITEMATIC, "fix_rail_rotations") => config.litematic_data.fix_rail_rotations = bool(),
        (LITEMATIC, "fix_stairs_mirror") => config.litematic_data.fix_stairs_mirror = bool(),
        (LITEMATIC, "fix_chest_mirror") => config.litematic_data.fix_chest_mirror = bool(),
        (DEBUG, "permission_level") => config.debug_data.permission_level = int(),
        (MAIN, "permission_level") => config.servux_main.permission_level = int(),
        (MAIN, "permission_level_admin") => config.servux_main.permission_level_admin = int(),
        (MAIN, "permission_level_easy_place") => {
            config.servux_main.permission_level_easy_place = int()
        }
        (MAIN, "easy_place_validator_enabled") => {
            config.servux_main.easy_place_validator_enabled = bool()
        }
        (MAIN, "default_language") => config.servux_main.default_language = canonical.to_owned(),
        (MAIN, "debug_log") => config.servux_main.debug_log = bool(),
        _ => {}
    }
}

fn settings_for(config: &Config) -> Vec<SettingView> {
    let defaults = Config::default();
    SETTINGS
        .iter()
        .map(|def| SettingView {
            provider: def.provider,
            name: def.name,
            kind: def.kind,
            value: setting_value(config, def),
            default: setting_value(&defaults, def),
            description: def.description,
            examples: def.examples,
        })
        .collect()
}

fn setting_line(view: &SettingView) -> String {
    format!("{}:{} = {}", view.provider, view.name, view.value)
}

fn kind_label(kind: SettingKind) -> String {
    match kind {
        SettingKind::Int { min, max } => format!("integer ({min}..={max})"),
        SettingKind::Bool => "boolean (true/false)".to_owned(),
        SettingKind::String => "string (non-empty)".to_owned(),
        SettingKind::List => "comma-separated list".to_owned(),
    }
}

fn info_lines(view: &SettingView) -> Vec<String> {
    let mut out = vec![
        format!("{} ({}:{})", view.name, view.provider, view.name),
        format!("Type: {} - {}", kind_label(view.kind), view.description),
        format!("Value: {}", view.value),
        format!("Default: {}", view.default),
    ];
    if !view.examples.is_empty() {
        out.push(format!("Examples: {}", view.examples.join(", ")));
    }
    out
}

fn search_settings(config: &Config, query: &str) -> Vec<SettingView> {
    let parts: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if parts.is_empty() {
        return Vec::new();
    }
    settings_for(config)
        .into_iter()
        .filter(|view| {
            let provider = view.provider.to_lowercase();
            let name = view.name.to_lowercase();
            let description = view.description.to_lowercase();
            parts.iter().all(|part| {
                provider.contains(part.as_str())
                    || name.contains(part.as_str())
                    || description.contains(part.as_str())
            })
        })
        .collect()
}

fn status_lines(sx: &Servux) -> Vec<String> {
    let toggles = &sx.config.toggles;
    let state = |on: bool| if on { "enabled" } else { "disabled" };
    let channels = enabled_channels(&sx.config);
    let mut out = vec![
        format!("Servux: {}", protocol::SERVUX_MOD_STRING),
        format!(
            "structure_bounding_boxes: {}",
            state(toggles.structure_bounding_boxes)
        ),
        format!("hud_data: {}", state(toggles.hud_data)),
        format!("entity_data: {}", state(toggles.entity_data)),
        format!("tweaks_data: {}", state(toggles.tweaks_data)),
        format!("litematic_data: {}", state(toggles.litematic_data)),
        format!("debug_data: {}", state(toggles.debug_data)),
        "servux_main: enabled".to_owned(),
        format!(
            "Channels: {}",
            if channels.is_empty() {
                "none".to_owned()
            } else {
                channels.join(", ")
            }
        ),
    ];
    let dirty = if sx.config_dirty { " (modified)" } else { "" };
    out.push(format!("Config: {}{dirty}", sx.config_path.display()));
    out
}

impl Servux {
    fn settings(&self) -> Vec<SettingView> {
        settings_for(&self.config)
    }

    fn settings_for_provider(&self, provider: &str) -> Option<Vec<SettingView>> {
        let canonical = provider_names()
            .iter()
            .copied()
            .find(|p| p.eq_ignore_ascii_case(provider))?;
        Some(
            self.settings()
                .into_iter()
                .filter(|view| view.provider == canonical)
                .collect(),
        )
    }

    #[cfg(test)]
    fn get_setting(&self, id: &str) -> Result<String, String> {
        let def = setting_by_id(id)?;
        Ok(setting_value(&self.config, def))
    }

    fn default_setting(&self, id: &str) -> Result<String, String> {
        let def = setting_by_id(id)?;
        Ok(setting_value(&Config::default(), def))
    }

    fn set_setting(&mut self, id: &str, value: &str) -> Result<String, String> {
        let def = setting_by_id(id)?;
        let canonical = normalize_setting_value(def, value)?;
        store_setting_value(&mut self.config, def, &canonical);
        self.config_dirty = true;
        Ok(canonical)
    }
}

fn refresh_commands(game: &mut Game) {
    game.resend_commands_filtered();
}

fn invalid_argument() -> Line {
    Line::Failure(Text::literal("Incorrect argument for command"))
}

/// `/servux ...` for a source of `permission`: `args` is the text after
/// `servux` (empty or starting with a space). Answers through
/// [`super::commands::answer`].
pub(crate) fn run_command(game: &mut Game, sx: &mut Servux, args: &str, permission: u8) -> bool {
    let text = args.trim();
    let (sub, rest) = match text.find(char::is_whitespace) {
        Some(i) => (&text[..i], text[i..].trim()),
        None => (text, ""),
    };
    let admin_level = sx.config.servux_main.permission_level_admin;
    let lines: Vec<Line> = match sub {
        "" | "status" => {
            if !allowed(permission, admin_level) {
                vec![Line::Unknown]
            } else {
                status_lines(sx)
                    .into_iter()
                    .map(|line| Line::Quiet(Text::literal(line)))
                    .collect()
            }
        }
        "sendmeta" => {
            if !allowed(permission, admin_level) {
                vec![Line::Unknown]
            } else if game.lan.is_none() {
                vec![Line::Failure(Text::literal(
                    "Servux: no LAN host is running",
                ))]
            } else {
                let Some(mut host) = game.lan.take() else {
                    return true;
                };
                let conns: Vec<u32> = host
                    .hub
                    .guests
                    .iter()
                    .filter(|g| g.placed && !plugin_channels::client_channels(g.uuid).is_empty())
                    .map(|g| g.conn)
                    .collect();
                let mut count = 0usize;
                for conn in conns {
                    let Some(uuid) = host.hub.guest(conn).map(|g| g.uuid) else {
                        continue;
                    };
                    sx.sent_join.remove(&uuid);
                    sx.player_joined(game, &mut host, conn);
                    count += 1;
                }
                game.lan = Some(host);
                vec![Line::Success(Text::literal(format!(
                    "Servux metadata sent to {count} player(s)"
                )))]
            }
        }
        "reload" | "save" | "list" | "info" | "set" | "search" => {
            if permission < 4 {
                vec![Line::Unknown]
            } else {
                match sub {
                    "reload" => {
                        sx.reload_config();
                        refresh_commands(game);
                        vec![Line::Success(Text::literal("Servux config reloaded"))]
                    }
                    "save" => match sx.save_config() {
                        Ok(()) => vec![Line::Success(Text::literal("Servux config saved"))],
                        Err(e) => vec![Line::Failure(Text::literal(format!(
                            "Servux config save failed: {e}"
                        )))],
                    },
                    "list" => {
                        let provider = rest.split_whitespace().next();
                        let views = match provider {
                            Some(name) => match sx.settings_for_provider(name) {
                                Some(views) => views,
                                None => {
                                    answer(
                                        game,
                                        vec![Line::Failure(Text::literal(format!(
                                            "Unknown data provider: {name}"
                                        )))],
                                    );
                                    return true;
                                }
                            },
                            None => sx.settings(),
                        };
                        if views.is_empty() {
                            vec![Line::Quiet(Text::literal("No settings"))]
                        } else {
                            views
                                .iter()
                                .map(|view| Line::Quiet(Text::literal(setting_line(view))))
                                .collect()
                        }
                    }
                    "info" => {
                        let Some(id) = rest.split_whitespace().next() else {
                            answer(game, vec![invalid_argument()]);
                            return true;
                        };
                        match setting_by_id(id) {
                            Ok(def) => {
                                let view = sx
                                    .settings()
                                    .into_iter()
                                    .find(|v| v.provider == def.provider && v.name == def.name)
                                    .expect("setting def is in the registry");
                                info_lines(&view)
                                    .into_iter()
                                    .map(|line| Line::Quiet(Text::literal(line)))
                                    .collect()
                            }
                            Err(e) => vec![Line::Failure(Text::literal(e))],
                        }
                    }
                    "set" => {
                        let (id, given) = match rest.find(char::is_whitespace) {
                            Some(i) => (&rest[..i], rest[i..].trim()),
                            None => (rest, ""),
                        };
                        if id.is_empty() {
                            answer(game, vec![invalid_argument()]);
                            return true;
                        }
                        let value = if given.is_empty() {
                            match sx.default_setting(id) {
                                Ok(value) => value,
                                Err(e) => {
                                    answer(game, vec![Line::Failure(Text::literal(e))]);
                                    return true;
                                }
                            }
                        } else {
                            given.to_owned()
                        };
                        match sx.set_setting(id, &value) {
                            Ok(canonical) => {
                                let def = match setting_by_id(id) {
                                    Ok(def) => def,
                                    Err(e) => {
                                        answer(game, vec![Line::Failure(Text::literal(e))]);
                                        return true;
                                    }
                                };
                                refresh_commands(game);
                                vec![Line::Success(Text::literal(format!(
                                    "Set {}:{} to {}",
                                    def.provider, def.name, canonical
                                )))]
                            }
                            Err(e) => vec![Line::Failure(Text::literal(e))],
                        }
                    }
                    "search" => {
                        let query = rest.trim();
                        if query.is_empty() {
                            answer(game, vec![invalid_argument()]);
                            return true;
                        }
                        let views = search_settings(&sx.config, query);
                        if views.is_empty() {
                            vec![Line::Quiet(Text::literal(format!(
                                "No settings match '{query}'"
                            )))]
                        } else {
                            let mut lines = vec![Line::Quiet(Text::literal(format!(
                                "{} setting(s) match '{query}'",
                                views.len()
                            )))];
                            lines.extend(
                                views
                                    .iter()
                                    .map(|view| Line::Quiet(Text::literal(setting_line(view)))),
                            );
                            lines
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
        _ => {
            if !allowed(permission, admin_level) {
                vec![Line::Unknown]
            } else {
                vec![invalid_argument()]
            }
        }
    };
    answer(game, lines);
    true
}

/// Completions for the text after `servux`, as typed so far: the byte offset
/// in `args` the suggestions replace, and the candidates.
pub(crate) fn complete(args: &str, permission: u8) -> Option<(usize, Vec<String>)> {
    let admin_level = super::with_state(|s| {
        s.servux
            .as_ref()
            .map(|sx| sx.config.servux_main.permission_level_admin)
    })
    .flatten()?;
    complete_with(args, permission, admin_level)
}

fn complete_with(args: &str, permission: u8, admin_level: i32) -> Option<(usize, Vec<String>)> {
    if !allowed(permission, admin_level) {
        return None;
    }
    let s = args.strip_prefix(' ')?;
    let base = 1usize;
    let words: Vec<&str> = s.split(' ').collect();
    let offset = |index: usize| base + words[..index].iter().map(|w| w.len() + 1).sum::<usize>();
    let prefix = |items: Vec<String>, start: usize, typed: &str| {
        let typed = typed.to_lowercase();
        let mut list: Vec<String> = items
            .into_iter()
            .filter(|item| item.to_lowercase().starts_with(&typed))
            .collect();
        list.sort_by_key(|item| item.to_lowercase());
        list.dedup();
        Some((start, list))
    };
    match words.as_slice() {
        [typed] => {
            let mut items = vec!["status".to_owned(), "sendmeta".to_owned()];
            if permission >= 4 {
                for sub in ["reload", "save", "set", "info", "list", "search"] {
                    items.push(sub.to_owned());
                }
            }
            prefix(items, base, typed)
        }
        ["list", typed] if permission >= 4 => prefix(
            provider_names().iter().map(|p| (*p).to_owned()).collect(),
            offset(1),
            typed,
        ),
        ["info", typed] | ["set", typed] if permission >= 4 => prefix(
            SETTINGS
                .iter()
                .map(|def| format!("{}:{}", def.provider, def.name))
                .collect(),
            offset(1),
            typed,
        ),
        ["set", setting, typed] if permission >= 4 => {
            let def = setting_by_id(setting).ok()?;
            let mut values: Vec<String> = def.examples.iter().map(|v| (*v).to_owned()).collect();
            let default = setting_value(&Config::default(), def);
            if !default.is_empty() && !values.contains(&default) {
                values.push(default);
            }
            prefix(values, offset(2), typed)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// NBT helpers.

fn string(s: &str) -> Tag {
    Tag::String(JavaString::from(s))
}

fn empty_compound() -> Tag {
    Tag::Compound(Compound::new())
}

fn encode_nbt(tag: &Tag) -> Vec<u8> {
    horizon_world::nbt::write_network(tag, Default::default()).unwrap_or_default()
}

fn nbt_int(tag: &Tag, key: &str) -> Option<i32> {
    match tag.get(key)? {
        Tag::Byte(v) => Some(i32::from(*v)),
        Tag::Short(v) => Some(i32::from(*v)),
        Tag::Int(v) => Some(*v),
        Tag::Long(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}

/// A boolean NBT value like [`Tag::as_bool`], with its key matched ignoring
/// ASCII case: newer MiniHUD builds send the HUD logger request keys as
/// `"TPS"`/`"MOB_CAPS"` while the metadata advertises `tps`/`mob_caps`.
fn nbt_flag_ignore_ascii_case(tag: &Tag, key: &str) -> bool {
    let Tag::Compound(map) = tag else {
        return false;
    };
    for (name, value) in map {
        if name.to_string_lossy().eq_ignore_ascii_case(key) {
            return match value {
                Tag::Byte(v) => *v != 0,
                Tag::Short(v) => *v != 0,
                Tag::Int(v) => *v != 0,
                Tag::Long(v) => *v != 0,
                _ => false,
            };
        }
    }
    false
}

/// The canonical HUD logger names a type-8 request asks for, keeping only
/// the loggers enabled in `loggers_enable_list`.
fn logger_request_names(tag: &Tag, enabled: &[String]) -> HashSet<&'static str> {
    let allow = |name: &str| enabled.iter().any(|known| known == name);
    let mut names = HashSet::new();
    if nbt_flag_ignore_ascii_case(tag, "tps") && allow("tps") {
        names.insert("tps");
    }
    if nbt_flag_ignore_ascii_case(tag, "mob_caps") && allow("mob_caps") {
        names.insert("mob_caps");
    }
    names
}

/// `varint(type) + NBT body`: the `servux:hud_metadata` packet layout.
fn hud_nbt_payload(type_id: i32, nbt: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + nbt.len());
    protocol::write_varint(&mut out, type_id);
    protocol::write_nbt_body(&mut out, nbt);
    out
}

fn send_custom(guest: &Guest, channel: &str, data: Vec<u8>) {
    guest.send(&C::CustomPayload(CustomPayload {
        channel: channel.to_owned(),
        data,
    }));
}

// ---------------------------------------------------------------------------
// Server state.

struct PlayerStructures {
    dimension: String,
    /// Start chunk -> hub tick it was last sent or refreshed.
    sent: HashMap<(i32, i32), u64>,
}

/// Servux is used from the dedicated server's single game thread.
pub(crate) struct Servux {
    pub config: Config,
    config_path: PathBuf,
    config_dirty: bool,
    structures: HashMap<u128, PlayerStructures>,
    hud: HashSet<u128>,
    entities: HashSet<u128>,
    tweaks: HashSet<u128>,
    litematics: HashSet<u128>,
    debug: HashSet<u128>,
    debug_services: HashMap<u128, Vec<String>>,
    /// The raw NBT a debug client confirmed or registered with.
    debug_nbt: HashMap<u128, Tag>,
    /// Per debug subscriber, the `(dimension, structure id, start chunk x, start chunk z)`
    /// starts already sent on `minecraft:debug/structures`.
    debug_sent_structures: HashMap<u128, HashSet<(String, String, i32, i32)>>,
    splitter: HashMap<(u128, &'static str), SplitterSession>,
    transmit: TransmitSessions,
    sent_join: HashMap<u128, HashSet<String>>,
    last_spawn: HashMap<String, ([i32; 3], i32)>,
    last_weather: HashMap<String, (bool, bool)>,
    loggers: HashMap<u128, HashSet<&'static str>>,
}

#[derive(Clone, Copy)]
enum EntityChannel {
    Entity,
    Tweaks,
}

impl EntityChannel {
    fn channel(self) -> &'static str {
        match self {
            Self::Entity => CHANNEL_ENTITY,
            Self::Tweaks => CHANNEL_TWEAKS,
        }
    }
}

fn allowed(permission: u8, required: i32) -> bool {
    i32::from(permission) >= required
}

fn requester(host: &LanHost, gi: usize) -> Option<(u32, u128, u8)> {
    let g = host.hub.guests.get(gi)?;
    Some((g.conn, g.uuid, g.permission))
}

fn guest_brief(host: &LanHost, conn: u32) -> Option<(u128, u8, String, i32)> {
    let g = host.hub.guest(conn)?;
    Some((g.uuid, g.permission, g.dimension.clone(), g.view_distance))
}

/// The connections of the debug-service subscribers in `dimension` that may receive a
/// relayed vanilla debug payload: registered, placed, in that dimension and permitted.
/// Pure so the relay recipient rules can be tested without a live host.
fn debug_recipient_conns<'a>(
    debug: &HashSet<u128>,
    required_permission: i32,
    dimension: &str,
    guests: impl IntoIterator<Item = (u32, u128, bool, &'a str, u8)>,
) -> Vec<u32> {
    let mut conns = Vec::new();
    for (conn, uuid, placed, guest_dimension, permission) in guests {
        if !placed
            || guest_dimension != dimension
            || !debug.contains(&uuid)
            || !allowed(permission, required_permission)
        {
            continue;
        }
        conns.push(conn);
    }
    conns
}

impl Servux {
    pub(crate) fn load(_world_dir: &Path) -> Self {
        // Servux reads its config from `<cwd>/config/servux.json` (as the
        // Fabric mod does in its server config folder).
        let path = std::env::current_dir()
            .map(|dir| dir.join("config").join("servux.json"))
            .unwrap_or_else(|_| PathBuf::from("config").join("servux.json"));
        let text = std::fs::read_to_string(&path).ok();
        let (config, warnings) = Config::parse(text.as_deref(), &path);
        for warning in warnings {
            crate::game::dedicated::log("WARN", &warning);
        }
        let channels = enabled_channels(&config);
        crate::game::dedicated::log(
            "INFO",
            &format!(
                "Servux 0.6.1: providers: {}",
                if channels.is_empty() {
                    "none".to_owned()
                } else {
                    channels.join(", ")
                }
            ),
        );
        Self {
            config,
            config_path: path,
            config_dirty: false,
            structures: HashMap::new(),
            hud: HashSet::new(),
            entities: HashSet::new(),
            tweaks: HashSet::new(),
            litematics: HashSet::new(),
            debug: HashSet::new(),
            debug_services: HashMap::new(),
            debug_nbt: HashMap::new(),
            debug_sent_structures: HashMap::new(),
            splitter: HashMap::new(),
            transmit: TransmitSessions::new(),
            sent_join: HashMap::new(),
            last_spawn: HashMap::new(),
            last_weather: HashMap::new(),
            loggers: HashMap::new(),
        }
    }

    /// Re-reads `config/servux.json`, logging any parse warnings.
    pub(crate) fn reload_config(&mut self) {
        let text = std::fs::read_to_string(&self.config_path).ok();
        let (config, warnings) = Config::parse(text.as_deref(), &self.config_path);
        for warning in warnings {
            crate::game::dedicated::log("WARN", &warning);
        }
        self.config = config;
        self.config_dirty = false;
        self.update_debug_relay_active();
    }

    /// Writes the full config to `config/servux.json`.
    pub(crate) fn save_config(&mut self) -> Result<(), String> {
        save_config_file(&self.config_path, &self.config)?;
        self.config_dirty = false;
        Ok(())
    }

    /// Saves the config when `/servux set` changed it.
    pub(crate) fn save_if_dirty(&mut self) {
        if !self.config_dirty {
            return;
        }
        match self.save_config() {
            Ok(()) => crate::game::dedicated::log(
                "INFO",
                &format!("Servux: config saved to {}", self.config_path.display()),
            ),
            Err(e) => {
                crate::game::dedicated::log("WARN", &format!("Servux: could not save config: {e}"))
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        for uuid in self.known_uuids() {
            plugin_channels::clear_client_channels(uuid);
        }
        self.structures.clear();
        self.hud.clear();
        self.entities.clear();
        self.tweaks.clear();
        self.litematics.clear();
        self.debug.clear();
        self.debug_services.clear();
        self.debug_nbt.clear();
        self.debug_sent_structures.clear();
        self.splitter.clear();
        self.transmit.clear();
        self.sent_join.clear();
        self.last_spawn.clear();
        self.last_weather.clear();
        self.loggers.clear();
        self.update_debug_relay_active();
    }

    fn known_uuids(&self) -> HashSet<u128> {
        let mut uuids: HashSet<u128> = HashSet::new();
        uuids.extend(self.structures.keys().copied());
        uuids.extend(self.hud.iter().copied());
        uuids.extend(self.entities.iter().copied());
        uuids.extend(self.tweaks.iter().copied());
        uuids.extend(self.litematics.iter().copied());
        uuids.extend(self.debug.iter().copied());
        uuids.extend(self.debug_services.keys().copied());
        uuids.extend(self.debug_nbt.keys().copied());
        uuids.extend(self.debug_sent_structures.keys().copied());
        uuids.extend(self.sent_join.keys().copied());
        uuids.extend(self.loggers.keys().copied());
        uuids
    }

    pub(crate) fn player_left(&mut self, uuid: u128) {
        self.structures.remove(&uuid);
        self.hud.remove(&uuid);
        self.entities.remove(&uuid);
        self.tweaks.remove(&uuid);
        self.litematics.remove(&uuid);
        self.debug.remove(&uuid);
        self.debug_services.remove(&uuid);
        self.debug_nbt.remove(&uuid);
        self.debug_sent_structures.remove(&uuid);
        self.sent_join.remove(&uuid);
        self.loggers.remove(&uuid);
        self.splitter.retain(|(player, _), _| *player != uuid);
        self.transmit.remove_player(uuid);
        self.update_debug_relay_active();
    }

    // ---- provider setup -------------------------------------------------

    fn mark_sent(&mut self, uuid: u128, channel: &str) {
        self.sent_join
            .entry(uuid)
            .or_default()
            .insert(channel.to_owned());
    }

    fn setup_provider(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        conn: u32,
        uuid: u128,
        permission: u8,
        dim: &str,
        view: i32,
        channel: &str,
    ) {
        match channel {
            CHANNEL_STRUCTURES => {
                if self.config.toggles.structure_bounding_boxes
                    && allowed(
                        permission,
                        self.config.structure_bounding_boxes.permission_level,
                    )
                {
                    self.register_structures(game, host, conn, uuid, dim.to_owned(), view);
                }
            }
            CHANNEL_HUD => {
                if self.config.toggles.hud_data
                    && allowed(permission, self.config.hud_data.permission_level)
                {
                    self.register_hud(game, host, conn, uuid, permission);
                }
            }
            CHANNEL_ENTITY => {
                if self.config.toggles.entity_data
                    && allowed(permission, self.config.entity_data.permission_level)
                {
                    self.register_entity_channel(host, conn, uuid, EntityChannel::Entity);
                }
            }
            CHANNEL_TWEAKS => {
                if self.config.toggles.tweaks_data
                    && allowed(permission, self.config.tweaks_data.permission_level)
                {
                    self.register_entity_channel(host, conn, uuid, EntityChannel::Tweaks);
                }
            }
            CHANNEL_LITEMATICS => {
                if self.config.toggles.litematic_data
                    && allowed(permission, self.config.litematic_data.permission_level)
                {
                    self.register_litematics(host, conn, uuid);
                }
            }
            CHANNEL_DEBUG => {
                if self.config.toggles.debug_data
                    && allowed(permission, self.config.debug_data.permission_level)
                {
                    self.mark_sent(uuid, CHANNEL_DEBUG);
                    let payload =
                        debug::debug_encode(&DebugPacket::Metadata(debug::metadata_nbt()));
                    if let Some(g) = host.hub.guest(conn) {
                        send_custom(g, CHANNEL_DEBUG, payload);
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn player_joined(&mut self, game: &mut Game, host: &mut LanHost, conn: u32) {
        let Some((uuid, permission, dim, view)) = guest_brief(host, conn) else {
            return;
        };
        let channels = plugin_channels::client_channels(uuid);
        // Vanilla and Horizon clients register no channels: stay silent.
        if channels.is_empty() {
            return;
        }
        let already = self.sent_join.get(&uuid).cloned().unwrap_or_default();
        for channel in [
            CHANNEL_STRUCTURES,
            CHANNEL_HUD,
            CHANNEL_ENTITY,
            CHANNEL_TWEAKS,
            CHANNEL_LITEMATICS,
            CHANNEL_DEBUG,
        ] {
            if !channels.iter().any(|known| known.as_str() == channel) || already.contains(channel)
            {
                continue;
            }
            self.setup_provider(game, host, conn, uuid, permission, &dim, view, channel);
        }
    }

    pub(crate) fn channels_changed(&mut self, game: &mut Game, host: &mut LanHost, conn: u32) {
        let Some((uuid, permission, dim, view)) = guest_brief(host, conn) else {
            return;
        };
        let channels = plugin_channels::client_channels(uuid);
        for channel in [
            CHANNEL_STRUCTURES,
            CHANNEL_HUD,
            CHANNEL_ENTITY,
            CHANNEL_TWEAKS,
            CHANNEL_LITEMATICS,
            CHANNEL_DEBUG,
        ] {
            if !channels.iter().any(|known| known.as_str() == channel) {
                if let Some(set) = self.sent_join.get_mut(&uuid) {
                    set.remove(channel);
                }
                if channel == CHANNEL_DEBUG {
                    self.remove_debug_subscriber(uuid);
                }
                continue;
            }
            if self
                .sent_join
                .get(&uuid)
                .is_some_and(|set| set.contains(channel))
            {
                continue;
            }
            self.setup_provider(game, host, conn, uuid, permission, &dim, view, channel);
        }
    }

    // ---- structures -----------------------------------------------------

    fn register_structures(
        &mut self,
        game: &Game,
        host: &mut LanHost,
        conn: u32,
        uuid: u128,
        dim: String,
        view: i32,
    ) {
        self.mark_sent(uuid, CHANNEL_STRUCTURES);
        self.structures.insert(
            uuid,
            PlayerStructures {
                dimension: dim.clone(),
                sent: HashMap::new(),
            },
        );
        let metadata =
            structures::structures_encode(&StructuresPacket::Metadata(structures::metadata_nbt()));
        if let Some(g) = host.hub.guest(conn) {
            send_custom(g, CHANNEL_STRUCTURES, metadata);
        }
        let Some(chunk) = host.hub.guest(conn).map(Guest::chunk) else {
            return;
        };
        let cfg = self.config.structure_bounding_boxes.clone();
        let entries = collect_structure_entries(game, &cfg, chunk, view + 2);
        let now = host.hub.ticks;
        if let Some(state) = self.structures.get_mut(&uuid) {
            state.dimension = dim;
            for entry in &entries {
                state.sent.insert((entry.chunk_x, entry.chunk_z), now);
            }
        }
        let nbt = structures::structure_data_nbt(&entries);
        for payload in structures::split_structure_data(&nbt) {
            if let Some(g) = host.hub.guest(conn) {
                send_custom(g, CHANNEL_STRUCTURES, payload);
            }
        }
    }

    fn sync_structures(&mut self, game: &Game, host: &LanHost, conn: u32, uuid: u128) {
        let Some((dimension, view, chunk)) = host
            .hub
            .guest(conn)
            .map(|g| (g.dimension.clone(), g.view_distance, g.chunk()))
        else {
            return;
        };
        let Some(state) = self.structures.get(&uuid) else {
            return;
        };
        if state.dimension.as_str() != dimension.as_str() {
            return;
        }
        let view = view.max(2);
        let radius = view + 2;
        let entries =
            collect_structure_entries(game, &self.config.structure_bounding_boxes, chunk, radius);
        let now = host.hub.ticks;
        let timeout_ticks = u64::from(self.config.structure_bounding_boxes.timeout.max(0) as u32)
            .saturating_mul(20);
        let Some(state) = self.structures.get_mut(&uuid) else {
            return;
        };
        state.sent.retain(|&(cx, cz), _| {
            (cx - chunk.0).abs() <= radius && (cz - chunk.1).abs() <= radius
        });
        let mut due = Vec::new();
        let mut chunk_due: HashMap<(i32, i32), bool> = HashMap::new();
        for entry in entries {
            let key = (entry.chunk_x, entry.chunk_z);
            let send = *chunk_due.entry(key).or_insert_with(|| {
                let send = match state.sent.get(&key) {
                    None => true,
                    Some(&last) => now.saturating_sub(last) >= timeout_ticks,
                };
                if send {
                    state.sent.insert(key, now);
                }
                send
            });
            if send {
                due.push(entry);
            }
        }
        if due.is_empty() {
            return;
        }
        let nbt = structures::structure_data_nbt(&due);
        for payload in structures::split_structure_data(&nbt) {
            if let Some(g) = host.hub.guest(conn) {
                send_custom(g, CHANNEL_STRUCTURES, payload);
            }
        }
    }

    fn structures_tick(&mut self, game: &Game, host: &LanHost, now: u64) {
        let interval = self.config.structure_bounding_boxes.update_interval.max(1) as u64;
        if now % interval != 0 {
            return;
        }
        let uuids: Vec<u128> = self.structures.keys().copied().collect();
        let dim = game.dim.id().to_owned();
        for uuid in uuids {
            let Some(conn) = host
                .hub
                .guests
                .iter()
                .find(|g| g.uuid == uuid && host.hub.here(g))
                .map(|g| g.conn)
            else {
                continue;
            };
            let Some(permission) = host.hub.guest(conn).map(|g| g.permission) else {
                continue;
            };
            if !allowed(
                permission,
                self.config.structure_bounding_boxes.permission_level,
            ) {
                continue;
            }
            if let Some(state) = self.structures.get_mut(&uuid)
                && state.dimension.as_str() != dim.as_str()
            {
                state.dimension = dim.clone();
                state.sent.clear();
            }
            self.sync_structures(game, host, conn, uuid);
        }
    }

    // ---- HUD ------------------------------------------------------------

    fn include_seed(&self, permission: u8) -> bool {
        self.config.hud_data.share_seed
            && allowed(permission, self.config.hud_data.seed_permission_level)
    }

    fn hud_metadata_nbt(&self, game: &Game, permission: u8) -> Vec<u8> {
        let spawn = spawn_pos(game);
        let mut entries = vec![
            ("name", string("hud_data")),
            ("id", string(CHANNEL_HUD)),
            ("version", Tag::Int(HUD_VERSION)),
            ("servux", string(protocol::SERVUX_MOD_STRING)),
            ("spawnPosX", Tag::Int(spawn[0])),
            ("spawnPosY", Tag::Int(spawn[1])),
            ("spawnPosZ", Tag::Int(spawn[2])),
            ("spawnChunkRadius", Tag::Int(spawn_chunk_radius(game))),
        ];
        if self.include_seed(permission) {
            entries.push(("worldSeed", Tag::Long(game.level.seed)));
        }
        if self.config.hud_data.loggers_enabled {
            let has = |name: &str| {
                self.config
                    .hud_data
                    .loggers_enable_list
                    .iter()
                    .any(|known| known == name)
            };
            entries.push((
                "Loggers",
                Tag::compound([
                    ("tps", Tag::Byte(i8::from(has("tps")))),
                    ("mob_caps", Tag::Byte(i8::from(has("mob_caps")))),
                ]),
            ));
        }
        encode_nbt(&Tag::compound(entries))
    }

    fn spawn_metadata_nbt(
        &self,
        game: &Game,
        permission: u8,
        channel: &str,
        version: i32,
    ) -> Vec<u8> {
        let spawn = spawn_pos(game);
        let mut entries = vec![
            ("id", string(channel)),
            ("servux", string(protocol::SERVUX_MOD_STRING)),
            ("version", Tag::Int(version)),
            ("spawnPosX", Tag::Int(spawn[0])),
            ("spawnPosY", Tag::Int(spawn[1])),
            ("spawnPosZ", Tag::Int(spawn[2])),
            ("spawnChunkRadius", Tag::Int(spawn_chunk_radius(game))),
        ];
        if self.include_seed(permission) {
            entries.push(("worldSeed", Tag::Long(game.level.seed)));
        }
        encode_nbt(&Tag::compound(entries))
    }

    fn register_hud(&mut self, game: &Game, host: &LanHost, conn: u32, uuid: u128, permission: u8) {
        self.mark_sent(uuid, CHANNEL_HUD);
        self.hud.insert(uuid);
        let nbt = self.hud_metadata_nbt(game, permission);
        if let Some(g) = host.hub.guest(conn) {
            send_custom(g, CHANNEL_HUD, hud_nbt_payload(HUD_METADATA, &nbt));
        }
    }

    fn weather_nbt(&self, raining: bool, thundering: bool) -> Vec<u8> {
        encode_nbt(&Tag::compound([
            ("id", string(CHANNEL_HUD)),
            ("servux", string(protocol::SERVUX_MOD_STRING)),
            ("isRaining", Tag::Byte(i8::from(raining))),
            ("isThundering", Tag::Byte(i8::from(thundering))),
        ]))
    }

    fn hud_tick(&mut self, game: &Game, host: &LanHost) {
        let players: Vec<(u32, u8)> = host
            .hub
            .guests
            .iter()
            .filter(|g| host.hub.here(g) && self.hud.contains(&g.uuid))
            .map(|g| (g.conn, g.permission))
            .collect();
        let dim = game.dim.id().to_owned();
        let spawn_key = (spawn_pos(game), spawn_chunk_radius(game));
        let spawn_changed = self.last_spawn.get(&dim) != Some(&spawn_key);
        if spawn_changed {
            self.last_spawn.insert(dim.clone(), spawn_key);
            for (conn, permission) in &players {
                if !allowed(*permission, self.config.hud_data.permission_level) {
                    continue;
                }
                let nbt = self.spawn_metadata_nbt(game, *permission, CHANNEL_HUD, HUD_VERSION);
                if let Some(g) = host.hub.guest(*conn) {
                    send_custom(g, CHANNEL_HUD, hud_nbt_payload(HUD_SPAWN_METADATA, &nbt));
                }
            }
        }
        if self.config.hud_data.share_weather_status {
            let weather = (game.world.weather.raining, game.world.weather.thundering);
            let changed = self.last_weather.get(&dim) != Some(&weather);
            if changed {
                self.last_weather.insert(dim, weather);
                let nbt = self.weather_nbt(weather.0, weather.1);
                for (conn, permission) in &players {
                    if !allowed(*permission, self.config.hud_data.weather_permission_level) {
                        continue;
                    }
                    if let Some(g) = host.hub.guest(*conn) {
                        send_custom(g, CHANNEL_HUD, hud_nbt_payload(HUD_WEATHER_DATA, &nbt));
                    }
                }
            }
        }
    }

    fn logger_nbt(&self, game: &Game, names: &HashSet<&'static str>) -> Vec<u8> {
        let mut entries: Vec<(&str, Tag)> = vec![
            ("id", string(CHANNEL_HUD)),
            ("servux", string(protocol::SERVUX_MOD_STRING)),
        ];
        if names.contains("tps") {
            let mspt = game.clock.average_nanos() as f64 / 1e6;
            let rate = game.clock.rate();
            let millis_per_tick = if rate > 0.0 {
                1000.0 / f64::from(rate)
            } else {
                50.0
            };
            let sprinting = game.clock.sprinting();
            let frozen = game.clock.frozen();
            let tps = if frozen {
                0.0
            } else {
                let floor = if sprinting { 0.0 } else { millis_per_tick };
                let denom = floor.max(mspt);
                if denom > 0.0 { 1000.0 / denom } else { 0.0 }
            };
            entries.push((
                "tps",
                Tag::compound([
                    ("mspt", Tag::Double(mspt.to_bits())),
                    ("millis_per_tick", Tag::Double(millis_per_tick.to_bits())),
                    ("tps", Tag::Double(tps.to_bits())),
                    ("sprintTicks", Tag::Long(0)),
                    ("frozen", Tag::Byte(i8::from(frozen))),
                    ("sprinting", Tag::Byte(i8::from(sprinting))),
                    ("stepping", Tag::Byte(i8::from(game.clock.stepping()))),
                ]),
            ));
        }
        if names.contains("mob_caps")
            && let Some((_, counts)) = game.spawn_counts
        {
            // Vanilla's fixed mob-category caps (MobCategory.maxInstances):
            // monster, creature, ambient, axolotls, underground water
            // creature, water creature, water ambient, misc.
            const CAPS: [i32; 8] = [70, 10, 15, 5, 5, 5, 20, -1];
            let mut cap_data = Vec::with_capacity(counts.len());
            for (i, current) in counts.iter().enumerate() {
                cap_data.push(Tag::compound([
                    ("current", Tag::Int(*current)),
                    ("cap", Tag::Int(CAPS[i])),
                ]));
            }
            entries.push((
                "mob_caps",
                Tag::compound([(
                    game.dim.id(),
                    Tag::compound([
                        ("cap_count", Tag::Int(8)),
                        ("cap_data", Tag::List(cap_data)),
                        ("WorldTick", Tag::Long(game.world.game_time)),
                    ]),
                )]),
            ));
        }
        encode_nbt(&Tag::compound(entries))
    }

    fn loggers_tick(&mut self, game: &Game, host: &LanHost, now: u64) {
        if !self.config.hud_data.loggers_enabled || now % 15 != 0 {
            return;
        }
        for (&uuid, names) in &self.loggers {
            let Some((conn, permission)) = host
                .hub
                .guests
                .iter()
                .find(|g| g.uuid == uuid && host.hub.here(g))
                .map(|g| (g.conn, g.permission))
            else {
                continue;
            };
            if !allowed(permission, self.config.hud_data.logger_permission_level) {
                continue;
            }
            let nbt = self.logger_nbt(game, names);
            if let Some(g) = host.hub.guest(conn) {
                send_custom(g, CHANNEL_HUD, hud_nbt_payload(HUD_DATA_LOGGER, &nbt));
            }
        }
    }

    // ---- entity data / tweaks / litematics metadata ---------------------

    fn tweaks_metadata(&self) -> Vec<u8> {
        if self.config.tweaks_data.stackable_shulkers {
            encode_nbt(&Tag::compound([
                ("name", string("tweaks_data")),
                ("id", string(CHANNEL_TWEAKS)),
                ("version", Tag::Int(entity_data::PROTOCOL_VERSION)),
                ("servux", string(protocol::SERVUX_MOD_STRING)),
                ("stackingShulkers", Tag::Byte(1)),
                (
                    "stackingShulkersMax",
                    Tag::Int(self.config.tweaks_data.stackable_shulkers_count),
                ),
            ]))
        } else {
            entity_data::tweaks_metadata_nbt()
        }
    }

    fn register_entity_channel(
        &mut self,
        host: &LanHost,
        conn: u32,
        uuid: u128,
        channel: EntityChannel,
    ) {
        let payload = match channel {
            EntityChannel::Entity => {
                self.entities.insert(uuid);
                entity_data::entity_data_encode(&EntityDataPacket::Metadata(
                    entity_data::entity_data_metadata_nbt(),
                ))
            }
            EntityChannel::Tweaks => {
                self.tweaks.insert(uuid);
                entity_data::tweaks_encode(&EntityDataPacket::Metadata(self.tweaks_metadata()))
            }
        };
        self.mark_sent(uuid, channel.channel());
        if let Some(g) = host.hub.guest(conn) {
            send_custom(g, channel.channel(), payload);
        }
    }

    fn register_litematics(&mut self, host: &LanHost, conn: u32, uuid: u128) {
        self.litematics.insert(uuid);
        self.mark_sent(uuid, CHANNEL_LITEMATICS);
        let payload =
            litematics::litematics_encode(&LitematicsPacket::Metadata(litematics::metadata_nbt()));
        if let Some(g) = host.hub.guest(conn) {
            send_custom(g, CHANNEL_LITEMATICS, payload);
        }
    }

    // ---- packet dispatch ------------------------------------------------

    pub(crate) fn packet(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        channel: &str,
        data: &[u8],
    ) {
        match channel {
            CHANNEL_STRUCTURES => self.handle_structures_packet(game, host, gi, data),
            CHANNEL_HUD => self.handle_hud_packet(game, host, gi, data),
            CHANNEL_ENTITY => {
                if let Ok(packet) = entity_data::entity_data_decode(data) {
                    self.handle_entity_packet(game, host, gi, EntityChannel::Entity, packet);
                }
            }
            CHANNEL_TWEAKS => {
                if let Ok(packet) = entity_data::tweaks_decode(data) {
                    self.handle_entity_packet(game, host, gi, EntityChannel::Tweaks, packet);
                }
            }
            CHANNEL_LITEMATICS => {
                if let Ok(packet) = litematics::litematics_decode(data) {
                    self.handle_litematic_packet(game, host, gi, packet);
                }
            }
            CHANNEL_DEBUG => self.handle_debug_packet(game, host, gi, data),
            _ => {}
        }
    }

    fn handle_structures_packet(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        data: &[u8],
    ) {
        let Ok(packet) = structures::structures_decode(data) else {
            return;
        };
        let Some((conn, uuid, permission)) = requester(host, gi) else {
            return;
        };
        match packet {
            StructuresPacket::Register => {
                if !self.config.toggles.structure_bounding_boxes
                    || !allowed(
                        permission,
                        self.config.structure_bounding_boxes.permission_level,
                    )
                {
                    return;
                }
                let Some((dim, view)) = host
                    .hub
                    .guest(conn)
                    .map(|g| (g.dimension.clone(), g.view_distance))
                else {
                    return;
                };
                self.register_structures(game, host, conn, uuid, dim, view);
            }
            StructuresPacket::Unregister => {
                self.structures.remove(&uuid);
                if let Some(set) = self.sent_join.get_mut(&uuid) {
                    set.remove(CHANNEL_STRUCTURES);
                }
            }
            StructuresPacket::RequestSpawnMetadata(_) => {
                let hud_registered = self.config.toggles.hud_data
                    && self.hud.contains(&uuid)
                    && allowed(permission, self.config.hud_data.permission_level);
                if hud_registered {
                    let nbt = self.spawn_metadata_nbt(game, permission, CHANNEL_HUD, HUD_VERSION);
                    if let Some(g) = host.hub.guest(conn) {
                        send_custom(g, CHANNEL_HUD, hud_nbt_payload(HUD_SPAWN_METADATA, &nbt));
                    }
                } else if self.config.toggles.structure_bounding_boxes
                    && allowed(
                        permission,
                        self.config.structure_bounding_boxes.permission_level,
                    )
                {
                    let nbt = self.spawn_metadata_nbt(
                        game,
                        permission,
                        CHANNEL_STRUCTURES,
                        structures::PROTOCOL_VERSION,
                    );
                    let payload =
                        structures::structures_encode(&StructuresPacket::SpawnMetadata(nbt));
                    if let Some(g) = host.hub.guest(conn) {
                        send_custom(g, CHANNEL_STRUCTURES, payload);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_hud_packet(&mut self, game: &mut Game, host: &mut LanHost, gi: usize, data: &[u8]) {
        if !self.config.toggles.hud_data {
            return;
        }
        let mut cursor = protocol::Cursor::new(data);
        let Ok(kind) = cursor.varint() else {
            return;
        };
        let Some((conn, uuid, permission)) = requester(host, gi) else {
            return;
        };
        match kind {
            HUD_METADATA_REQUEST => {
                if !allowed(permission, self.config.hud_data.permission_level) {
                    return;
                }
                self.register_hud(game, host, conn, uuid, permission);
            }
            HUD_SPAWN_REQUEST => {
                if !allowed(permission, self.config.hud_data.permission_level)
                    || !self.hud.contains(&uuid)
                {
                    return;
                }
                let nbt = self.spawn_metadata_nbt(game, permission, CHANNEL_HUD, HUD_VERSION);
                if let Some(g) = host.hub.guest(conn) {
                    send_custom(g, CHANNEL_HUD, hud_nbt_payload(HUD_SPAWN_METADATA, &nbt));
                }
            }
            HUD_RECIPE_MANAGER_REQUEST => {
                if !allowed(permission, self.config.hud_data.permission_level)
                    || !self.hud.contains(&uuid)
                {
                    return;
                }
                // The trailing client NBT (version) is informational; ignore it.
                let _ = cursor.take_nbt_rest();
                let stations = game.stations();
                let recipes = game.recipes();
                let nbt = encode_nbt(&recipe_manager_nbt(recipes, &stations.recipes));
                if let Some(g) = host.hub.guest(conn) {
                    for payload in protocol::split_s2c(&nbt, HUD_SPLITTER) {
                        send_custom(g, CHANNEL_HUD, payload);
                    }
                }
            }
            HUD_DATA_LOGGER_REQUEST => {
                if !self.config.hud_data.loggers_enabled
                    || !allowed(permission, self.config.hud_data.logger_permission_level)
                {
                    return;
                }
                let Ok(nbt_bytes) = cursor.take_nbt_rest() else {
                    return;
                };
                let mut reader = horizon_protocol::buf::Reader::new(&nbt_bytes);
                let Ok(tag) = reader.nbt() else {
                    return;
                };
                let names = logger_request_names(&tag, &self.config.hud_data.loggers_enable_list);
                if names.is_empty() {
                    self.loggers.remove(&uuid);
                } else {
                    self.loggers.insert(uuid, names);
                }
            }
            _ => {}
        }
    }

    fn handle_entity_packet(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        channel: EntityChannel,
        packet: EntityDataPacket,
    ) {
        let (enabled, required) = match channel {
            EntityChannel::Entity => (
                self.config.toggles.entity_data,
                self.config.entity_data.permission_level,
            ),
            EntityChannel::Tweaks => (
                self.config.toggles.tweaks_data,
                self.config.tweaks_data.permission_level,
            ),
        };
        if !enabled {
            return;
        }
        let Some((conn, uuid, permission)) = requester(host, gi) else {
            return;
        };
        if !allowed(permission, required) {
            return;
        }
        // Requests other than metadata/metadata-request need the client to
        // have registered this provider (setup or a metadata request does
        // that; the HUD recipe request checks its registration the same way).
        if !matches!(
            &packet,
            EntityDataPacket::Metadata(_) | EntityDataPacket::MetadataRequest(_)
        ) {
            let registered = match channel {
                EntityChannel::Entity => self.entities.contains(&uuid),
                EntityChannel::Tweaks => self.tweaks.contains(&uuid),
            };
            if !registered {
                return;
            }
        }
        match packet {
            EntityDataPacket::Metadata(_) | EntityDataPacket::MetadataRequest(_) => {
                self.register_entity_channel(host, conn, uuid, channel);
            }
            EntityDataPacket::BlockEntityRequest { pos, .. } => {
                self.reply_block_entity(game, host, conn, channel, pos);
            }
            EntityDataPacket::EntityRequest { entity_id, .. } => {
                self.reply_entity(game, host, gi, conn, Some(channel), entity_id);
            }
            EntityDataPacket::C2sNbtResponseStart { transaction, nbt } => {
                self.splitter.remove(&(uuid, channel.channel()));
                // Java clients split client NBT replies (type 13) only, but a
                // one-packet upload may arrive as type 12: VarInt transaction
                // then one compound.
                if nbt.len() > 1 || nbt.first().is_some_and(|b| *b != 0) {
                    let mut buffer = Vec::with_capacity(5 + nbt.len());
                    protocol::write_varint(&mut buffer, transaction);
                    buffer.extend_from_slice(&nbt);
                    self.handle_entity_upload(game, host, gi, uuid, channel, &buffer);
                }
            }
            EntityDataPacket::C2sNbtResponseData(bytes) => {
                let full = {
                    let session = self.splitter.entry((uuid, channel.channel())).or_default();
                    match session.receive(&bytes, MAX_PASTE_SIZE) {
                        Ok(Some(full)) => Some(full),
                        Ok(None) => None,
                        Err(e) => {
                            session.reset();
                            log::debug!("Servux: {} splitter: {e}", channel.channel());
                            None
                        }
                    }
                };
                if let Some(full) = full {
                    self.handle_entity_upload(game, host, gi, uuid, channel, &full);
                }
            }
            _ => {}
        }
    }

    fn handle_litematic_packet(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        packet: LitematicsPacket,
    ) {
        if !self.config.toggles.litematic_data {
            return;
        }
        let Some((conn, uuid, permission)) = requester(host, gi) else {
            return;
        };
        let required = self.config.litematic_data.permission_level;
        if !allowed(permission, required) {
            return;
        }
        // Only metadata/metadata-request may arrive before this provider is
        // registered (channel setup or a metadata request registers it).
        if !matches!(
            &packet,
            LitematicsPacket::Metadata(_) | LitematicsPacket::MetadataRequest(_)
        ) && !self.litematics.contains(&uuid)
        {
            return;
        }
        match packet {
            LitematicsPacket::Metadata(_) | LitematicsPacket::MetadataRequest(_) => {
                self.register_litematics(host, conn, uuid);
            }
            LitematicsPacket::BlockEntityRequest { pos, .. } => {
                let tag = game.block_entity_nbt(pos).unwrap_or_else(empty_compound);
                let nbt = encode_nbt(&tag);
                let payload =
                    litematics::litematics_encode(&LitematicsPacket::BlockResponseSimple {
                        pos,
                        nbt,
                    });
                if let Some(g) = host.hub.guest(conn) {
                    send_custom(g, CHANNEL_LITEMATICS, payload);
                }
            }
            LitematicsPacket::EntityRequest { entity_id, .. } => {
                self.reply_entity(game, host, gi, conn, None, entity_id);
            }
            LitematicsPacket::BulkEntityNbtRequest { chunk, nbt } => {
                self.reply_bulk_entities(game, host, conn, chunk, &nbt);
            }
            LitematicsPacket::C2sNbtResponseStart { transaction, nbt } => {
                self.splitter.remove(&(uuid, CHANNEL_LITEMATICS));
                // A client upload may arrive as one type 12 packet (`VarInt`
                // transaction then one compound) instead of type 13 splitter
                // chunks; a missing or End NBT body waits for the chunks.
                if allowed(
                    permission,
                    self.config.litematic_data.permission_level_paste,
                ) && (nbt.len() > 1 || nbt.first().is_some_and(|b| *b != 0))
                {
                    let mut buffer = Vec::with_capacity(5 + nbt.len());
                    protocol::write_varint(&mut buffer, transaction);
                    buffer.extend_from_slice(&nbt);
                    self.handle_litematic_upload(game, host, gi, uuid, permission, &buffer);
                }
            }
            LitematicsPacket::C2sNbtResponseData(bytes) => {
                if allowed(
                    permission,
                    self.config.litematic_data.permission_level_paste,
                ) {
                    self.receive_litematic_upload(game, host, gi, uuid, permission, &bytes);
                }
            }
            _ => {}
        }
    }

    fn reply_block_entity(
        &self,
        game: &Game,
        host: &LanHost,
        conn: u32,
        channel: EntityChannel,
        pos: [i32; 3],
    ) {
        let mut tag = game.block_entity_nbt(pos).unwrap_or_else(empty_compound);
        if matches!(channel, EntityChannel::Tweaks)
            && let Tag::Compound(map) = &mut tag
        {
            for key in ["id", "x", "y", "z"] {
                map.remove(&JavaString::from(key));
            }
        }
        let nbt = encode_nbt(&tag);
        let payload = match channel {
            EntityChannel::Entity => {
                entity_data::entity_data_encode(&EntityDataPacket::BlockResponseSimple { pos, nbt })
            }
            EntityChannel::Tweaks => {
                entity_data::tweaks_encode(&EntityDataPacket::BlockResponseSimple { pos, nbt })
            }
        };
        if let Some(g) = host.hub.guest(conn) {
            send_custom(g, channel.channel(), payload);
        }
    }

    fn reply_entity(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        conn: u32,
        channel: Option<EntityChannel>,
        entity_id: i32,
    ) {
        let Some((_, _, permission)) = requester(host, gi) else {
            return;
        };
        let player_conn = host
            .hub
            .guests
            .iter()
            .find(|g| g.entity_id == entity_id && host.hub.here(g))
            .map(|g| g.conn);
        let tag = if let Some(target_conn) = player_conn {
            let mut tag = game
                .as_guest(host, target_conn, |game| game.entity_nbt(Target::Player))
                .flatten();
            if let Some(tag) = &mut tag {
                let filter = channel.map(|_| &self.config.entity_data);
                prepare_player_nbt(tag, filter, permission);
            }
            tag
        } else {
            let Some(target) = game.level_entity(entity_id) else {
                return;
            };
            if matches!(target, Target::Guest(_) | Target::Player) {
                return;
            }
            let Some(mut tag) = game.entity_nbt(target) else {
                return;
            };
            ensure_non_player_id(game, &mut tag, entity_id);
            Some(tag)
        };
        let Some(tag) = tag else {
            return;
        };
        let nbt = encode_nbt(&tag);
        let (channel_name, payload) = match channel {
            Some(ch) => {
                let packet = EntityDataPacket::EntityResponseSimple { entity_id, nbt };
                let payload = match ch {
                    EntityChannel::Entity => entity_data::entity_data_encode(&packet),
                    EntityChannel::Tweaks => entity_data::tweaks_encode(&packet),
                };
                (ch.channel(), payload)
            }
            None => {
                let payload =
                    litematics::litematics_encode(&LitematicsPacket::EntityResponseSimple {
                        entity_id,
                        nbt,
                    });
                (CHANNEL_LITEMATICS, payload)
            }
        };
        if let Some(g) = host.hub.guest(conn) {
            send_custom(g, channel_name, payload);
        }
    }

    fn reply_bulk_entities(
        &mut self,
        game: &mut Game,
        host: &LanHost,
        conn: u32,
        chunk: [i32; 2],
        request_nbt: &[u8],
    ) {
        let mut reader = horizon_protocol::buf::Reader::new(request_nbt);
        let Ok(request) = reader.nbt() else {
            return;
        };
        let task = match request.get("Task") {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => "BulkEntityRequest".to_owned(),
        };
        if task != "BulkEntityRequest" {
            return;
        }
        let min_y = nbt_int(&request, "minY").unwrap_or(-64);
        let max_y = nbt_int(&request, "maxY").unwrap_or(319);
        let [cx, cz] = chunk;
        if game.world.chunk(cx, cz).is_none() {
            return;
        }
        let mut tiles = Vec::new();
        for (&(x, y, z), _) in game.world.block_entities.iter() {
            if (x >> 4) != cx || (z >> 4) != cz || y < min_y || y > max_y {
                continue;
            }
            if let Some(tag) = game.block_entity_nbt([x, y, z]) {
                tiles.push(encode_nbt(&tag));
            }
        }
        let mut entities = Vec::new();
        for target in game.level_candidates() {
            if matches!(target, Target::Guest(_) | Target::Player) {
                continue;
            }
            let Some(pos) = game.target_position(target) else {
                continue;
            };
            let (px, py, pz) = (
                pos[0].floor() as i32,
                pos[1].floor() as i32,
                pos[2].floor() as i32,
            );
            if (px >> 4) != cx || (pz >> 4) != cz || py < min_y || py > max_y {
                continue;
            }
            let Some(mut tag) = game.entity_nbt(target) else {
                continue;
            };
            let Some(id) = target_entity_id(target) else {
                continue;
            };
            if let Tag::Compound(map) = &mut tag {
                let relative = [
                    Tag::Double((pos[0] - f64::from(cx * 16)).to_bits()),
                    Tag::Double((pos[1] - f64::from(min_y)).to_bits()),
                    Tag::Double((pos[2] - f64::from(cz * 16)).to_bits()),
                ];
                map.insert("Pos".into(), Tag::List(relative.to_vec()));
                map.insert("entityId".into(), Tag::Int(id));
                entities.push(encode_nbt(&tag));
            }
        }
        let reply = litematics::bulk_entity_reply_nbt(cx, cz, &tiles, &entities);
        let mut buffer = Vec::with_capacity(reply.len() + 5);
        protocol::write_varint(&mut buffer, -1);
        buffer.extend_from_slice(&reply);
        for payload in protocol::split_s2c(&buffer, litematics::TYPE_NBT_RESPONSE_DATA) {
            if let Some(g) = host.hub.guest(conn) {
                send_custom(g, CHANNEL_LITEMATICS, payload);
            }
        }
    }

    fn receive_litematic_upload(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        uuid: u128,
        permission: u8,
        bytes: &[u8],
    ) {
        if !allowed(
            permission,
            self.config.litematic_data.permission_level_paste,
        ) {
            return;
        }
        let session = self.splitter.entry((uuid, CHANNEL_LITEMATICS)).or_default();
        let full = match session.receive(bytes, MAX_PASTE_SIZE) {
            Ok(Some(full)) => full,
            Ok(None) => return,
            Err(e) => {
                session.reset();
                log::debug!("Servux: litematics splitter: {e}");
                return;
            }
        };
        self.handle_litematic_upload(game, host, gi, uuid, permission, &full);
    }

    fn handle_litematic_upload(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        uuid: u128,
        permission: u8,
        full: &[u8],
    ) {
        if !allowed(
            permission,
            self.config.litematic_data.permission_level_paste,
        ) {
            return;
        }
        let upload = match paste::parse_upload(full) {
            Ok(upload) => upload,
            Err(e) => {
                crate::game::dedicated::log("WARN", &format!("Servux: litematic paste: {e}"));
                return;
            }
        };
        match transmit::parse_file_transmit(&upload.tag) {
            Ok(Some(packet)) => self.handle_file_transmit(game, host, gi, uuid, packet),
            Ok(None) => {
                if !guest_paste_allowed(host, gi, "litematic paste") {
                    return;
                }
                let parsed = match paste::parse_litematic_paste(&upload.tag) {
                    Ok(parsed) => parsed,
                    Err(e) => {
                        crate::game::dedicated::log(
                            "WARN",
                            &format!("Servux: litematic paste: {e}"),
                        );
                        return;
                    }
                };
                let origin = parsed.origin.unwrap_or_else(|| guest_floor_pos(host, gi));
                let settings = PlaceSettings {
                    origin,
                    rotation: parsed.rotation,
                    mirror: parsed.mirror,
                    replace: parsed.replace,
                    paste_layer_behavior: parsed.paste_layer_behavior,
                    render_layer_range: parsed.render_layer_range,
                    sub_regions: parsed.sub_regions,
                    fix_rail_rotations: self.config.litematic_data.fix_rail_rotations,
                    fix_stairs_mirror: self.config.litematic_data.fix_stairs_mirror,
                    fix_chest_mirror: self.config.litematic_data.fix_chest_mirror,
                };
                let name = litematic_name(&parsed.litematic, None);
                self.apply_litematic_placement(game, host, gi, &parsed.litematic, settings, &name);
            }
            Err(e) => {
                crate::game::dedicated::log("WARN", &format!("Servux: litematic transmit: {e}"))
            }
        }
    }

    fn handle_file_transmit(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        uuid: u128,
        packet: FileTransmitPacket,
    ) {
        match self.transmit.receive(uuid, packet) {
            Ok(TransmitEvent::Started { slice_key }) => {
                log::debug!("Servux: litematic transmit started for SliceKey {slice_key}");
            }
            Ok(TransmitEvent::Stored { slice_key, slice }) => {
                log::debug!(
                    "Servux: litematic transmit stored slice {slice} for SliceKey {slice_key}"
                );
            }
            Ok(TransmitEvent::Cancelled { slice_key }) => {
                log::debug!("Servux: litematic transmit cancelled for SliceKey {slice_key}");
            }
            Ok(TransmitEvent::Ignored) => {
                crate::game::dedicated::log(
                    "WARN",
                    "Servux: litematic transmit: ignored a duplicate SliceKey session",
                );
            }
            Ok(TransmitEvent::Finished(file)) => {
                self.apply_file_transmit(game, host, gi, file);
            }
            Err(e) => {
                crate::game::dedicated::log("WARN", &format!("Servux: litematic transmit: {e}"))
            }
        }
    }

    fn apply_file_transmit(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        file: transmit::FinishedFile,
    ) {
        if !guest_paste_allowed(host, gi, "litematic file paste") {
            return;
        }
        // Dispatch on the normalized FileType. `schematic` and `JSON` are not
        // converted (as in Servux 0.6.1): warn and never try to parse them as NBT.
        if matches!(file.file_type.as_str(), "schematic" | "JSON") {
            let format = if file.file_type.as_str() == "JSON" {
                "JSON"
            } else {
                "schematic"
            };
            crate::game::dedicated::log(
                "WARN",
                &format!(
                    "Servux: litematic file paste '{}': unsupported file type {format}; only litematic, vanilla_nbt and sponge are converted",
                    file.name
                ),
            );
            return;
        }
        // `.litematic` files are gzip-compressed standard NBT; anything else is
        // taken as raw bytes and still tried as standard NBT.
        let raw = if file.bytes.starts_with(&[0x1f, 0x8b]) {
            use std::io::Read;
            let decoder = flate2::read::GzDecoder::new(file.bytes.as_slice());
            let limit = (MAX_PASTE_SIZE as u64).saturating_mul(4);
            let mut limited = decoder.take(limit.saturating_add(1));
            let mut out = Vec::new();
            if let Err(e) = limited.read_to_end(&mut out) {
                crate::game::dedicated::log(
                    "WARN",
                    &format!("Servux: litematic file paste '{}': gzip: {e}", file.name),
                );
                return;
            }
            if out.len() as u64 > limit {
                crate::game::dedicated::log(
                    "WARN",
                    &format!(
                        "Servux: litematic file paste '{}': decompressed file is too large",
                        file.name
                    ),
                );
                return;
            }
            out
        } else {
            file.bytes.clone()
        };
        let tag = match horizon_world::nbt::read_named(&raw, horizon_world::nbt::Limits::saved()) {
            Ok((named, _)) if matches!(&named.tag, Tag::Compound(_)) => named.tag,
            Ok(_) => {
                crate::game::dedicated::log(
                    "WARN",
                    &format!(
                        "Servux: litematic file paste '{}': NBT root is not a compound",
                        file.name
                    ),
                );
                return;
            }
            Err(e) => {
                crate::game::dedicated::log(
                    "WARN",
                    &format!("Servux: litematic file paste '{}': {e}", file.name),
                );
                return;
            }
        };
        let Some(remote_tag) = world_nbt_to_servux(&tag) else {
            crate::game::dedicated::log(
                "WARN",
                &format!(
                    "Servux: litematic file paste '{}': could not convert NBT",
                    file.name
                ),
            );
            return;
        };
        let converted = match file.file_type.as_str() {
            "litematic" => litematic::parse_litematic(&remote_tag),
            "vanilla_nbt" => convert::parse_vanilla_structure(&remote_tag),
            "sponge" => convert::parse_sponge_schematic(&remote_tag),
            other => Err(format!("unsupported file type {other}")),
        };
        let litematic = match converted {
            Ok(litematic) => litematic,
            Err(e) => {
                crate::game::dedicated::log(
                    "WARN",
                    &format!("Servux: litematic file paste '{}': {e}", file.name),
                );
                return;
            }
        };
        let mut origin = None;
        let mut rotation = litematic::Rotation::None;
        let mut mirror = litematic::Mirror::None;
        let mut replace = ReplaceMode::WithNonAir;
        let mut paste_layer_behavior = PasteLayerBehavior::All;
        let mut render_layer_range: Option<RenderLayerRange> = None;
        let mut sub_regions = SubRegions::new();
        if let Some(data) = &file.placement_data {
            match paste::parse_placement_fields(data) {
                Ok(fields) => {
                    origin = fields.origin;
                    rotation = fields.rotation;
                    mirror = fields.mirror;
                    replace = fields.replace;
                    paste_layer_behavior = fields.paste_layer_behavior;
                    render_layer_range = fields.render_layer_range;
                    sub_regions = fields.sub_regions;
                }
                Err(e) => {
                    crate::game::dedicated::log(
                        "WARN",
                        &format!(
                            "Servux: litematic file paste '{}': PlacementData: {e}",
                            file.name
                        ),
                    );
                    return;
                }
            }
        }
        let settings = PlaceSettings {
            origin: origin.unwrap_or_else(|| guest_floor_pos(host, gi)),
            rotation,
            mirror,
            replace,
            paste_layer_behavior,
            render_layer_range,
            sub_regions,
            fix_rail_rotations: self.config.litematic_data.fix_rail_rotations,
            fix_stairs_mirror: self.config.litematic_data.fix_stairs_mirror,
            fix_chest_mirror: self.config.litematic_data.fix_chest_mirror,
        };
        let name = litematic_name(&litematic, Some(&file.name));
        self.apply_litematic_placement(game, host, gi, &litematic, settings, &name);
    }

    fn apply_litematic_placement(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        litematic: &Litematic,
        settings: PlaceSettings,
        name: &str,
    ) {
        let Some(guest_dim) = host.hub.guests.get(gi).map(|g| g.dimension.clone()) else {
            crate::game::dedicated::log(
                "WARN",
                "Servux: litematic paste: the requesting player is gone",
            );
            return;
        };
        let origin = settings.origin;
        let replace = settings.replace;
        let placement = litematic.placement(&settings);
        let dim = Dim::from_id(&guest_dim);
        let back = game.dim;
        if dim != back
            && let Err(e) = game.enter_level(Some(&mut *host), dim)
        {
            crate::game::dedicated::log(
                "WARN",
                &format!("Servux: litematic paste: could not open {}: {e}", dim.id()),
            );
            return;
        }
        let dim_id = game.dim.id().to_owned();
        let flags = horizon_world::level::flags::UPDATE_ALL;
        let mut placed_blocks = 0usize;
        let mut skipped_blocks = 0usize;
        let mut filtered_blocks = 0usize;
        let mut placed_positions: HashSet<(i32, i32, i32)> = HashSet::new();
        for block in &placement.blocks {
            // `ReplaceMode::None` only places into air: the planner has
            // already skipped schematic air and structure_void, and here the
            // world's existing block at the target is checked too.
            if replace == ReplaceMode::None && !world_block_is_air(game, block.pos) {
                filtered_blocks += 1;
                continue;
            }
            let descriptor = horizon_world::chunk::BlockState {
                name: block.state.name.clone(),
                properties: block.state.properties.iter().cloned().collect(),
            };
            let Ok(state) = game.pack.assets.registry.resolve(&descriptor) else {
                skipped_blocks += 1;
                log::debug!(
                    "Servux: litematic paste: unknown block state {} at {:?}",
                    block.state.name,
                    block.pos
                );
                continue;
            };
            let key = (block.pos[0], block.pos[1], block.pos[2]);
            if game.world.block(block.pos[0], block.pos[1], block.pos[2]) == state {
                placed_blocks += 1;
                placed_positions.insert(key);
                continue;
            }
            if game.native_set_block(&dim_id, block.pos, state, flags) {
                placed_blocks += 1;
                placed_positions.insert(key);
            } else {
                skipped_blocks += 1;
            }
        }
        let mut placed_entities = 0usize;
        for (pos, tag) in &placement.block_entities {
            // Block-entity NBT is applied only where the corresponding block
            // was placed/eligible; a block skipped by the layer range, a
            // disabled/ignored subregion, an unknown state or ReplaceMode::None
            // does not apply its block entity.
            if !placed_positions.contains(&(pos[0], pos[1], pos[2])) {
                log::debug!(
                    "Servux: litematic paste: skipping block entity at {:?}: block was not placed",
                    pos
                );
                continue;
            }
            match apply_block_entity_nbt(game, *pos, tag) {
                Ok(()) => placed_entities += 1,
                Err(e) => crate::game::dedicated::log(
                    "WARN",
                    &format!(
                        "Servux: litematic paste block entity at [{}, {}, {}]: {e}",
                        pos[0], pos[1], pos[2]
                    ),
                ),
            }
        }
        let mut spawned_entities = 0usize;
        for (pos, tag) in &placement.entities {
            let Some(mut world_tag) = servux_nbt_to_world(tag) else {
                log::debug!("Servux: litematic paste: entity at {pos:?} has invalid NBT");
                continue;
            };
            let Tag::Compound(map) = &mut world_tag else {
                continue;
            };
            // Duplicate paste entities get fresh identities.
            map.remove(&JavaString::from("UUID"));
            // The entity keeps its exact fractional transformed position.
            place_summoned(&mut world_tag, *pos);
            if game.spawn_entity_from_nbt(world_tag).is_some() {
                spawned_entities += 1;
            }
        }
        if dim != back {
            let _ = game.enter_level(Some(&mut *host), back);
        }
        crate::game::dedicated::log(
            "INFO",
            &format!(
                "Servux: placed litematic paste '{name}' at [{}, {}, {}]: {placed_blocks} blocks, {placed_entities} block entities, {spawned_entities} entities",
                origin[0], origin[1], origin[2]
            ),
        );
        if skipped_blocks > 0 {
            crate::game::dedicated::log(
                "INFO",
                &format!("Servux: litematic paste skipped {skipped_blocks} unknown block state(s)"),
            );
        }
        if filtered_blocks > 0 {
            crate::game::dedicated::log(
                "INFO",
                &format!(
                    "Servux: litematic paste skipped {filtered_blocks} block(s) at non-air world positions (ReplaceMode none)"
                ),
            );
        }
    }

    // ---- entity / tweaks paste --------------------------------------------

    fn handle_entity_upload(
        &mut self,
        game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        _uuid: u128,
        channel: EntityChannel,
        full: &[u8],
    ) {
        let upload = match paste::parse_upload(full) {
            Ok(upload) => upload,
            Err(e) => {
                crate::game::dedicated::log(
                    "WARN",
                    &format!("Servux: {} paste: {e}", channel.channel()),
                );
                return;
            }
        };
        match channel {
            EntityChannel::Entity => {
                let Some(guest_dim) = host.hub.guests.get(gi).map(|g| g.dimension.clone()) else {
                    return;
                };
                let dim = Dim::from_id(&guest_dim);
                let back = game.dim;
                if dim != back
                    && let Err(e) = game.enter_level(Some(&mut *host), dim)
                {
                    crate::game::dedicated::log(
                        "WARN",
                        &format!("Servux: entity paste: could not open {}: {e}", dim.id()),
                    );
                    return;
                }
                let outer_uuid = servux_tag_uuid(&upload.tag);
                match paste::parse_entity_paste(&upload.tag) {
                    Ok(paste) => match apply_entity_paste(game, paste, outer_uuid) {
                        Ok(what) => crate::game::dedicated::log(
                            "INFO",
                            &format!("Servux: entity paste applied: {what}"),
                        ),
                        Err(e) => crate::game::dedicated::log(
                            "WARN",
                            &format!("Servux: entity paste: {e}"),
                        ),
                    },
                    Err(e) => {
                        crate::game::dedicated::log("WARN", &format!("Servux: entity paste: {e}"))
                    }
                }
                if dim != back {
                    let _ = game.enter_level(Some(&mut *host), back);
                }
            }
            EntityChannel::Tweaks => {
                let parsed = match paste::parse_tweaks_paste(&upload.tag) {
                    Ok(parsed) => parsed,
                    Err(e) => {
                        crate::game::dedicated::log("WARN", &format!("Servux: tweaks paste: {e}"));
                        return;
                    }
                };
                let mut unknown: Vec<String> = Vec::new();
                if let remote_nbt::Tag::Compound(entries) = &parsed.extra {
                    for (key, _) in entries {
                        if !is_known_tweak_key(key) && !unknown.contains(key) {
                            unknown.push(key.clone());
                        }
                    }
                }
                if !unknown.is_empty() {
                    crate::game::dedicated::log(
                        "WARN",
                        &format!(
                            "Servux: tweaks paste: unknown field(s): {}",
                            unknown.join(", ")
                        ),
                    );
                }
                let mut changed = false;
                if let Some(enabled) = parsed.stackable_shulkers {
                    self.config.tweaks_data.stackable_shulkers = enabled;
                    changed = true;
                }
                if let Some(count) = parsed.stackable_shulkers_count {
                    self.config.tweaks_data.stackable_shulkers_count = count.clamp(1, 99);
                    changed = true;
                }
                if let Some(fix) = parsed.stackable_shulkers_fix {
                    self.config.tweaks_data.stackable_shulkers_fix = fix;
                    changed = true;
                }
                if !changed {
                    crate::game::dedicated::log(
                        "INFO",
                        "Servux: tweaks paste had no known tweak fields",
                    );
                    return;
                }
                let payload =
                    entity_data::tweaks_encode(&EntityDataPacket::Metadata(self.tweaks_metadata()));
                for uuid in self.tweaks.iter().copied().collect::<Vec<_>>() {
                    let Some((conn, permission)) = host
                        .hub
                        .guests
                        .iter()
                        .find(|g| g.uuid == uuid && host.hub.here(g))
                        .map(|g| (g.conn, g.permission))
                    else {
                        continue;
                    };
                    if !allowed(permission, self.config.tweaks_data.permission_level) {
                        continue;
                    }
                    if let Some(g) = host.hub.guest(conn) {
                        send_custom(g, CHANNEL_TWEAKS, payload.clone());
                    }
                }
                self.config_dirty = true;
                crate::game::dedicated::log(
                    "INFO",
                    &format!(
                        "Servux: tweaks paste applied (stackable_shulkers={}, count={})",
                        self.config.tweaks_data.stackable_shulkers,
                        self.config.tweaks_data.stackable_shulkers_count
                    ),
                );
            }
        }
    }

    fn tweaks_tick(&mut self, host: &LanHost, now: u64) {
        if !self.config.toggles.tweaks_data || self.tweaks.is_empty() {
            return;
        }
        let interval = self.config.tweaks_data.update_interval.max(1) as u64;
        if now % interval != 0 {
            return;
        }
        let payload =
            entity_data::tweaks_encode(&EntityDataPacket::Metadata(self.tweaks_metadata()));
        for uuid in self.tweaks.iter().copied().collect::<Vec<_>>() {
            let Some((conn, permission)) = host
                .hub
                .guests
                .iter()
                .find(|g| g.uuid == uuid && host.hub.here(g))
                .map(|g| (g.conn, g.permission))
            else {
                continue;
            };
            if !allowed(permission, self.config.tweaks_data.permission_level) {
                continue;
            }
            if let Some(g) = host.hub.guest(conn) {
                send_custom(g, CHANNEL_TWEAKS, payload.clone());
            }
        }
    }

    // ---- debug service ---------------------------------------------------

    fn update_debug_relay_active(&self) {
        horizon_client::lan::set_debug_relay_active(
            self.config.toggles.debug_data && !self.debug.is_empty(),
        );
    }

    fn add_debug_subscriber(&mut self, uuid: u128) {
        self.debug.insert(uuid);
        self.debug_sent_structures.insert(uuid, HashSet::new());
        self.update_debug_relay_active();
    }

    /// Handles a debug client's metadata confirmation: stores its NBT and registers it as
    /// a debug subscriber (Servux's `confirmMetadata`).
    fn confirm_debug_metadata(&mut self, uuid: u128, nbt: &[u8]) {
        if let Some(tag) = parse_debug_nbt(nbt) {
            self.debug_nbt.insert(uuid, tag);
        }
        self.add_debug_subscriber(uuid);
    }

    fn remove_debug_subscriber(&mut self, uuid: u128) {
        self.debug.remove(&uuid);
        self.debug_services.remove(&uuid);
        self.debug_nbt.remove(&uuid);
        self.debug_sent_structures.remove(&uuid);
        if let Some(set) = self.sent_join.get_mut(&uuid) {
            set.remove(CHANNEL_DEBUG);
        }
        self.update_debug_relay_active();
    }

    fn handle_debug_packet(
        &mut self,
        _game: &mut Game,
        host: &mut LanHost,
        gi: usize,
        data: &[u8],
    ) {
        if !self.config.toggles.debug_data {
            return;
        }
        let Ok(packet) = debug::debug_decode(data) else {
            return;
        };
        let Some((conn, uuid, permission)) = requester(host, gi) else {
            return;
        };
        if !allowed(permission, self.config.debug_data.permission_level) {
            return;
        }
        match packet {
            DebugPacket::MetadataRequest(_) => {
                let payload = debug::debug_encode(&DebugPacket::Metadata(debug::metadata_nbt()));
                if let Some(g) = host.hub.guest(conn) {
                    send_custom(g, CHANNEL_DEBUG, payload);
                }
            }
            DebugPacket::MetadataConfirm(nbt) => {
                self.confirm_debug_metadata(uuid, &nbt);
                log::debug!("Servux: debug metadata confirmed by {uuid}");
            }
            DebugPacket::DebugServiceRegister(nbt) => {
                let tag = parse_debug_nbt(&nbt);
                let services = tag
                    .as_ref()
                    .map(debug_services_from_tag)
                    .unwrap_or_default();
                match tag {
                    Some(tag) => {
                        self.debug_nbt.insert(uuid, tag);
                    }
                    None => {
                        self.debug_nbt.remove(&uuid);
                    }
                }
                self.debug_services.insert(uuid, services);
                self.add_debug_subscriber(uuid);
                // Servux's register sends the metadata if the player was not
                // registered yet; setup already sent it on the channel's
                // appearance, so only send when that did not happen.
                if !self
                    .sent_join
                    .get(&uuid)
                    .is_some_and(|set| set.contains(CHANNEL_DEBUG))
                {
                    let payload =
                        debug::debug_encode(&DebugPacket::Metadata(debug::metadata_nbt()));
                    if let Some(g) = host.hub.guest(conn) {
                        send_custom(g, CHANNEL_DEBUG, payload);
                    }
                    self.mark_sent(uuid, CHANNEL_DEBUG);
                }
                log::debug!("Servux: debug service registered by {uuid}");
            }
            DebugPacket::DebugServiceUnregister(_) => {
                self.remove_debug_subscriber(uuid);
            }
            _ => {}
        }
    }

    /// Debug-service status fallback: alongside the relayed vanilla
    /// `minecraft:debug/*` payloads, registered permitted players receive a
    /// status compound (clock, world, players, weather, services) every second.
    fn debug_tick(&mut self, game: &Game, host: &LanHost, now: u64) {
        if !self.config.toggles.debug_data || self.debug.is_empty() || now % 20 != 0 {
            return;
        }
        let (tps, mspt) = tps_values(game);
        let tick_rate = f64::from(game.clock.rate());
        let millis_per_tick = if tick_rate > 0.0 {
            1000.0 / tick_rate
        } else {
            50.0
        };
        let frozen = game.clock.frozen();
        let sprinting = game.clock.sprinting();
        let stepping = game.clock.stepping();
        let players = host.hub.guests.iter().filter(|g| g.placed).count();
        let players = i32::try_from(players).unwrap_or(i32::MAX);
        let mut dimension_players: Vec<(String, i32)> = Vec::new();
        for guest in &host.hub.guests {
            if !guest.placed {
                continue;
            }
            match dimension_players
                .iter_mut()
                .find(|(dimension, _)| *dimension == guest.dimension)
            {
                Some((_, count)) => *count += 1,
                None => dimension_players.push((guest.dimension.clone(), 1)),
            }
        }
        dimension_players.sort_by(|a, b| a.0.cmp(&b.0));
        let weather = game.world.weather;
        let spawn = spawn_pos(game);
        let spawn_radius = spawn_chunk_radius(game);
        let loaded_chunks = i32::try_from(game.world.chunks.len()).unwrap_or(i32::MAX);
        for uuid in self.debug.iter().copied().collect::<Vec<_>>() {
            let Some((conn, permission)) = host
                .hub
                .guests
                .iter()
                .find(|g| g.uuid == uuid && host.hub.here(g))
                .map(|g| (g.conn, g.permission))
            else {
                continue;
            };
            if !allowed(permission, self.config.debug_data.permission_level) {
                continue;
            }
            let status = DebugStatus {
                tps,
                mspt,
                tick_rate,
                millis_per_tick,
                frozen,
                sprinting,
                stepping,
                game_time: game.world.game_time,
                day_time: game.world.day_time,
                tick: host.hub.ticks as i64,
                players,
                dimension: game.dim.id().to_owned(),
                raining: weather.raining,
                thundering: weather.thundering,
                clear_weather_time: weather.clear_time,
                rain_weather_time: weather.rain_time,
                thunder_weather_time: weather.thunder_time,
                spawn,
                spawn_chunk_radius: spawn_radius,
                services: self
                    .debug_services
                    .get(&uuid)
                    .cloned()
                    .or_else(|| self.debug_nbt.get(&uuid).map(debug_services_from_tag))
                    .unwrap_or_default(),
                dimension_players: dimension_players.clone(),
                loaded_chunks,
                seed: self.include_seed(permission).then_some(game.level.seed),
            };
            let payloads = debug::split_nbt_response(&debug::status_nbt(&status));
            if payloads.is_empty() {
                continue;
            }
            if let Some(g) = host.hub.guest(conn) {
                for payload in &payloads {
                    send_custom(g, CHANNEL_DEBUG, payload.clone());
                }
            }
        }
    }

    /// Drains the current dimension's queued vanilla `minecraft:debug/*` payloads and
    /// sends each to every registered, placed, permitted debug subscriber in that
    /// dimension. Events are dropped when `debug_data` is off or nobody is registered.
    fn debug_relay_tick(&mut self, game: &Game, host: &LanHost, now: u64) {
        self.update_debug_relay_active();
        let dimension = game.dim.id().to_owned();
        let events = horizon_client::lan::take_debug_relay_events(&dimension);
        if !self.config.toggles.debug_data || self.debug.is_empty() {
            return;
        }
        let required_permission = self.config.debug_data.permission_level;
        for event in events {
            if event.dimension != dimension {
                continue;
            }
            let conns = debug_recipient_conns(
                &self.debug,
                required_permission,
                &event.dimension,
                host.hub
                    .guests
                    .iter()
                    .map(|g| (g.conn, g.uuid, g.placed, g.dimension.as_str(), g.permission)),
            );
            for conn in conns {
                if let Some(g) = host.hub.guest(conn) {
                    send_custom(g, event.channel, event.data.clone());
                }
            }
        }
        self.relay_debug_structures(game, host, now);
    }

    /// Sends new structure starts as `minecraft:debug/structures` to each debug subscriber
    /// within their view distance plus two chunks, deduplicated per subscriber by
    /// `(dimension, structure id, start chunk)` and scanned every
    /// [`DEBUG_STRUCTURES_INTERVAL`] ticks.
    fn relay_debug_structures(&mut self, game: &Game, host: &LanHost, now: u64) {
        if now % DEBUG_STRUCTURES_INTERVAL != 0 {
            return;
        }
        let dimension = game.dim.id().to_owned();
        let required_permission = self.config.debug_data.permission_level;
        let subscribers: Vec<(u128, u32, i32, (i32, i32))> = host
            .hub
            .guests
            .iter()
            .filter(|g| {
                g.placed
                    && g.dimension.as_str() == dimension.as_str()
                    && self.debug.contains(&g.uuid)
                    && allowed(g.permission, required_permission)
            })
            .map(|g| {
                (
                    g.uuid,
                    g.conn,
                    g.view_distance.max(2).saturating_add(2),
                    g.chunk(),
                )
            })
            .collect();
        for (uuid, conn, radius, chunk) in subscribers {
            let starts = collect_raw_structure_starts(game, chunk, radius);
            let payloads = {
                let sent = self.debug_sent_structures.entry(uuid).or_default();
                sent.retain(|(sent_dimension, _, cx, cz)| {
                    sent_dimension.as_str() == dimension.as_str()
                        && ((*cx - chunk.0).abs() <= radius && (*cz - chunk.1).abs() <= radius)
                });
                debug_structure_events(sent, &dimension, &starts)
            };
            if payloads.is_empty() {
                continue;
            }
            if let Some(g) = host.hub.guest(conn) {
                for payload in payloads {
                    send_custom(g, debug::VANILLA_DEBUG_STRUCTURES, payload);
                }
            }
        }
    }

    // ---- per tick -------------------------------------------------------

    pub(crate) fn tick(&mut self, game: &mut Game, host: &mut LanHost) {
        let now = host.hub.ticks;
        self.structures_tick(game, host, now);
        if !self.hud.is_empty() && now % self.config.hud_data.update_interval.max(1) as u64 == 0 {
            self.hud_tick(game, host);
        }
        self.loggers_tick(game, host, now);
        self.tweaks_tick(host, now);
        self.debug_tick(game, host, now);
        self.debug_relay_tick(game, host, now);
    }
}

// ---------------------------------------------------------------------------
// Structural collection and entity NBT shaping.

fn spawn_pos(game: &Game) -> [i32; 3] {
    game.level.world_spawn.unwrap_or([0, 64, 0])
}

fn spawn_chunk_radius(game: &Game) -> i32 {
    match game.ui.rules.get_1215("spawnChunkRadius") {
        Some(horizon_client::gamerules::Value::Int(radius)) => radius,
        _ => 2,
    }
}

/// One unfiltered structure start found around a chunk, as needed by the Servux
/// structures provider and the vanilla `minecraft:debug/structures` relay.
#[derive(Clone, Debug, PartialEq)]
struct RawStructureStart {
    id: String,
    chunk: [i32; 2],
    /// `[minX, minY, minZ, maxX, maxY, maxZ]` of `StructureStart.bounding_box`.
    main_bb: [i32; 6],
    /// Each piece's `[minX, minY, minZ, maxX, maxY, maxZ]` in order.
    pieces: Vec<[i32; 6]>,
}

fn collect_raw_structure_starts(
    game: &Game,
    center: (i32, i32),
    radius: i32,
) -> Vec<RawStructureStart> {
    let mut seen: HashSet<(String, i32, i32)> = HashSet::new();
    let mut entries = Vec::new();
    let locator = game.end.locator();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let Some(chunk) = game.world.chunk(center.0 + dx, center.1 + dz) else {
                continue;
            };
            for (structure_id, (sx, sz)) in &chunk.structure_refs {
                let id = structure_id.to_string();
                if !seen.insert((id.clone(), *sx, *sz)) {
                    continue;
                }
                let Some(start_chunk) = game.world.chunk(*sx, *sz) else {
                    continue;
                };
                let mut starts: Vec<_> = start_chunk
                    .structure_starts
                    .iter()
                    .filter(|start| {
                        start.name == id && start.chunk.x == *sx && start.chunk.z == *sz
                    })
                    .cloned()
                    .collect();
                // Saved chunks keep no starts in memory: rebuild them from
                // the level's generator, as the client's structure sync does.
                if starts.is_empty()
                    && let Some(terrain) = &locator
                {
                    starts.extend(terrain.starts_at(*sx, *sz).into_iter().filter(|start| {
                        start.name == id && start.chunk.x == *sx && start.chunk.z == *sz
                    }));
                }
                for start in starts {
                    let pieces: Vec<[i32; 6]> = start
                        .pieces
                        .iter()
                        .map(|piece| {
                            let b = piece.bounding_box();
                            [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]]
                        })
                        .collect();
                    let main_bb = {
                        let b = &start.bounding_box;
                        [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]]
                    };
                    entries.push(RawStructureStart {
                        id: start.name.clone(),
                        chunk: [start.chunk.x, start.chunk.z],
                        main_bb,
                        pieces,
                    });
                }
            }
        }
    }
    entries
}

fn collect_structure_entries(
    game: &Game,
    cfg: &StructureConfig,
    center: (i32, i32),
    radius: i32,
) -> Vec<StructureEntry> {
    let mut entries = Vec::new();
    for start in collect_raw_structure_starts(game, center, radius) {
        if !structures::should_send_structure(
            &start.id,
            cfg.structures_whitelist_enabled,
            &cfg.structures_whitelist,
            cfg.structures_blacklist_enabled,
            &cfg.structures_blacklist,
        ) {
            continue;
        }
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        let mut any = false;
        for piece in &start.pieces {
            any = true;
            for i in 0..3 {
                lo[i] = lo[i].min(piece[i]);
                hi[i] = hi[i].max(piece[i + 3]);
            }
        }
        let expand_box = any
            && (start.main_bb[0] != lo[0]
                || start.main_bb[1] != lo[1]
                || start.main_bb[2] != lo[2]
                || start.main_bb[3] != hi[0]
                || start.main_bb[4] != hi[1]
                || start.main_bb[5] != hi[2]);
        entries.push(StructureEntry {
            id: start.id,
            chunk_x: start.chunk[0],
            chunk_z: start.chunk[1],
            expand_box,
            pieces: start.pieces,
        });
    }
    entries
}

/// Encodes the not-yet-sent `minecraft:debug/structures` payloads for `starts`, recording
/// each `(dimension, id, start chunk)` in `sent`.
fn debug_structure_events(
    sent: &mut HashSet<(String, String, i32, i32)>,
    dimension: &str,
    starts: &[RawStructureStart],
) -> Vec<Vec<u8>> {
    let mut payloads = Vec::new();
    for start in starts {
        let key = (
            dimension.to_owned(),
            start.id.clone(),
            start.chunk[0],
            start.chunk[1],
        );
        if !sent.insert(key) {
            continue;
        }
        payloads.push(debug::structures_payload(
            dimension,
            start.main_bb,
            &start.pieces,
        ));
    }
    payloads
}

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

fn prepare_player_nbt(tag: &mut Tag, filter: Option<&EntityDataConfig>, permission: u8) {
    let Tag::Compound(map) = tag else {
        return;
    };
    map.insert("id".into(), string("minecraft:player"));
    map.remove(&JavaString::from("SelectedItem"));
    if let Some(cfg) = filter {
        let allow_inventory = cfg.nbt_allow_player_inventory
            && allowed(permission, cfg.player_inventory_permission_level);
        if !allow_inventory {
            map.insert("Inventory".into(), Tag::List(Vec::new()));
        }
        let allow_ender = cfg.nbt_allow_player_ender_items
            && allowed(permission, cfg.player_ender_items_permission_level);
        if !allow_ender {
            map.insert("EnderItems".into(), Tag::List(Vec::new()));
        }
    }
}

fn ensure_non_player_id(game: &Game, tag: &mut Tag, entity_id: i32) {
    let Tag::Compound(map) = tag else {
        return;
    };
    if map.contains_key(&JavaString::from("id")) {
        return;
    }
    let Ok(raw_id) = u32::try_from(entity_id) else {
        return;
    };
    if let Some(Tag::String(id)) = game.persist.raw.get(&raw_id).and_then(|raw| raw.get("id")) {
        map.insert("id".into(), Tag::String(id.clone()));
    }
}

// ---------------------------------------------------------------------------
// Paste, debug, recipe and HUD helpers.

/// The Servux config while the module is on (`None` when Servux is off).
fn servux_config<R>(f: impl FnOnce(&Config) -> R) -> Option<R> {
    super::with_state(|state| state.servux.as_ref().map(|sx| f(&sx.config))).flatten()
}

/// Whether the entity_data provider toggle AND `entity_data.fix_allay_gathering`
/// are both enabled.
fn fix_allay_gathering_enabled_for(config: &Config) -> bool {
    config.toggles.entity_data && config.entity_data.fix_allay_gathering
}

/// `entity_data.fix_allay_gathering`: whether Servux's allay gathering fix is
/// on, gated by the `entity_data` provider toggle. Wired into `game/allays.rs`.
pub(crate) fn fix_allay_gathering_enabled() -> bool {
    servux_config(fix_allay_gathering_enabled_for).unwrap_or(false)
}

/// Whether the entity_data provider toggle AND `entity_data.nbt_query_override`
/// are both enabled.
fn nbt_query_override_enabled_for(config: &Config) -> bool {
    config.toggles.entity_data && config.entity_data.nbt_query_override
}

/// `entity_data.nbt_query_override`: whether the game's NBT-query packet
/// handling should use Servux's permission-gated override, gated by the
/// `entity_data` provider toggle. Wired into `game/lan_actions.rs`.
#[allow(dead_code)]
pub(crate) fn nbt_query_override_enabled() -> bool {
    servux_config(nbt_query_override_enabled_for).unwrap_or(false)
}

/// `entity_data.nbt_query_permission_level`: the permission the NBT query
/// override requires (Servux's default 2 when the module is off).
#[allow(dead_code)]
pub(crate) fn nbt_query_permission_level() -> i32 {
    servux_config(|config| config.entity_data.nbt_query_permission_level).unwrap_or(2)
}

fn nbt_query_permission_override_for(config: &Config, permission: u8) -> bool {
    nbt_query_override_enabled_for(config)
        && i32::from(permission) >= config.entity_data.nbt_query_permission_level
}

/// Whether a player of `permission` may use Servux's NBT query override,
/// gated by the `entity_data` provider toggle. Wired into `game/lan_actions.rs`.
#[allow(dead_code)]
pub(crate) fn nbt_query_permission_override(permission: u8) -> bool {
    servux_config(|config| nbt_query_permission_override_for(config, permission)).unwrap_or(false)
}

/// The effective permission check for vanilla's `EntityTagQuery` and
/// `BlockEntityTagQuery` handlers: level 2 normally, or
/// `nbt_query_permission_level` while `nbt_query_override` is on.
fn nbt_query_allowed_level(permission: u8, override_enabled: bool, override_level: i32) -> bool {
    let required = if override_enabled { override_level } else { 2 };
    i32::from(permission) >= required
}

fn nbt_query_allowed_for(config: &Config, permission: u8) -> bool {
    nbt_query_allowed_level(
        permission,
        nbt_query_override_enabled_for(config),
        config.entity_data.nbt_query_permission_level,
    )
}

/// Whether a player of `permission` may answer an entity or block-entity NBT
/// query, honouring `entity_data.nbt_query_override` when the `entity_data`
/// provider toggle is on (Servux replaces vanilla's level-2 check with
/// `nbt_query_permission_level`); vanilla's check applies otherwise. Wired into
/// `game/lan_actions.rs`.
#[allow(dead_code)]
pub(crate) fn nbt_query_allowed(permission: u8) -> bool {
    servux_config(|config| nbt_query_allowed_for(config, permission))
        .unwrap_or_else(|| nbt_query_allowed_level(permission, false, 2))
}

/// Whether allays may gather items: Servux's `MixinMobEntity` allay-gathering
/// fix makes the `mob_griefing` check true while `fix_allay_gathering` is on.
pub(crate) fn allay_gathering_allowed(mob_griefing: bool, fix_allay_gathering: bool) -> bool {
    mob_griefing || fix_allay_gathering
}

/// Whether the world block at `pos` is one of the three air states
/// (`ReplaceMode::None` places only into air).
fn world_block_is_air(game: &Game, pos: [i32; 3]) -> bool {
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let name = &game.res.facts().get(state).name;
    matches!(
        &**name,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

fn tps_values(game: &Game) -> (f64, f64) {
    let mspt = game.clock.average_nanos() as f64 / 1e6;
    let rate = game.clock.rate();
    let millis_per_tick = if rate > 0.0 {
        1000.0 / f64::from(rate)
    } else {
        50.0
    };
    let tps = if game.clock.frozen() {
        0.0
    } else {
        let floor = if game.clock.sprinting() {
            0.0
        } else {
            millis_per_tick
        };
        let denom = floor.max(mspt);
        if denom > 0.0 { 1000.0 / denom } else { 0.0 }
    };
    (tps, mspt)
}

/// A `servux::nbt::Tag` as `horizon_world`'s NBT through the network codec.
fn servux_nbt_to_world(tag: &remote_nbt::Tag) -> Option<Tag> {
    let bytes = remote_nbt::write_network(tag);
    let mut reader = horizon_protocol::buf::Reader::new(&bytes);
    reader.nbt().ok()
}

/// `horizon_world`'s NBT as a `servux::nbt::Tag` through the network codec.
fn world_nbt_to_servux(tag: &Tag) -> Option<remote_nbt::Tag> {
    let bytes = horizon_world::nbt::write_network(tag, horizon_world::nbt::Limits::saved()).ok()?;
    remote_nbt::parse_network_exact(&bytes).ok()
}

fn servux_tag_uuid(tag: &remote_nbt::Tag) -> Option<[i32; 4]> {
    match tag.get("UUID") {
        Some(remote_nbt::Tag::IntArray(v)) if v.len() == 4 => Some([v[0], v[1], v[2], v[3]]),
        _ => None,
    }
}

fn world_tag_uuid(tag: &Tag) -> Option<[i32; 4]> {
    match tag.get("UUID") {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some([v[0], v[1], v[2], v[3]]),
        _ => None,
    }
}

fn guest_paste_allowed(host: &LanHost, gi: usize, what: &str) -> bool {
    let Some(guest) = host.hub.guests.get(gi) else {
        crate::game::dedicated::log(
            "WARN",
            &format!("Servux: {what}: the requesting player is gone"),
        );
        return false;
    };
    if guest.game_mode != CREATIVE {
        crate::game::dedicated::log(
            "WARN",
            &format!(
                "Servux: {what}: player {} is not in creative mode",
                guest.name
            ),
        );
        return false;
    }
    true
}

fn guest_floor_pos(host: &LanHost, gi: usize) -> [i32; 3] {
    host.hub.guests.get(gi).map_or([0, 64, 0], |g| {
        [
            g.position[0].floor() as i32,
            g.position[1].floor() as i32,
            g.position[2].floor() as i32,
        ]
    })
}

fn litematic_name(litematic: &Litematic, fallback: Option<&str>) -> String {
    if !litematic.metadata.name.is_empty() {
        litematic.metadata.name.clone()
    } else {
        fallback
            .filter(|name| !name.is_empty())
            .unwrap_or("unnamed")
            .to_owned()
    }
}

fn is_known_tweak_key(key: &str) -> bool {
    matches!(
        key,
        "Task"
            | "id"
            | "stackableShulkers"
            | "stackingShulkers"
            | "stackable_shulkers"
            | "stackableShulkersMax"
            | "stackingShulkersMax"
            | "stackable_shulkers_count"
            | "stackableShulkersFix"
            | "stackingShulkersFix"
            | "stackable_shulkers_fix"
    )
}

/// Applies one block entity's NBT at `pos`: an existing block entity goes
/// through the game's `/setblock` block-entity loader (which keeps the
/// existing `id`, `x`, `y` and `z`); when the position has no block entity yet
/// (a pasted block whose state already matched the world), a default block
/// entity of the block there is created first (or one decoded from an explicit
/// different `id`), then dropped again if the NBT does not load.
fn apply_block_entity_nbt(
    game: &mut Game,
    pos: [i32; 3],
    tag: &remote_nbt::Tag,
) -> Result<(), String> {
    let Some(mut world_tag) = servux_nbt_to_world(tag) else {
        return Err("invalid NBT".to_owned());
    };
    if !matches!(world_tag, Tag::Compound(_)) {
        return Err("block entity NBT is not a compound".to_owned());
    }
    if let Tag::Compound(map) = &mut world_tag {
        map.insert("x".into(), Tag::Int(pos[0]));
        map.insert("y".into(), Tag::Int(pos[1]));
        map.insert("z".into(), Tag::Int(pos[2]));
    }
    let key = (pos[0], pos[1], pos[2]);
    let existing = game.block_entity_nbt(pos);
    let live = game.world.block_entities.contains_key(&key);
    if live || existing.is_some() {
        if let Tag::Compound(map) = &mut world_tag
            && !map.contains_key(&JavaString::from("id"))
        {
            let id = existing
                .and_then(|existing| existing.get("id").cloned())
                .ok_or_else(|| "no block entity exists at the position".to_owned())?;
            map.insert("id".into(), id);
        }
        let text = snbt::to_snbt(&world_tag);
        let applied = game.load_block_entity_nbt(pos, &text);
        return if applied || game.block_entity_nbt(pos).is_some() {
            Ok(())
        } else {
            Err("no block entity exists at the position".to_owned())
        };
    }
    // No block entity exists at the position yet: create the block's default
    // one, or decode the NBT when it names another block entity id.
    let explicit_id = world_tag.get("id").and_then(|id| match id {
        Tag::String(id) => Some(id.to_string_lossy()),
        _ => None,
    });
    let block_name = game.data_block_name(pos);
    let Some(default_be) = game.new_block_entity(&block_name) else {
        return Err("no block entity exists at the position".to_owned());
    };
    let default_tag = horizon_client::save::encode_block_entity(key, &default_be, &block_name);
    let default_id = default_tag.get("id").and_then(|id| match id {
        Tag::String(id) => Some(id.to_string_lossy()),
        _ => None,
    });
    let id = explicit_id
        .clone()
        .or_else(|| default_id.clone())
        .ok_or_else(|| "no block entity exists at the position".to_owned())?;
    if let Tag::Compound(map) = &mut world_tag
        && !map.contains_key(&JavaString::from("id"))
    {
        map.insert("id".into(), string(&id));
    }
    if explicit_id
        .as_deref()
        .is_some_and(|id| default_id.as_deref() != Some(id))
    {
        let Some((_, entity)) = game.decode_block_entity_at(pos, &world_tag) else {
            return Err(format!(
                "could not decode block entity {id} at the position"
            ));
        };
        game.world.block_entities.insert(key, entity);
        game.world.modified.insert((pos[0] >> 4, pos[2] >> 4));
        return Ok(());
    }
    game.world.block_entities.insert(key, default_be);
    let text = snbt::to_snbt(&world_tag);
    let applied = game.load_block_entity_nbt(pos, &text);
    let valid_default = !applied && game.decode_block_entity_at(pos, &world_tag).is_some();
    if applied || valid_default {
        game.world.modified.insert((pos[0] >> 4, pos[2] >> 4));
        Ok(())
    } else {
        game.world.block_entities.remove(&key);
        Err("could not load block entity NBT at the position".to_owned())
    }
}

fn apply_entity_paste(
    game: &mut Game,
    paste: EntityPaste,
    outer_uuid: Option<[i32; 4]>,
) -> Result<String, String> {
    match paste {
        EntityPaste::BlockEntity { pos, nbt } => {
            let Some(pos) = pos else {
                return Err("block entity paste has no position".to_owned());
            };
            apply_block_entity_nbt(game, pos, &nbt)?;
            Ok(format!(
                "block entity at [{}, {}, {}]",
                pos[0], pos[1], pos[2]
            ))
        }
        EntityPaste::Entity {
            entity_id,
            pos,
            nbt,
        } => {
            let world_tag =
                servux_nbt_to_world(&nbt).ok_or_else(|| "invalid entity NBT".to_owned())?;
            if !matches!(world_tag, Tag::Compound(_)) {
                return Err("entity NBT is not a compound".to_owned());
            }
            let uuid = world_tag_uuid(&world_tag).or(outer_uuid);
            let mut target = None;
            if let Some(uuid) = uuid {
                for candidate in game.level_candidates() {
                    if matches!(candidate, Target::Guest(_) | Target::Player) {
                        continue;
                    }
                    let Some(id) = target_entity_id(candidate) else {
                        continue;
                    };
                    let Ok(raw) = u32::try_from(id) else {
                        continue;
                    };
                    if game.persist.uuids.get(&raw) == Some(&uuid) {
                        target = Some(candidate);
                        break;
                    }
                }
            }
            let target = if let Some(target) = target {
                Some(target)
            } else if let Some(id) = entity_id {
                game.level_entity(id)
                    .filter(|t| !matches!(t, Target::Guest(_) | Target::Player))
            } else if let Some(pos) = pos {
                let mut best: Option<(f64, Target)> = None;
                for candidate in game.level_candidates() {
                    if matches!(candidate, Target::Guest(_) | Target::Player) {
                        continue;
                    }
                    let Some(at) = game.target_position(candidate) else {
                        continue;
                    };
                    let d2 = (at[0] - pos[0]).powi(2)
                        + (at[1] - pos[1]).powi(2)
                        + (at[2] - pos[2]).powi(2);
                    if d2 <= 1.0 && best.is_none_or(|(best_d, _)| d2 < best_d) {
                        best = Some((d2, candidate));
                    }
                }
                best.map(|(_, candidate)| candidate)
            } else {
                None
            };
            let Some(target) = target else {
                return match pos {
                    Some(pos) => Err(format!(
                        "no matching entity found near [{}, {}, {}]",
                        pos[0], pos[1], pos[2]
                    )),
                    None => Err("no matching entity found".to_owned()),
                };
            };
            let kind = game.target_type(target);
            game.apply_entity_nbt(target, world_tag)
                .map_err(|_| "could not apply entity NBT".to_owned())?;
            Ok(format!("{kind} entity"))
        }
    }
}

fn parse_debug_nbt(nbt: &[u8]) -> Option<Tag> {
    let mut reader = horizon_protocol::buf::Reader::new(nbt);
    reader.nbt().ok()
}

fn debug_services_from_tag(tag: &Tag) -> Vec<String> {
    for key in ["services", "Services"] {
        if let Some(Tag::List(items)) = tag.get(key) {
            return items
                .iter()
                .filter_map(|item| match item {
                    Tag::String(s) => Some(s.to_string_lossy()),
                    _ => None,
                })
                .collect();
        }
    }
    Vec::new()
}

fn recipe_entry_compound(id_value: &str, recipe: Tag) -> Tag {
    Tag::compound([
        ("id_reg", string("minecraft:recipe")),
        ("id_value", string(id_value)),
        ("recipe", recipe),
    ])
}

fn template_result_tag(template: &Template) -> Option<Tag> {
    let item = template.item.as_deref()?;
    let mut entries: Vec<(&str, Tag)> = vec![
        ("id", string(item)),
        (
            "count",
            Tag::Int(i32::try_from(template.count).unwrap_or(i32::MAX)),
        ),
    ];
    if let Some(components) =
        horizon_client::item_data::components_tag(template.damage, template.extra.as_deref())
    {
        entries.push(("components", components));
    }
    Some(Tag::compound(entries))
}

fn stack_result_tag(stack: &ItemStack) -> Tag {
    let mut entries: Vec<(&str, Tag)> = vec![
        ("id", string(&*stack.item)),
        (
            "count",
            Tag::Int(i32::try_from(stack.count).unwrap_or(i32::MAX)),
        ),
    ];
    if let Some(components) = horizon_client::item_data::components_tag(stack.damage, stack.data())
    {
        entries.push(("components", components));
    }
    Tag::compound(entries)
}

fn ingredient_nbt(ingredient: &Ingredient) -> Tag {
    if let Some((_, map)) = &ingredient.custom {
        return crate::lan::data::json_to_nbt(&serde_json::Value::Object(map.clone()));
    }
    match ingredient.order.len() {
        0 => Tag::List(Vec::new()),
        1 => string(&ingredient.order[0]),
        _ => Tag::List(ingredient.order.iter().map(|item| string(item)).collect()),
    }
}

fn ingredient_key(ingredient: &Ingredient) -> String {
    let order: Vec<String> = if ingredient.order.is_empty() {
        let mut items: Vec<String> = ingredient.items.iter().cloned().collect();
        items.sort();
        items
    } else {
        ingredient.order.clone()
    };
    let custom = ingredient
        .custom
        .as_ref()
        .map_or("", |(kind, _)| kind.as_str());
    format!("{custom}\u{1f}{}", order.join("\u{1f}"))
}

fn symbol_for(index: usize) -> Option<char> {
    match index {
        0..=25 => Some((b'A' + index as u8) as char),
        26..=51 => Some((b'a' + (index - 26) as u8) as char),
        _ => None,
    }
}

/// One crafting recipe entry as Servux's HUD recipe manager sends it. Special
/// recipes (`Recipe::Special`) encode their serializer id and category; only
/// `crafting_transmute` carries inputs/result (`crafting_dye`/`crafting_imbue`
/// keep their 26.x type names and category so datapacks round-trip). Custom
/// recipes with an itemless result are skipped.
fn recipe_entry_nbt(name: &str, recipe: &Recipe, meta: Option<&(String, String)>) -> Option<Tag> {
    let id = recipe_id(name);
    let (category, group) = meta.cloned().unwrap_or_default();
    let mut fields: Vec<(&str, Tag)> = Vec::new();
    match recipe {
        Recipe::Special(special) => {
            let category = if category.is_empty() {
                "misc".to_owned()
            } else {
                category.clone()
            };
            match special {
                Special::Transmute {
                    input,
                    material,
                    result,
                    ..
                } => {
                    let result_tag = template_result_tag(result)?;
                    fields.push(("type", string("minecraft:crafting_transmute")));
                    if !group.is_empty() {
                        fields.push(("group", string(&group)));
                    }
                    fields.push(("category", string(&category)));
                    fields.push(("input", ingredient_nbt(input)));
                    fields.push(("material", ingredient_nbt(material)));
                    fields.push(("result", result_tag));
                }
                Special::ArmorDye
                | Special::BookCloning { .. }
                | Special::MapCloning
                | Special::MapExtending { .. }
                | Special::FireworkRocket { .. }
                | Special::FireworkStar { .. }
                | Special::FireworkStarFade { .. }
                | Special::TippedArrow
                | Special::BannerDuplicate { .. }
                | Special::ShieldDecoration { .. }
                | Special::RepairItem
                | Special::DecoratedPot { .. }
                | Special::Dye { .. }
                | Special::Imbue { .. } => {
                    fields.push(("type", string(special_type_id(special))));
                    fields.push(("category", string(&category)));
                }
            }
        }
        Recipe::Shaped {
            width,
            height,
            cells,
            result,
            show_notification,
        } => {
            let result_tag = template_result_tag(result)?;
            let mut symbols: Vec<(String, char, &Ingredient)> = Vec::new();
            let mut pattern = Vec::with_capacity(*height);
            for y in 0..*height {
                let mut row = String::with_capacity(*width);
                for x in 0..*width {
                    let Some(ingredient) = cells.get(y * *width + x).and_then(Option::as_ref)
                    else {
                        row.push(' ');
                        continue;
                    };
                    let key = ingredient_key(ingredient);
                    let symbol = if let Some(index) = symbols
                        .iter()
                        .position(|entry| entry.0.as_str() == key.as_str())
                    {
                        symbols[index].1
                    } else {
                        let symbol = symbol_for(symbols.len())?;
                        symbols.push((key, symbol, ingredient));
                        symbol
                    };
                    row.push(symbol);
                }
                pattern.push(string(&row));
            }
            let key_entries: Vec<(JavaString, Tag)> = symbols
                .iter()
                .map(|entry| {
                    let name = entry.1.to_string();
                    (JavaString::from(name.as_str()), ingredient_nbt(entry.2))
                })
                .collect();
            fields.push(("type", string("minecraft:crafting_shaped")));
            if !category.is_empty() {
                fields.push(("category", string(&category)));
            }
            if !group.is_empty() {
                fields.push(("group", string(&group)));
            }
            fields.push(("pattern", Tag::List(pattern)));
            fields.push(("key", Tag::compound(key_entries)));
            fields.push(("result", result_tag));
            if !*show_notification {
                fields.push(("show_notification", Tag::Byte(0)));
            }
        }
        Recipe::Shapeless {
            ingredients,
            result,
        } => {
            let result_tag = template_result_tag(result)?;
            fields.push(("type", string("minecraft:crafting_shapeless")));
            if !category.is_empty() {
                fields.push(("category", string(&category)));
            }
            if !group.is_empty() {
                fields.push(("group", string(&group)));
            }
            fields.push((
                "ingredients",
                Tag::List(ingredients.iter().map(ingredient_nbt).collect()),
            ));
            fields.push(("result", result_tag));
        }
    }
    Some(recipe_entry_compound(&id, Tag::compound(fields)))
}

/// The DFU serializer id of a special recipe: 1.21.5's CustomRecipe.Serializer
/// ids for its custom recipes, `minecraft:crafting_transmute` for Transmute,
/// and the 26.x `crafting_dye`/`crafting_imbue` ids for those variants so
/// datapacks that name them round-trip.
fn special_type_id(special: &Special) -> &'static str {
    match special {
        Special::ArmorDye => "minecraft:crafting_special_armordye",
        Special::BookCloning { .. } => "minecraft:crafting_special_bookcloning",
        Special::MapCloning => "minecraft:crafting_special_mapcloning",
        Special::MapExtending { .. } => "minecraft:crafting_special_mapextending",
        Special::FireworkRocket { .. } => "minecraft:crafting_special_firework_rocket",
        Special::FireworkStar { .. } => "minecraft:crafting_special_firework_star",
        Special::FireworkStarFade { .. } => "minecraft:crafting_special_firework_star_fade",
        Special::TippedArrow => "minecraft:crafting_special_tippedarrow",
        Special::BannerDuplicate { .. } => "minecraft:crafting_special_bannerduplicate",
        Special::ShieldDecoration { .. } => "minecraft:crafting_special_shielddecoration",
        Special::RepairItem => "minecraft:crafting_special_repairitem",
        Special::DecoratedPot { .. } => "minecraft:crafting_decorated_pot",
        Special::Transmute { .. } => "minecraft:crafting_transmute",
        Special::Dye { .. } => "minecraft:crafting_dye",
        Special::Imbue { .. } => "minecraft:crafting_imbue",
    }
}

fn cooking_entry_nbt(cooking: &Cooking) -> Tag {
    let kind = if cooking.kind.contains(':') {
        cooking.kind.clone()
    } else {
        format!("minecraft:{}", cooking.kind)
    };
    let mut fields: Vec<(&str, Tag)> = vec![
        ("type", string(&kind)),
        ("ingredient", ingredient_nbt(&cooking.ingredient)),
        ("result", stack_result_tag(&cooking.result)),
        (
            "experience",
            Tag::Double(f64::from(cooking.experience).to_bits()),
        ),
        (
            "cookingtime",
            Tag::Int(i32::try_from(cooking.time).unwrap_or(i32::MAX)),
        ),
    ];
    if !cooking.group.is_empty() {
        fields.push(("group", string(&cooking.group)));
    }
    if !cooking.category.is_empty() {
        fields.push(("category", string(&cooking.category)));
    }
    recipe_entry_compound(&recipe_id(&cooking.id), Tag::compound(fields))
}

fn custom_entry_nbt(custom: &CustomRecipe) -> Tag {
    recipe_entry_compound(
        &custom.id,
        crate::lan::data::json_to_nbt(custom.json.as_ref()),
    )
}

/// Whether a station ingredient is absent or an empty holder set; the recipe
/// manager omits those `template`/`addition` fields, as vanilla's codec does.
fn ingredient_is_empty(ingredient: &Ingredient) -> bool {
    ingredient.order.is_empty()
        && ingredient.items.is_empty()
        && ingredient.custom.is_none()
        && ingredient.children.is_none()
}

/// A `minecraft:stonecutting` recipe entry: `{type, group?, ingredient,
/// result}` with no category or show_notification.
fn stonecutting_entry_nbt(stonecutting: &horizon_client::stations::Stonecutting) -> Option<Tag> {
    let result_tag = template_result_tag(&stonecutting.template)?;
    let mut fields: Vec<(&str, Tag)> = vec![("type", string("minecraft:stonecutting"))];
    if !stonecutting.group.is_empty() {
        fields.push(("group", string(&stonecutting.group)));
    }
    fields.push(("ingredient", ingredient_nbt(&stonecutting.input)));
    fields.push(("result", result_tag));
    Some(recipe_entry_compound(
        &recipe_id(&stonecutting.id),
        Tag::compound(fields),
    ))
}

/// A `minecraft:smithing_transform` or `minecraft:smithing_trim` recipe entry.
/// Transform omits an absent/empty template or addition and encodes its
/// result template; trim carries its pattern id and no result.
fn smithing_entry_nbt(smithing: &Smithing) -> Option<Tag> {
    match smithing {
        Smithing::Transform {
            id,
            template,
            base,
            addition,
            result,
        } => {
            let result_tag = template_result_tag(result)?;
            let mut fields: Vec<(&str, Tag)> =
                vec![("type", string("minecraft:smithing_transform"))];
            if !ingredient_is_empty(template) {
                fields.push(("template", ingredient_nbt(template)));
            }
            fields.push(("base", ingredient_nbt(base)));
            if !ingredient_is_empty(addition) {
                fields.push(("addition", ingredient_nbt(addition)));
            }
            fields.push(("result", result_tag));
            Some(recipe_entry_compound(id, Tag::compound(fields)))
        }
        Smithing::Trim {
            id,
            template,
            base,
            addition,
            pattern,
        } => Some(recipe_entry_compound(
            id,
            Tag::compound([
                ("type", string("minecraft:smithing_trim")),
                ("template", ingredient_nbt(template)),
                ("base", ingredient_nbt(base)),
                ("addition", ingredient_nbt(addition)),
                ("pattern", string(pattern)),
            ]),
        )),
    }
}

/// The recipe entries of `recipes` and the station recipes in vanilla
/// `RecipeManager` order: registration key (file path then namespace) across
/// every recipe type (crafting, cooking, custom and stations).
fn recipe_manager_entries(
    recipes: &horizon_client::crafting::Recipes,
    stations: &StationRecipes,
) -> Vec<Tag> {
    let mut entries: Vec<(String, Tag)> = Vec::new();
    for (name, recipe) in &recipes.crafting {
        if let Some(entry) = recipe_entry_nbt(name, recipe, recipes.meta.get(name)) {
            entries.push((recipe_id(name), entry));
        }
    }
    for cooking in &recipes.cooking {
        entries.push((recipe_id(&cooking.id), cooking_entry_nbt(cooking)));
    }
    let mut kinds: Vec<&String> = recipes.custom.keys().collect();
    kinds.sort();
    for kind in kinds {
        if let Some(entries_for_kind) = recipes.custom.get(kind.as_str()) {
            for custom in entries_for_kind {
                entries.push((custom.id.clone(), custom_entry_nbt(custom)));
            }
        }
    }
    for stonecutting in &stations.stonecutting {
        if let Some(entry) = stonecutting_entry_nbt(stonecutting) {
            entries.push((recipe_id(&stonecutting.id), entry));
        }
    }
    for smithing in &stations.smithing {
        if let Some(entry) = smithing_entry_nbt(smithing) {
            entries.push((recipe_id(smithing.id()), entry));
        }
    }
    entries.sort_by_cached_key(|(id, _)| registration_key(id));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

/// The `RecipeManager` compound MiniHUD's recipe manager request receives.
fn recipe_manager_nbt(
    recipes: &horizon_client::crafting::Recipes,
    stations: &StationRecipes,
) -> Tag {
    Tag::compound([(
        "RecipeManager",
        Tag::List(recipe_manager_entries(recipes, stations)),
    )])
}

// ---------------------------------------------------------------------------
// Tests.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_config_uses_default_toggles_and_settings() {
        let (config, warnings) = Config::parse(None, Path::new("config/servux.json"));
        assert!(warnings.is_empty());
        assert_eq!(config, Config::default());
        assert!(config.toggles.structure_bounding_boxes);
        assert!(config.toggles.hud_data);
        assert!(config.toggles.entity_data);
        assert!(config.toggles.tweaks_data);
        assert!(config.toggles.litematic_data);
        assert!(!config.toggles.debug_data);
        assert_eq!(config.structure_bounding_boxes.permission_level, 0);
        assert!(!config.structure_bounding_boxes.structures_blacklist_enabled);
        assert!(!config.structure_bounding_boxes.structures_whitelist_enabled);
        assert_eq!(
            config.structure_bounding_boxes.structures_blacklist,
            vec!["minecraft:buried_treasure".to_owned()]
        );
        assert!(
            config
                .structure_bounding_boxes
                .structures_whitelist
                .is_empty()
        );
        assert_eq!(config.structure_bounding_boxes.update_interval, 40);
        assert_eq!(config.structure_bounding_boxes.timeout, 600);
        assert_eq!(config.hud_data.update_interval, 40);
        assert!(!config.hud_data.share_weather_status);
        assert!(!config.hud_data.share_seed);
        assert_eq!(config.hud_data.seed_permission_level, 2);
        assert!(!config.hud_data.loggers_enabled);
        assert_eq!(
            config.hud_data.loggers_enable_list,
            vec!["tps".to_owned(), "mob_caps".to_owned()]
        );
        assert!(config.entity_data.nbt_allow_player_inventory);
        assert!(config.entity_data.nbt_allow_player_ender_items);
        assert_eq!(config.entity_data.player_inventory_permission_level, 2);
        assert_eq!(config.entity_data.player_ender_items_permission_level, 2);
        assert!(!config.entity_data.nbt_query_override);
        assert_eq!(config.entity_data.nbt_query_permission_level, 2);
        assert!(config.entity_data.fix_allay_gathering);
        assert!(!config.tweaks_data.stackable_shulkers);
        assert_eq!(config.tweaks_data.stackable_shulkers_count, 64);
        assert!(config.tweaks_data.stackable_shulkers_fix);
        assert_eq!(config.tweaks_data.update_interval, 120);
        assert_eq!(config.litematic_data.permission_level_paste, 0);
        assert!(config.litematic_data.fix_rail_rotations);
        assert!(config.litematic_data.fix_stairs_mirror);
        assert!(config.litematic_data.fix_chest_mirror);
        assert_eq!(config.debug_data.permission_level, 2);
        assert_eq!(config.servux_main.permission_level, 0);
        assert_eq!(config.servux_main.permission_level_admin, 3);
        assert_eq!(config.servux_main.permission_level_easy_place, 0);
        assert!(config.servux_main.easy_place_validator_enabled);
        assert_eq!(config.servux_main.default_language, "en_us");
        assert!(!config.servux_main.debug_log);
        assert_eq!(
            enabled_channels(&config),
            vec![
                CHANNEL_STRUCTURES.to_owned(),
                CHANNEL_HUD.to_owned(),
                CHANNEL_ENTITY.to_owned(),
                CHANNEL_TWEAKS.to_owned(),
                CHANNEL_LITEMATICS.to_owned(),
            ]
        );
    }

    #[test]
    fn toggles_read_provider_flags_including_debug_and_disable_absent_ones() {
        let json = r#"{
            "DataProviderToggles": {
                "structure_bounding_boxes": true,
                "hud_data": false,
                "entity_data": true,
                "tweaks_data": true,
                "litematic_data": false,
                "debug_data": true,
                "servux_main": true
            }
        }"#;
        let (config, warnings) = Config::parse(Some(json), Path::new("servux.json"));
        assert!(warnings.is_empty());
        assert!(config.toggles.structure_bounding_boxes);
        assert!(!config.toggles.hud_data);
        assert!(config.toggles.entity_data);
        assert!(config.toggles.tweaks_data);
        assert!(!config.toggles.litematic_data);
        assert!(config.toggles.debug_data);
        assert_eq!(
            enabled_channels(&config),
            vec![
                CHANNEL_STRUCTURES.to_owned(),
                CHANNEL_ENTITY.to_owned(),
                CHANNEL_TWEAKS.to_owned(),
                CHANNEL_DEBUG.to_owned(),
            ]
        );

        // A provider absent from the toggles object is off.
        let (config, _) = Config::parse(
            Some(r#"{"DataProviderToggles":{"hud_data":true}}"#),
            Path::new("servux.json"),
        );
        assert!(!config.toggles.structure_bounding_boxes);
        assert!(config.toggles.hud_data);
        assert!(!config.toggles.entity_data);
        assert!(!config.toggles.tweaks_data);
        assert!(!config.toggles.litematic_data);
        assert!(!config.toggles.debug_data);
        assert_eq!(enabled_channels(&config), vec![CHANNEL_HUD.to_owned()]);
    }

    #[test]
    fn servux_main_settings_override_the_defaults() {
        let json = r#"{
            "DataProviderToggles": {},
            "servux_main": {
                "permission_level": 1,
                "permission_level_admin": 4,
                "permission_level_easy_place": 2,
                "easy_place_validator_enabled": false,
                "default_language": "fr_fr",
                "debug_log": true
            }
        }"#;
        let (config, warnings) = Config::parse(Some(json), Path::new("servux.json"));
        assert!(warnings.is_empty());
        assert_eq!(config.servux_main.permission_level, 1);
        assert_eq!(config.servux_main.permission_level_admin, 4);
        assert_eq!(config.servux_main.permission_level_easy_place, 2);
        assert!(!config.servux_main.easy_place_validator_enabled);
        assert_eq!(config.servux_main.default_language, "fr_fr");
        assert!(config.servux_main.debug_log);
        assert!(enabled_channels(&config).is_empty());
    }

    #[test]
    fn provider_settings_override_the_defaults() {
        let json = r#"{
            "DataProviderToggles": {
                "structure_bounding_boxes": true,
                "hud_data": true,
                "entity_data": true,
                "tweaks_data": true,
                "litematic_data": true
            },
            "structure_bounding_boxes": {
                "permission_level": 1,
                "structures_blacklist_enabled": true,
                "structures_whitelist_enabled": true,
                "structures_blacklist": ["minecraft:fortress"],
                "structures_whitelist": ["minecraft:village_plains"],
                "update_interval": 20,
                "timeout": 120
            },
            "hud_data": {
                "permission_level": 2,
                "update_interval": 30,
                "share_weather_status": true,
                "weather_permission_level": 1,
                "share_seed": true,
                "seed_permission_level": 3,
                "loggers_enabled": true,
                "loggers_enable_list": ["tps"],
                "logger_permission_level": 2
            },
            "entity_data": {
                "permission_level": 3,
                "nbt_allow_player_inventory": false,
                "nbt_allow_player_ender_items": false,
                "player_inventory_permission_level": 1,
                "player_ender_items_permission_level": 4,
                "nbt_query_override": true,
                "nbt_query_permission_level": 3,
                "fix_allay_gathering": false
            },
            "tweaks_data": {
                "permission_level": 1,
                "stackable_shulkers": true,
                "stackable_shulkers_count": 99,
                "stackable_shulkers_fix": false,
                "update_interval": 60
            },
            "litematic_data": {
                "permission_level": 2,
                "permission_level_paste": 4,
                "fix_rail_rotations": false,
                "fix_stairs_mirror": false,
                "fix_chest_mirror": false
            },
            "debug_data": {
                "permission_level": 1
            }
        }"#;
        let (config, warnings) = Config::parse(Some(json), Path::new("servux.json"));
        assert!(warnings.is_empty());
        assert_eq!(config.structure_bounding_boxes.permission_level, 1);
        assert!(config.structure_bounding_boxes.structures_blacklist_enabled);
        assert!(config.structure_bounding_boxes.structures_whitelist_enabled);
        assert_eq!(
            config.structure_bounding_boxes.structures_blacklist,
            vec!["minecraft:fortress".to_owned()]
        );
        assert_eq!(
            config.structure_bounding_boxes.structures_whitelist,
            vec!["minecraft:village_plains".to_owned()]
        );
        assert_eq!(config.structure_bounding_boxes.update_interval, 20);
        assert_eq!(config.structure_bounding_boxes.timeout, 120);
        assert_eq!(config.hud_data.permission_level, 2);
        assert_eq!(config.hud_data.update_interval, 30);
        assert!(config.hud_data.share_weather_status);
        assert_eq!(config.hud_data.weather_permission_level, 1);
        assert!(config.hud_data.share_seed);
        assert_eq!(config.hud_data.seed_permission_level, 3);
        assert!(config.hud_data.loggers_enabled);
        assert_eq!(config.hud_data.loggers_enable_list, vec!["tps".to_owned()]);
        assert_eq!(config.hud_data.logger_permission_level, 2);
        assert_eq!(config.entity_data.permission_level, 3);
        assert!(!config.entity_data.nbt_allow_player_inventory);
        assert!(!config.entity_data.nbt_allow_player_ender_items);
        assert_eq!(config.entity_data.player_inventory_permission_level, 1);
        assert_eq!(config.entity_data.player_ender_items_permission_level, 4);
        assert!(config.entity_data.nbt_query_override);
        assert_eq!(config.entity_data.nbt_query_permission_level, 3);
        assert!(!config.entity_data.fix_allay_gathering);
        assert_eq!(config.tweaks_data.permission_level, 1);
        assert!(config.tweaks_data.stackable_shulkers);
        assert_eq!(config.tweaks_data.stackable_shulkers_count, 99);
        assert!(!config.tweaks_data.stackable_shulkers_fix);
        assert_eq!(config.tweaks_data.update_interval, 60);
        assert_eq!(config.litematic_data.permission_level, 2);
        assert_eq!(config.litematic_data.permission_level_paste, 4);
        assert!(!config.litematic_data.fix_rail_rotations);
        assert!(!config.litematic_data.fix_stairs_mirror);
        assert!(!config.litematic_data.fix_chest_mirror);
        assert_eq!(config.debug_data.permission_level, 1);
    }

    #[test]
    fn invalid_config_falls_back_to_defaults_with_a_warning() {
        let (config, warnings) = Config::parse(Some("{ not json"), Path::new("config/servux.json"));
        assert_eq!(config, Config::default());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("servux.json"));
        let (config, warnings) = Config::parse(Some("[]"), Path::new("servux.json"));
        assert_eq!(config, Config::default());
        assert_eq!(warnings.len(), 1);
    }

    fn temp_path(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "horizon-servux-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn test_servux(config: Config, path: PathBuf) -> Servux {
        Servux {
            config,
            config_path: path,
            config_dirty: false,
            structures: HashMap::new(),
            hud: HashSet::new(),
            entities: HashSet::new(),
            tweaks: HashSet::new(),
            litematics: HashSet::new(),
            debug: HashSet::new(),
            debug_services: HashMap::new(),
            debug_nbt: HashMap::new(),
            debug_sent_structures: HashMap::new(),
            splitter: HashMap::new(),
            transmit: TransmitSessions::new(),
            sent_join: HashMap::new(),
            last_spawn: HashMap::new(),
            last_weather: HashMap::new(),
            loggers: HashMap::new(),
        }
    }

    fn text(tag: &Tag) -> Option<String> {
        match tag {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    #[test]
    fn config_saves_and_reloads_round_trip() {
        let path = temp_path("servux.json");
        let config = Config {
            toggles: Toggles {
                debug_data: true,
                ..Toggles::default()
            },
            hud_data: HudConfig {
                share_seed: true,
                ..HudConfig::default()
            },
            entity_data: EntityDataConfig {
                nbt_query_override: true,
                nbt_query_permission_level: 3,
                fix_allay_gathering: false,
                ..EntityDataConfig::default()
            },
            tweaks_data: TweaksConfig {
                stackable_shulkers: true,
                stackable_shulkers_count: 32,
                stackable_shulkers_fix: false,
                ..TweaksConfig::default()
            },
            litematic_data: LitematicConfig {
                fix_rail_rotations: false,
                fix_stairs_mirror: false,
                fix_chest_mirror: false,
                ..LitematicConfig::default()
            },
            debug_data: DebugConfig {
                permission_level: 1,
            },
            servux_main: ServuxMainConfig {
                permission_level_admin: 2,
                default_language: "en_gb".to_owned(),
                debug_log: true,
                ..ServuxMainConfig::default()
            },
            ..Config::default()
        };
        let text = serde_json::to_string(&config_to_json(&config)).unwrap();
        let (parsed, warnings) = Config::parse(Some(&text), &path);
        assert!(warnings.is_empty());
        assert_eq!(parsed, config);

        let mut sx = test_servux(Config::default(), path.clone());
        sx.config = config.clone();
        sx.config_dirty = true;
        sx.save_config().unwrap();
        assert!(!sx.config_dirty);
        let (disk, warnings) = Config::parse(Some(&std::fs::read_to_string(&path).unwrap()), &path);
        assert!(warnings.is_empty());
        assert_eq!(disk, config);

        sx.config.hud_data.update_interval = 20;
        sx.config_dirty = true;
        sx.save_config().unwrap();
        sx.config = Config::default();
        sx.config_dirty = true;
        sx.reload_config();
        assert!(!sx.config_dirty);
        assert_eq!(sx.config.hud_data.update_interval, 20);
        assert_eq!(sx.config.tweaks_data.stackable_shulkers_count, 32);
        assert!(!sx.config.tweaks_data.stackable_shulkers_fix);
        assert!(sx.config.entity_data.nbt_query_override);
        assert_eq!(sx.config.entity_data.nbt_query_permission_level, 3);
        assert!(!sx.config.entity_data.fix_allay_gathering);
        assert!(!sx.config.litematic_data.fix_rail_rotations);
        assert!(!sx.config.litematic_data.fix_stairs_mirror);
        assert!(!sx.config.litematic_data.fix_chest_mirror);
        assert_eq!(sx.config.debug_data.permission_level, 1);
        assert!(sx.config.servux_main.debug_log);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn settings_registry_lists_values_defaults_and_updates() {
        let path = temp_path("servux.json");
        let mut sx = test_servux(Config::default(), path.clone());
        let views = sx.settings();
        assert_eq!(views.len(), 41);
        assert_eq!(views[0].provider, STRUCTURES);
        assert_eq!(views.last().unwrap().provider, MAIN);
        assert_eq!(
            sx.get_setting("servux_main:permission_level_admin")
                .unwrap(),
            "3"
        );
        assert_eq!(sx.get_setting("debug_data:permission_level").unwrap(), "2");
        assert_eq!(
            sx.default_setting("debug_data:permission_level").unwrap(),
            "2"
        );
        assert_eq!(
            sx.get_setting("hud_data:loggers_enable_list").unwrap(),
            "tps,mob_caps"
        );
        assert_eq!(
            sx.get_setting("tweaks_data:stackable_shulkers_count")
                .unwrap(),
            "64"
        );
        assert_eq!(
            sx.default_setting("structure_bounding_boxes:structures_blacklist")
                .unwrap(),
            "minecraft:buried_treasure"
        );
        assert!(
            sx.get_setting("nope")
                .unwrap_err()
                .contains("Unknown setting")
        );
        assert!(
            sx.get_setting("permission_level")
                .unwrap_err()
                .contains("Ambiguous")
        );

        assert_eq!(
            sx.set_setting("tweaks_data:stackable_shulkers_count", "99")
                .unwrap(),
            "99"
        );
        assert_eq!(sx.config.tweaks_data.stackable_shulkers_count, 99);
        assert!(sx.config_dirty);
        assert_eq!(
            sx.set_setting("stackable_shulkers_count", "16").unwrap(),
            "16"
        );
        assert_eq!(
            sx.set_setting("tweaks_data:stackable_shulkers_count", "1")
                .unwrap(),
            "1"
        );
        assert_eq!(sx.config.tweaks_data.stackable_shulkers_count, 1);
        for bad in ["100", "0", "abc", ""] {
            let err = sx
                .set_setting("tweaks_data:stackable_shulkers_count", bad)
                .unwrap_err();
            assert_eq!(err, format!("Invalid value: {bad}"));
        }
        assert_eq!(
            sx.set_setting("tweaks_data:stackable_shulkers_fix", "false")
                .unwrap(),
            "false"
        );
        assert!(!sx.config.tweaks_data.stackable_shulkers_fix);
        assert_eq!(
            sx.set_setting("entity_data:nbt_query_override", "true")
                .unwrap(),
            "true"
        );
        assert!(sx.config.entity_data.nbt_query_override);
        assert_eq!(
            sx.set_setting("entity_data:nbt_query_permission_level", "4")
                .unwrap(),
            "4"
        );
        assert_eq!(sx.config.entity_data.nbt_query_permission_level, 4);
        assert_eq!(
            sx.set_setting("entity_data:fix_allay_gathering", "false")
                .unwrap(),
            "false"
        );
        assert!(!sx.config.entity_data.fix_allay_gathering);
        assert_eq!(
            sx.set_setting("entity_data:fix_allay_gathering", "true")
                .unwrap(),
            "true"
        );
        assert!(sx.config.entity_data.fix_allay_gathering);
        assert_eq!(
            sx.get_setting("litematic_data:fix_rail_rotations").unwrap(),
            "true"
        );
        assert_eq!(
            sx.default_setting("litematic_data:fix_chest_mirror")
                .unwrap(),
            "true"
        );
        assert_eq!(
            sx.set_setting("litematic_data:fix_rail_rotations", "false")
                .unwrap(),
            "false"
        );
        assert!(!sx.config.litematic_data.fix_rail_rotations);
        assert_eq!(
            sx.set_setting("litematic_data:fix_stairs_mirror", "false")
                .unwrap(),
            "false"
        );
        assert!(!sx.config.litematic_data.fix_stairs_mirror);
        assert_eq!(
            sx.set_setting("litematic_data:fix_chest_mirror", "false")
                .unwrap(),
            "false"
        );
        assert!(!sx.config.litematic_data.fix_chest_mirror);
        assert!(
            sx.set_setting("litematic_data:fix_chest_mirror", "yes")
                .is_err()
        );
        assert_eq!(
            sx.set_setting("tweaks_data:update_interval", "40").unwrap(),
            "40"
        );
        assert_eq!(
            sx.set_setting("tweaks_data:update_interval", "1200")
                .unwrap(),
            "1200"
        );
        for bad in ["39", "1201", "abc", ""] {
            let err = sx
                .set_setting("tweaks_data:update_interval", bad)
                .unwrap_err();
            assert_eq!(err, format!("Invalid value: {bad}"));
        }
        assert_eq!(
            sx.set_setting("debug_data:permission_level", "1").unwrap(),
            "1"
        );
        assert_eq!(sx.config.debug_data.permission_level, 1);
        for bad in ["5", "-1", "abc", ""] {
            let err = sx
                .set_setting("debug_data:permission_level", bad)
                .unwrap_err();
            assert_eq!(err, format!("Invalid value: {bad}"));
        }
        assert_eq!(
            sx.set_setting("debug_data:permission_level", "2").unwrap(),
            "2"
        );
        assert_eq!(sx.config.debug_data.permission_level, 2);
        let debug = sx.settings_for_provider("debug_data").unwrap();
        assert_eq!(debug.len(), 1);
        assert_eq!(debug[0].name, "permission_level");
        assert_eq!(
            sx.set_setting("hud_data:share_seed", "true").unwrap(),
            "true"
        );
        assert!(sx.set_setting("hud_data:share_seed", "yes").is_err());
        assert_eq!(
            sx.set_setting("hud_data:loggers_enable_list", "tps, mob_caps")
                .unwrap(),
            "tps,mob_caps"
        );
        assert_eq!(
            sx.config.hud_data.loggers_enable_list,
            vec!["tps".to_owned(), "mob_caps".to_owned()]
        );
        assert_eq!(
            sx.set_setting("servux_main:default_language", "en_gb")
                .unwrap(),
            "en_gb"
        );
        assert!(sx.set_setting("servux_main:default_language", " ").is_err());
        assert_eq!(
            sx.set_setting("structure_bounding_boxes:structures_blacklist", "")
                .unwrap(),
            ""
        );
        assert!(
            sx.config
                .structure_bounding_boxes
                .structures_blacklist
                .is_empty()
        );

        let found = search_settings(&sx.config, "shulker stack");
        assert!(
            found
                .iter()
                .any(|view| view.provider == TWEAKS && view.name == "stackable_shulkers_count")
        );
        assert!(search_settings(&sx.config, "zzzz no").is_empty());
        let tweaks = sx.settings_for_provider("tweaks_data").unwrap();
        assert_eq!(tweaks.len(), 5);
        let tweaks_update_interval = tweaks
            .iter()
            .find(|view| view.name == "update_interval")
            .unwrap();
        assert_eq!(
            tweaks_update_interval.kind,
            SettingKind::Int { min: 40, max: 1200 }
        );
        assert_eq!(
            tweaks_update_interval.examples.to_vec(),
            vec!["40", "120", "600", "1200"]
        );
        let litematic = sx.settings_for_provider("litematic_data").unwrap();
        assert_eq!(litematic.len(), 5);
        assert!(sx.settings_for_provider("bogus").is_none());
        let info = info_lines(&tweaks[0]);
        assert!(info[0].contains("tweaks_data:permission_level"));
        assert!(info.iter().any(|line| line.contains("0..=4")));

        let status = status_lines(&sx);
        assert_eq!(status[0], "Servux: servux-fabric-1.21.5-0.6.1");
        assert!(status.iter().any(|line| line == "servux_main: enabled"));
        assert!(status.iter().any(|line| line.starts_with("Channels:")));
        assert!(status.iter().any(|line| line.contains("(modified)")));
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn completions_offer_subcommands_providers_settings_and_values() {
        assert!(complete_with("", 4, 3).is_none());
        assert!(complete_with(" ", 2, 3).is_none());
        let (start, list) = complete_with(" ", 3, 3).unwrap();
        assert_eq!(start, 1);
        assert_eq!(list, vec!["sendmeta".to_owned(), "status".to_owned()]);
        let (_, list) = complete_with(" ", 4, 3).unwrap();
        for sub in ["info", "list", "reload", "save", "search", "set", "status"] {
            assert!(list.contains(&sub.to_owned()), "{sub}");
        }
        let (start, list) = complete_with(" li", 4, 3).unwrap();
        assert_eq!((start, list), (1, vec!["list".to_owned()]));
        let (start, list) = complete_with(" list h", 4, 3).unwrap();
        assert_eq!(start, 6);
        assert_eq!(list, vec!["hud_data".to_owned()]);
        let (start, list) = complete_with(" set hud_data:share_", 4, 3).unwrap();
        assert_eq!(start, 5);
        assert_eq!(
            list,
            vec![
                "hud_data:share_seed".to_owned(),
                "hud_data:share_weather_status".to_owned()
            ]
        );
        let (start, list) = complete_with(" set hud_data:share_seed t", 4, 3).unwrap();
        assert_eq!(start, 25);
        assert_eq!(list, vec!["true".to_owned()]);
        let (start, list) =
            complete_with(" set tweaks_data:stackable_shulkers_count ", 4, 3).unwrap();
        assert_eq!(start, 42);
        assert!(list.contains(&"64".to_owned()));
        assert!(list.contains(&"99".to_owned()));
        assert!(complete_with(" list h", 3, 3).is_none());
        assert!(complete_with(" ", 3, 4).is_none());
    }

    fn test_ingredient(items: &[&str]) -> Ingredient {
        Ingredient::of(items.iter().map(|item| (*item).to_owned()).collect())
    }

    fn test_template(item: &str, count: u32) -> Template {
        Template {
            item: Some(std::sync::Arc::from(item)),
            count,
            damage: 0,
            extra: None,
        }
    }

    #[test]
    fn recipe_entries_encode_shapeless_shaped_cooking_and_custom_recipes() {
        let planks = test_ingredient(&["minecraft:oak_planks"]);
        let shapeless = Recipe::Shapeless {
            ingredients: vec![planks.clone()],
            result: test_template("minecraft:stick", 4),
        };
        let entry = recipe_entry_nbt(
            "stick",
            &shapeless,
            Some(&("misc".to_owned(), "sticks".to_owned())),
        )
        .unwrap();
        assert_eq!(
            text(entry.get("id_reg").unwrap()).as_deref(),
            Some("minecraft:recipe")
        );
        assert_eq!(
            text(entry.get("id_value").unwrap()).as_deref(),
            Some("minecraft:stick")
        );
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:crafting_shapeless")
        );
        assert_eq!(
            text(recipe.get("category").unwrap()).as_deref(),
            Some("misc")
        );
        assert_eq!(
            text(recipe.get("group").unwrap()).as_deref(),
            Some("sticks")
        );
        let Tag::List(ingredients) = recipe.get("ingredients").unwrap() else {
            panic!("ingredients is a list");
        };
        assert_eq!(ingredients.len(), 1);
        assert_eq!(
            text(&ingredients[0]).as_deref(),
            Some("minecraft:oak_planks")
        );
        let result = recipe.get("result").unwrap();
        assert_eq!(
            text(result.get("id").unwrap()).as_deref(),
            Some("minecraft:stick")
        );
        assert!(matches!(result.get("count"), Some(Tag::Int(4))));

        let logs = test_ingredient(&["minecraft:oak_log", "minecraft:birch_log"]);
        let shaped = Recipe::Shaped {
            width: 2,
            height: 2,
            cells: vec![
                Some(planks.clone()),
                Some(logs.clone()),
                None,
                Some(planks.clone()),
            ],
            result: test_template("minecraft:crafting_table", 1),
            show_notification: true,
        };
        let entry = recipe_entry_nbt("crafting_table", &shaped, None).unwrap();
        let recipe = entry.get("recipe").unwrap();
        // show_notification true is the default and is omitted.
        assert!(recipe.get("show_notification").is_none());
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:crafting_shaped")
        );
        let Tag::List(pattern) = recipe.get("pattern").unwrap() else {
            panic!("pattern is a list");
        };
        let rows: Vec<String> = pattern.iter().filter_map(text).collect();
        assert_eq!(rows, vec!["AB".to_owned(), " A".to_owned()]);
        let Tag::Compound(key) = recipe.get("key").unwrap() else {
            panic!("key is a compound");
        };
        assert_eq!(key.len(), 2);
        assert_eq!(
            text(key.get(&JavaString::from("A")).unwrap()).as_deref(),
            Some("minecraft:oak_planks")
        );
        let Tag::List(multiple) = key.get(&JavaString::from("B")).unwrap() else {
            panic!("multi-item ingredient is a list");
        };
        let multiple: Vec<String> = multiple.iter().filter_map(text).collect();
        assert_eq!(
            multiple,
            vec![
                "minecraft:oak_log".to_owned(),
                "minecraft:birch_log".to_owned()
            ]
        );
        let result = recipe.get("result").unwrap();
        assert_eq!(
            text(result.get("id").unwrap()).as_deref(),
            Some("minecraft:crafting_table")
        );
        assert!(matches!(result.get("count"), Some(Tag::Int(1))));

        // Special recipes encode their serializer id and category (default misc).
        let entry =
            recipe_entry_nbt("repair", &Recipe::Special(Special::RepairItem), None).unwrap();
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:crafting_special_repairitem")
        );
        assert_eq!(
            text(recipe.get("category").unwrap()).as_deref(),
            Some("misc")
        );

        let cooking = Cooking {
            id: "cooked_beef".to_owned(),
            category: "food".to_owned(),
            group: String::new(),
            kind: "minecraft:smelting".to_owned(),
            ingredient: test_ingredient(&["minecraft:beef"]),
            result: ItemStack::new("minecraft:cooked_beef", 1),
            experience: 0.35,
            time: 200,
        };
        let entry = cooking_entry_nbt(&cooking);
        assert_eq!(
            text(entry.get("id_value").unwrap()).as_deref(),
            Some("minecraft:cooked_beef")
        );
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:smelting")
        );
        assert_eq!(
            text(recipe.get("category").unwrap()).as_deref(),
            Some("food")
        );
        assert!(recipe.get("group").is_none());
        assert_eq!(
            text(recipe.get("ingredient").unwrap()).as_deref(),
            Some("minecraft:beef")
        );
        assert!(matches!(
            recipe.get("experience"),
            Some(Tag::Double(bits)) if *bits == f64::from(0.35f32).to_bits()
        ));
        assert!(matches!(recipe.get("cookingtime"), Some(Tag::Int(200))));
        let result = recipe.get("result").unwrap();
        assert_eq!(
            text(result.get("id").unwrap()).as_deref(),
            Some("minecraft:cooked_beef")
        );
        assert!(matches!(result.get("count"), Some(Tag::Int(1))));

        let custom = CustomRecipe {
            id: "mymod:crushing/gravel".to_owned(),
            json: std::sync::Arc::new(serde_json::json!({
                "type": "mymod:crushing",
                "ingredient": "minecraft:cobblestone",
                "result": "minecraft:gravel"
            })),
        };
        let entry = custom_entry_nbt(&custom);
        assert_eq!(
            text(entry.get("id_value").unwrap()).as_deref(),
            Some("mymod:crushing/gravel")
        );
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("mymod:crushing")
        );
        assert_eq!(
            text(recipe.get("ingredient").unwrap()).as_deref(),
            Some("minecraft:cobblestone")
        );
    }

    #[test]
    fn recipe_entries_encode_every_special_serializer_and_transmute_fields() {
        let ing = |items: &[&str]| test_ingredient(items);
        let one = || ing(&["minecraft:stone"]);
        let result = || Template {
            item: Some(std::sync::Arc::from("minecraft:stick")),
            count: 2,
            damage: 0,
            extra: None,
        };
        let cases: Vec<(&str, Special, &str)> = vec![
            (
                "armor_dye",
                Special::ArmorDye,
                "minecraft:crafting_special_armordye",
            ),
            (
                "book_cloning",
                Special::BookCloning {
                    source: one(),
                    material: one(),
                    min: 0,
                    max: 1,
                    result: result(),
                },
                "minecraft:crafting_special_bookcloning",
            ),
            (
                "map_cloning",
                Special::MapCloning,
                "minecraft:crafting_special_mapcloning",
            ),
            (
                "map_extending",
                Special::MapExtending {
                    map: one(),
                    material: one(),
                    result: result(),
                },
                "minecraft:crafting_special_mapextending",
            ),
            (
                "firework_rocket",
                Special::FireworkRocket {
                    shell: one(),
                    fuel: one(),
                    star: one(),
                    result: result(),
                },
                "minecraft:crafting_special_firework_rocket",
            ),
            (
                "firework_star",
                Special::FireworkStar {
                    dye: one(),
                    fuel: one(),
                    trail: one(),
                    twinkle: one(),
                    shapes: Vec::new(),
                    result: result(),
                },
                "minecraft:crafting_special_firework_star",
            ),
            (
                "firework_star_fade",
                Special::FireworkStarFade {
                    dye: one(),
                    target: one(),
                    result: result(),
                },
                "minecraft:crafting_special_firework_star_fade",
            ),
            (
                "tipped_arrow",
                Special::TippedArrow,
                "minecraft:crafting_special_tippedarrow",
            ),
            (
                "banner_duplicate",
                Special::BannerDuplicate {
                    banner: one(),
                    result: "minecraft:white_banner".to_owned(),
                },
                "minecraft:crafting_special_bannerduplicate",
            ),
            (
                "shield_decoration",
                Special::ShieldDecoration {
                    banner: one(),
                    target: one(),
                    result: "minecraft:shield".to_owned(),
                },
                "minecraft:crafting_special_shielddecoration",
            ),
            (
                "repair_item",
                Special::RepairItem,
                "minecraft:crafting_special_repairitem",
            ),
            (
                "decorated_pot",
                Special::DecoratedPot {
                    back: one(),
                    left: one(),
                    right: one(),
                    front: one(),
                    result: result(),
                },
                "minecraft:crafting_decorated_pot",
            ),
            (
                "transmute",
                Special::Transmute {
                    input: ing(&["minecraft:white_shulker_box", "minecraft:shulker_box"]),
                    material: ing(&["minecraft:red_dye"]),
                    min: 1,
                    max: 8,
                    add_count: true,
                    result: Template {
                        item: Some(std::sync::Arc::from("minecraft:shulker_box")),
                        count: 1,
                        damage: 0,
                        extra: None,
                    },
                },
                "minecraft:crafting_transmute",
            ),
            (
                "dye",
                Special::Dye {
                    target: one(),
                    dye: one(),
                    result: result(),
                },
                "minecraft:crafting_dye",
            ),
            (
                "imbue",
                Special::Imbue {
                    source: one(),
                    material: one(),
                    result: result(),
                },
                "minecraft:crafting_imbue",
            ),
        ];
        for (name, special, expected_type) in cases {
            let meta = ("redstone".to_owned(), "grp".to_owned());
            let entry = recipe_entry_nbt(name, &Recipe::Special(special.clone()), Some(&meta))
                .unwrap_or_else(|| panic!("{name} encodes"));
            let expected_id = recipe_id(name);
            assert_eq!(
                text(entry.get("id_value").unwrap()).as_deref(),
                Some(expected_id.as_str()),
                "{name}"
            );
            let recipe = entry.get("recipe").unwrap();
            assert_eq!(
                text(recipe.get("type").unwrap()).as_deref(),
                Some(expected_type),
                "{name}"
            );
            assert_eq!(
                text(recipe.get("category").unwrap()).as_deref(),
                Some("redstone"),
                "{name}"
            );
            let Tag::Compound(fields) = recipe else {
                panic!("{name} recipe is a compound");
            };
            if let Special::Transmute {
                input,
                material,
                result,
                ..
            } = &special
            {
                assert_eq!(fields.len(), 6, "{name} fields: {fields:?}");
                assert_eq!(text(recipe.get("group").unwrap()).as_deref(), Some("grp"));
                let input_tag = ingredient_nbt(input);
                let material_tag = ingredient_nbt(material);
                assert_eq!(recipe.get("input"), Some(&input_tag));
                assert_eq!(recipe.get("material"), Some(&material_tag));
                let result_tag = recipe.get("result").unwrap();
                assert_eq!(
                    text(result_tag.get("id").unwrap()).as_deref(),
                    result.item.as_deref()
                );
                assert!(matches!(result_tag.get("count"), Some(Tag::Int(1))));
                assert!(recipe.get("material_count").is_none());
                assert!(recipe.get("add_material_count_to_result").is_none());
            } else {
                assert_eq!(fields.len(), 2, "{name} fields: {fields:?}");
                assert!(recipe.get("input").is_none(), "{name}");
                assert!(recipe.get("result").is_none(), "{name}");
                assert!(recipe.get("group").is_none(), "{name}");
            }
        }
        // Without meta the category defaults to misc; Transmute omits an empty group.
        let entries = recipe_entry_nbt("map", &Recipe::Special(Special::MapCloning), None).unwrap();
        assert_eq!(
            text(entries.get("recipe").unwrap().get("category").unwrap()).as_deref(),
            Some("misc")
        );
        let transmute = Special::Transmute {
            input: one(),
            material: one(),
            min: 1,
            max: 1,
            add_count: false,
            result: Template {
                item: None,
                count: 1,
                damage: 0,
                extra: None,
            },
        };
        // A transmute keeping the input's item has no result id: the recipe is skipped.
        assert!(recipe_entry_nbt("t", &Recipe::Special(transmute), None).is_none());
        let mut recipes = horizon_client::crafting::Recipes::empty();
        recipes
            .crafting
            .push(("armor_dye".to_owned(), Recipe::Special(Special::ArmorDye)));
        recipes.meta.insert(
            "armor_dye".to_owned(),
            ("equipment".to_owned(), String::new()),
        );
        recipes.crafting.push((
            "map_cloning".to_owned(),
            Recipe::Special(Special::MapCloning),
        ));
        let manager_tag = recipe_manager_nbt(&recipes, &StationRecipes::default());
        let Tag::List(manager) = manager_tag.get("RecipeManager").unwrap() else {
            panic!("RecipeManager is a list");
        };
        assert_eq!(manager.len(), 2);
        let ids: Vec<String> = manager
            .iter()
            .filter_map(|entry| text(entry.get("id_value").unwrap()))
            .collect();
        assert_eq!(
            ids,
            vec![
                "minecraft:armor_dye".to_owned(),
                "minecraft:map_cloning".to_owned()
            ]
        );
        assert_eq!(
            text(manager[0].get("recipe").unwrap().get("category").unwrap()).as_deref(),
            Some("equipment")
        );
        assert_eq!(
            text(manager[1].get("recipe").unwrap().get("category").unwrap()).as_deref(),
            Some("misc")
        );
    }

    #[test]
    fn recipe_entries_encode_shaped_show_notification_stonecutting_and_smithing() {
        use horizon_client::stations::Stonecutting;

        // A shaped recipe with show_notification false emits the explicit
        // Byte(0) field; true/absent omits it (covered by the shaped test above).
        let planks = test_ingredient(&["minecraft:oak_planks"]);
        let quiet = Recipe::Shaped {
            width: 1,
            height: 1,
            cells: vec![Some(planks.clone())],
            result: test_template("minecraft:stick", 1),
            show_notification: false,
        };
        let entry = recipe_entry_nbt("quiet_shaped", &quiet, None).unwrap();
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(recipe.get("show_notification"), Some(&Tag::Byte(0)));

        let stone = || Template {
            item: Some(std::sync::Arc::from("minecraft:stone_slab")),
            count: 2,
            damage: 0,
            extra: Some(Box::new(horizon_client::item_data::StackData {
                custom_name: Some(Tag::String("Slab".into())),
                ..Default::default()
            })),
        };
        let with_group = Stonecutting {
            id: "minecraft:stone_slab_from_stonecutting".to_owned(),
            group: "slabs".to_owned(),
            input: test_ingredient(&["minecraft:stone"]),
            template: stone(),
            result: stone().create(),
        };
        let entry = stonecutting_entry_nbt(&with_group).unwrap();
        assert_eq!(
            text(entry.get("id_value").unwrap()).as_deref(),
            Some("minecraft:stone_slab_from_stonecutting")
        );
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:stonecutting")
        );
        assert_eq!(text(recipe.get("group").unwrap()).as_deref(), Some("slabs"));
        assert_eq!(
            text(recipe.get("ingredient").unwrap()).as_deref(),
            Some("minecraft:stone")
        );
        let result = recipe.get("result").unwrap();
        assert_eq!(
            text(result.get("id").unwrap()).as_deref(),
            Some("minecraft:stone_slab")
        );
        assert_eq!(result.get("count"), Some(&Tag::Int(2)));
        assert!(result.get("components").is_some());
        assert!(recipe.get("category").is_none());
        assert!(recipe.get("show_notification").is_none());
        let Tag::Compound(fields) = recipe else {
            panic!("stonecutting recipe is a compound");
        };
        assert_eq!(fields.len(), 4);
        let no_group = Stonecutting {
            group: String::new(),
            ..with_group
        };
        let entry = stonecutting_entry_nbt(&no_group).unwrap();
        let recipe = entry.get("recipe").unwrap();
        assert!(recipe.get("group").is_none());
        assert_eq!(
            recipe.get("result").unwrap().get("count"),
            Some(&Tag::Int(2))
        );

        // Smithing transform with template and addition, result count and a
        // component (custom_name): everything is emitted.
        let extra = horizon_client::item_data::StackData {
            custom_name: Some(Tag::String("Upgraded".into())),
            ..Default::default()
        };
        let result_template = Template {
            item: Some(std::sync::Arc::from("minecraft:netherite_sword")),
            count: 2,
            damage: 0,
            extra: Some(Box::new(extra)),
        };
        let transform = Smithing::Transform {
            id: "minecraft:netherite_sword_smithing".to_owned(),
            template: test_ingredient(&["minecraft:netherite_upgrade_smithing_template"]),
            base: test_ingredient(&["minecraft:diamond_sword"]),
            addition: test_ingredient(&["minecraft:netherite_ingot"]),
            result: result_template,
        };
        let entry = smithing_entry_nbt(&transform).unwrap();
        assert_eq!(
            text(entry.get("id_value").unwrap()).as_deref(),
            Some("minecraft:netherite_sword_smithing")
        );
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:smithing_transform")
        );
        assert_eq!(
            text(recipe.get("template").unwrap()).as_deref(),
            Some("minecraft:netherite_upgrade_smithing_template")
        );
        assert_eq!(
            text(recipe.get("base").unwrap()).as_deref(),
            Some("minecraft:diamond_sword")
        );
        assert_eq!(
            text(recipe.get("addition").unwrap()).as_deref(),
            Some("minecraft:netherite_ingot")
        );
        let result = recipe.get("result").unwrap();
        assert_eq!(
            text(result.get("id").unwrap()).as_deref(),
            Some("minecraft:netherite_sword")
        );
        assert_eq!(result.get("count"), Some(&Tag::Int(2)));
        assert!(result.get("components").is_some());

        // Absent/empty template and addition are omitted; base and result stay.
        let minimal = Smithing::Transform {
            id: "minecraft:combine".to_owned(),
            template: Ingredient::of(Vec::new()),
            base: test_ingredient(&["minecraft:diamond_axe"]),
            addition: Ingredient::of(Vec::new()),
            result: test_template("minecraft:diamond_axe", 3),
        };
        let entry = smithing_entry_nbt(&minimal).unwrap();
        let recipe = entry.get("recipe").unwrap();
        assert!(recipe.get("template").is_none());
        assert!(recipe.get("addition").is_none());
        assert_eq!(
            text(recipe.get("base").unwrap()).as_deref(),
            Some("minecraft:diamond_axe")
        );
        assert_eq!(
            recipe.get("result").unwrap().get("count"),
            Some(&Tag::Int(3))
        );
        let Tag::Compound(fields) = recipe else {
            panic!("smithing transform is a compound");
        };
        assert_eq!(fields.len(), 3);
        // Only the addition absent leaves the template present.
        let template_only = Smithing::Transform {
            id: "minecraft:template_only".to_owned(),
            template: test_ingredient(&["minecraft:template"]),
            base: test_ingredient(&["minecraft:stone"]),
            addition: Ingredient::of(Vec::new()),
            result: test_template("minecraft:stone", 1),
        };
        let recipe = smithing_entry_nbt(&template_only).unwrap();
        let recipe = recipe.get("recipe").unwrap();
        assert!(recipe.get("template").is_some());
        assert!(recipe.get("addition").is_none());

        let trim = Smithing::Trim {
            id: "minecraft:raiser_armor_trim_smithing".to_owned(),
            template: test_ingredient(&["minecraft:raiser_armor_trim_smithing_template"]),
            base: test_ingredient(&["minecraft:diamond_helmet"]),
            addition: test_ingredient(&["minecraft:gold_ingot"]),
            pattern: "minecraft:raiser".to_owned(),
        };
        let entry = smithing_entry_nbt(&trim).unwrap();
        assert_eq!(
            text(entry.get("id_value").unwrap()).as_deref(),
            Some("minecraft:raiser_armor_trim_smithing")
        );
        let recipe = entry.get("recipe").unwrap();
        assert_eq!(
            text(recipe.get("type").unwrap()).as_deref(),
            Some("minecraft:smithing_trim")
        );
        assert_eq!(
            text(recipe.get("template").unwrap()).as_deref(),
            Some("minecraft:raiser_armor_trim_smithing_template")
        );
        assert_eq!(
            text(recipe.get("base").unwrap()).as_deref(),
            Some("minecraft:diamond_helmet")
        );
        assert_eq!(
            text(recipe.get("addition").unwrap()).as_deref(),
            Some("minecraft:gold_ingot")
        );
        assert_eq!(
            text(recipe.get("pattern").unwrap()).as_deref(),
            Some("minecraft:raiser")
        );
        assert!(recipe.get("result").is_none());
        let Tag::Compound(fields) = recipe else {
            panic!("smithing trim is a compound");
        };
        assert_eq!(fields.len(), 5);
    }

    #[test]
    fn recipe_manager_sorts_all_recipe_types_by_registration_key() {
        let mut recipes = horizon_client::crafting::Recipes::empty();
        recipes.crafting.push((
            "b_craft".to_owned(),
            Recipe::Shapeless {
                ingredients: vec![test_ingredient(&["minecraft:oak_planks"])],
                result: test_template("minecraft:stick", 1),
            },
        ));
        recipes
            .crafting
            .push(("same".to_owned(), Recipe::Special(Special::MapCloning)));
        recipes.cooking.push(Cooking {
            id: "a_smelt".to_owned(),
            category: "misc".to_owned(),
            group: String::new(),
            kind: "minecraft:smelting".to_owned(),
            ingredient: test_ingredient(&["minecraft:stone"]),
            result: ItemStack::new("minecraft:stone", 1),
            experience: 0.1,
            time: 200,
        });
        recipes.custom.insert(
            "mymod:crushing".to_owned(),
            vec![
                CustomRecipe {
                    id: "pack:z_custom".to_owned(),
                    json: std::sync::Arc::new(serde_json::json!({"type": "mymod:crushing"})),
                },
                CustomRecipe {
                    id: "pack:same".to_owned(),
                    json: std::sync::Arc::new(serde_json::json!({"type": "mymod:crushing"})),
                },
            ],
        );
        let mut stations = StationRecipes::default();
        stations
            .stonecutting
            .push(horizon_client::stations::Stonecutting {
                id: "pack:m_cut".to_owned(),
                group: String::new(),
                input: test_ingredient(&["minecraft:stone"]),
                template: test_template("minecraft:stone_bricks", 1),
                result: ItemStack::new("minecraft:stone_bricks", 1),
            });
        stations.smithing.push(Smithing::Transform {
            id: "other:a_smith".to_owned(),
            template: Ingredient::of(Vec::new()),
            base: test_ingredient(&["minecraft:stone"]),
            addition: Ingredient::of(Vec::new()),
            result: test_template("minecraft:stone", 1),
        });
        let manager_tag = recipe_manager_nbt(&recipes, &stations);
        let Tag::List(manager) = manager_tag.get("RecipeManager").unwrap() else {
            panic!("RecipeManager is a list");
        };
        let ids: Vec<String> = manager
            .iter()
            .map(|entry| text(entry.get("id_value").unwrap()).unwrap())
            .collect();
        assert_eq!(
            ids,
            vec![
                "minecraft:a_smelt".to_owned(),
                "other:a_smith".to_owned(),
                "minecraft:b_craft".to_owned(),
                "pack:m_cut".to_owned(),
                "minecraft:same".to_owned(),
                "pack:same".to_owned(),
                "pack:z_custom".to_owned(),
            ]
        );
    }

    #[test]
    fn hud_logger_requests_match_upper_and_lower_case_keys() {
        let enabled = vec!["tps".to_owned(), "mob_caps".to_owned()];
        let upper = Tag::compound([("TPS", Tag::Byte(1)), ("MOB_CAPS", Tag::Byte(1))]);
        let names = logger_request_names(&upper, &enabled);
        assert!(names.contains("tps"));
        assert!(names.contains("mob_caps"));
        let lower = Tag::compound([("tps", Tag::Byte(0)), ("mob_caps", Tag::Byte(1))]);
        let names = logger_request_names(&lower, &enabled);
        assert!(!names.contains("tps"));
        assert!(names.contains("mob_caps"));
        let mixed = Tag::compound([("Tps", Tag::Int(1)), ("mob_Caps", Tag::Short(0))]);
        let names = logger_request_names(&mixed, &["tps".to_owned()]);
        assert!(names.contains("tps"));
        assert!(!names.contains("mob_caps"));
        assert!(logger_request_names(&Tag::Int(1), &enabled).is_empty());
        // Loggers disabled in the config are not selected even when asked for.
        let disabled = logger_request_names(&upper, &["tps".to_owned()]);
        assert!(disabled.contains("tps"));
        assert!(!disabled.contains("mob_caps"));
    }

    #[test]
    fn servux_nbt_round_trips_into_world_nbt() {
        let tag = remote_nbt::Tag::compound([
            ("name", remote_nbt::Tag::string("x")),
            ("Health", remote_nbt::Tag::float(12.5)),
            (
                "nested",
                remote_nbt::Tag::compound([("n", remote_nbt::Tag::int(7))]),
            ),
        ]);
        let world = servux_nbt_to_world(&tag).unwrap();
        assert_eq!(text(world.get("name").unwrap()).as_deref(), Some("x"));
        assert_eq!(world.get("Health"), Some(&Tag::Float(12.5f32.to_bits())));
        let Tag::Compound(nested) = world.get("nested").unwrap() else {
            panic!("nested is a compound");
        };
        assert!(matches!(
            nested.get(&JavaString::from("n")),
            Some(Tag::Int(7))
        ));
    }

    #[test]
    fn allay_gathering_fix_bypasses_mob_griefing_only_when_enabled() {
        assert!(allay_gathering_allowed(true, false));
        assert!(allay_gathering_allowed(true, true));
        assert!(allay_gathering_allowed(false, true));
        assert!(!allay_gathering_allowed(false, false));
    }

    #[test]
    fn nbt_query_allowed_level_uses_override_level_only_when_enabled() {
        assert!(!nbt_query_allowed_level(1, false, 0));
        assert!(nbt_query_allowed_level(2, false, 0));
        assert!(nbt_query_allowed_level(4, false, 4));
        assert!(!nbt_query_allowed_level(2, true, 3));
        assert!(nbt_query_allowed_level(3, true, 3));
        assert!(nbt_query_allowed_level(0, true, 0));
    }

    #[test]
    fn entity_data_toggle_gates_allay_fix_and_nbt_query_overrides() {
        let mut config = Config::default();
        assert!(config.entity_data.fix_allay_gathering);
        assert!(fix_allay_gathering_enabled_for(&config));
        config.toggles.entity_data = false;
        assert!(!fix_allay_gathering_enabled_for(&config));
        config.toggles.entity_data = true;
        config.entity_data.fix_allay_gathering = false;
        assert!(!fix_allay_gathering_enabled_for(&config));

        let mut config = Config::default();
        config.entity_data.nbt_query_override = true;
        config.entity_data.nbt_query_permission_level = 1;
        config.toggles.entity_data = true;
        assert!(nbt_query_override_enabled_for(&config));
        assert!(nbt_query_permission_override_for(&config, 1));
        assert!(!nbt_query_permission_override_for(&config, 0));
        assert!(nbt_query_allowed_for(&config, 1));
        assert!(!nbt_query_allowed_for(&config, 0));

        // Turning the entity_data provider off disables the override and falls
        // back to vanilla's level-2 NBT query permission.
        config.toggles.entity_data = false;
        assert!(!nbt_query_override_enabled_for(&config));
        assert!(!nbt_query_permission_override_for(&config, 4));
        assert!(!nbt_query_allowed_for(&config, 1));
        assert!(nbt_query_allowed_for(&config, 2));
        assert!(nbt_query_allowed_for(&config, 4));

        // Provider on but the override off also leaves vanilla's level-2 check.
        config.toggles.entity_data = true;
        config.entity_data.nbt_query_override = false;
        config.entity_data.nbt_query_permission_level = 0;
        assert!(!nbt_query_override_enabled_for(&config));
        assert!(!nbt_query_permission_override_for(&config, 4));
        assert!(!nbt_query_allowed_for(&config, 1));
        assert!(nbt_query_allowed_for(&config, 2));
    }

    #[test]
    fn tweaks_metadata_names_the_channel_tweaks_data() {
        let config = Config::default();
        let sx = test_servux(config, PathBuf::from("servux.json"));
        let bytes = sx.tweaks_metadata();
        let mut reader = horizon_protocol::buf::Reader::new(&bytes);
        let tag = reader.nbt().ok().unwrap();
        assert_eq!(
            text(tag.get("name").unwrap()).as_deref(),
            Some("tweaks_data")
        );
        assert_eq!(
            text(tag.get("id").unwrap()).as_deref(),
            Some(CHANNEL_TWEAKS)
        );
        assert_eq!(
            tag.get("version"),
            Some(&Tag::Int(entity_data::PROTOCOL_VERSION))
        );

        let mut config = Config::default();
        config.tweaks_data.stackable_shulkers = true;
        config.tweaks_data.stackable_shulkers_count = 32;
        let sx = test_servux(config, PathBuf::from("servux.json"));
        let bytes = sx.tweaks_metadata();
        let mut reader = horizon_protocol::buf::Reader::new(&bytes);
        let tag = reader.nbt().ok().unwrap();
        assert_eq!(
            text(tag.get("name").unwrap()).as_deref(),
            Some("tweaks_data")
        );
        assert_eq!(
            text(tag.get("id").unwrap()).as_deref(),
            Some(CHANNEL_TWEAKS)
        );
        assert!(matches!(tag.get("stackingShulkers"), Some(Tag::Byte(1))));
        assert!(matches!(tag.get("stackingShulkersMax"), Some(Tag::Int(32))));
    }

    #[test]
    fn debug_recipient_conns_filters_by_placement_dimension_permission_and_registration() {
        let debug: HashSet<u128> = [1, 2, 3].into_iter().collect();
        let guests = [
            (10u32, 1u128, true, "minecraft:overworld", 2u8),
            (11, 2, false, "minecraft:overworld", 2),
            (12, 3, true, "minecraft:the_nether", 2),
            (13, 1, true, "minecraft:overworld", 1),
            (14, 99, true, "minecraft:overworld", 4),
            (15, 2, true, "minecraft:overworld", 2),
        ];
        assert_eq!(
            debug_recipient_conns(&debug, 2, "minecraft:overworld", guests.iter().copied()),
            vec![10, 15]
        );
        assert_eq!(
            debug_recipient_conns(&debug, 1, "minecraft:overworld", guests.iter().copied()),
            vec![10, 13, 15]
        );
        assert_eq!(
            debug_recipient_conns(&debug, 0, "minecraft:the_nether", guests.iter().copied()),
            vec![12]
        );
        assert_eq!(
            debug_recipient_conns(
                &HashSet::new(),
                0,
                "minecraft:overworld",
                guests.iter().copied()
            ),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn debug_structure_events_dedupe_by_dimension_id_and_start_chunk() {
        let start = RawStructureStart {
            id: "minecraft:village_plains".to_owned(),
            chunk: [3, 4],
            main_bb: [0, 64, 0, 10, 70, 10],
            pieces: vec![[0, 64, 0, 5, 70, 5]],
        };
        let mut sent = HashSet::new();
        let first = debug_structure_events(
            &mut sent,
            "minecraft:overworld",
            std::slice::from_ref(&start),
        );
        assert_eq!(first.len(), 1);
        assert!(!first[0].is_empty());
        assert!(
            debug_structure_events(
                &mut sent,
                "minecraft:overworld",
                std::slice::from_ref(&start)
            )
            .is_empty()
        );
        let other_dimension = debug_structure_events(
            &mut sent,
            "minecraft:the_nether",
            std::slice::from_ref(&start),
        );
        assert_eq!(other_dimension.len(), 1);
        let moved = RawStructureStart {
            chunk: [5, 4],
            ..start.clone()
        };
        assert_eq!(
            debug_structure_events(&mut sent, "minecraft:overworld", &[moved]).len(),
            1
        );
        assert_eq!(sent.len(), 3);
        assert!(sent.contains(&(
            "minecraft:overworld".to_owned(),
            "minecraft:village_plains".to_owned(),
            3,
            4,
        )));
        // A duplicate start in the same scan is sent once.
        let mut fresh = HashSet::new();
        let twice =
            debug_structure_events(&mut fresh, "minecraft:overworld", &[start.clone(), start]);
        assert_eq!(twice.len(), 1);
    }

    #[test]
    fn debug_subscriber_registration_tracks_structures_and_relay_gate() {
        let mut config = Config::default();
        config.toggles.debug_data = true;
        let mut sx = test_servux(config, PathBuf::from("servux.json"));
        let uuid = 0x1234_u128;
        horizon_client::lan::set_debug_relay_active(false);

        // Metadata confirm stores the client's NBT and registers it as a subscriber.
        let nbt = encode_nbt(&Tag::compound([("name", string("debug_data"))]));
        sx.confirm_debug_metadata(uuid, &nbt);
        assert!(sx.debug.contains(&uuid));
        assert!(sx.debug_nbt.contains_key(&uuid));
        assert!(sx.debug_sent_structures.contains_key(&uuid));
        assert!(horizon_client::lan::debug_relay_active());

        sx.remove_debug_subscriber(uuid);
        assert!(!sx.debug.contains(&uuid));
        assert!(!sx.debug_nbt.contains_key(&uuid));
        assert!(!sx.debug_sent_structures.contains_key(&uuid));
        assert!(!horizon_client::lan::debug_relay_active());

        // A registered subscriber with the provider off keeps the relay gate off.
        sx.add_debug_subscriber(uuid);
        sx.config.toggles.debug_data = false;
        sx.update_debug_relay_active();
        assert!(!horizon_client::lan::debug_relay_active());
        sx.config.toggles.debug_data = true;
        sx.update_debug_relay_active();
        assert!(horizon_client::lan::debug_relay_active());
        sx.debug.clear();
        sx.debug_sent_structures.clear();
        sx.debug_services.clear();
        sx.debug_nbt.clear();
        sx.update_debug_relay_active();
        assert!(!horizon_client::lan::debug_relay_active());
    }
}
