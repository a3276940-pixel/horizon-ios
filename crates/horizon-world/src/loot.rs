//! Loot tables: `LootTable.fill` for chest-style loot tables (pools,
//! weighted entries, nested tables, item modifiers and conditions, the
//! stack splitter and the slot shuffle) and `LootTable.getRandomItems` for
//! entity loot (the victim, its killer, the damage source and the last
//! player to hurt it), with vanilla's random draw order.
//!
//! Items keep their id, count, damage, enchantments and potion. Exploration
//! maps are kept as found (structure search is not run); conditions that
//! need an entity, tool or damage source fail when the context has none, as
//! they do for containers.
use crate::{lazy_json::LazyJson, nbt::Tag};
use horizon_core::random::{LegacyRandom, RandomSource};
use serde_json::{Map, Value, json};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs, io,
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex, Weak},
};

/// Raw files a world's data packs add over the game's own data, by
/// `<kind>/<ns>:<path>` (a `recipe/minecraft:stick` key names the file
/// `data/minecraft/recipe/stick.json`), each id's files in pack order.
/// `datapack::DataStore.files` is the source; the content tables merge these
/// over what they read from the resource root, the way
/// `SimpleJsonResourceReloadListener` and `TagLoader` layer a pack stack.
#[derive(Clone, Copy, Default)]
pub struct PackOverlay<'a> {
    pub files: &'a [(String, Vec<Vec<u8>>)],
}
impl PackOverlay<'static> {
    /// No packs: the tables are the resource root's alone.
    pub const NONE: Self = Self { files: &[] };
}
impl PackOverlay<'_> {
    /// The overlay's files under `<kind>/`, with the prefix stripped.
    pub fn kind(&self, kind: &str) -> impl Iterator<Item = (&str, &Vec<Vec<u8>>)> {
        let prefix = format!("{kind}/");
        self.files
            .iter()
            .filter_map(move |(key, files)| Some((key.strip_prefix(&prefix)?, files)))
    }
    /// The overlay's tag files of one registry, over every namespace: the
    /// keys are `tags/<ns>:<registry>/<path>`, and the yielded id is the
    /// tag id `<ns>:<path>` the game's own tags are keyed by
    /// (`TagLoader`'s ids).
    pub fn tag_kind(&self, registry: &str) -> impl Iterator<Item = (String, &Vec<Vec<u8>>)> {
        let prefix = format!("{registry}/");
        self.files.iter().filter_map(move |(key, files)| {
            let rest = key.strip_prefix("tags/")?;
            let (ns, path) = rest.split_once(':')?;
            let path = path.strip_prefix(&prefix)?;
            Some((format!("{ns}:{path}"), files))
        })
    }
    /// The last pack's file for an id, which is the one
    /// `ResourceManager.listMatchingResources` hands out.
    pub fn top(files: &[Vec<u8>]) -> &[u8] {
        files.last().map(Vec::as_slice).unwrap_or_default()
    }
}

/// A loot function of a mod's own kind: the entry named a `type` in a
/// namespace outside `minecraft:`, and the roll kept it for this call.
/// The kind, the JSON, the context and the stack to change are here.
/// API 133.
#[inline(never)]
pub fn native_loot_function(
    kind: &str,
    data: &Value,
    ctx: &NativeLootContext<'_>,
    stack: &mut LootStack,
) {
    crate::native_load_hooks::loot_function(kind, data, ctx, stack);
}

/// A loot condition of a mod's own kind: the entry named a `type` in a
/// namespace outside `minecraft:`. The kind, the JSON, the context and
/// whether it holds are here (`holds` starts `false`; a mod that claims
/// the kind sets it). API 133.
#[inline(never)]
pub fn native_loot_condition(
    kind: &str,
    data: &Value,
    ctx: &NativeLootContext<'_>,
    holds: &mut bool,
) {
    crate::native_load_hooks::loot_condition(kind, data, ctx, holds);
}

/// The tool a loot context names: its item id and enchantments.
pub struct NativeLootTool {
    pub item: String,
    pub enchantments: Vec<(String, i32)>,
}

/// What a mod's own loot kinds see of the roll: the entity, the damage,
/// the player who killed it, the tool, the block, the luck, the biome,
/// where the roll happens, and a seed from the roll's random. The tool and
/// block are filled by the items engine (block drops, entity drops,
/// loot_table, interact_loot); the entity, damage and player by the main
/// loot engine; each is None in the other. A table without a mod's kinds
/// draws nothing and stays bit-for-bit the same.
pub struct NativeLootContext<'a> {
    /// The entity the table names (`this`), if any.
    pub entity: Option<&'a LootEntity>,
    /// The damage that killed it, if any.
    pub damage: Option<&'a LootDamage>,
    /// The player whose kill dropped the table (`LootEntity`), if any.
    pub player: Option<&'a LootEntity>,
    /// The tool used, if any. The items engine fills it (all of its
    /// tables: block drops, entity drops, loot_table, interact_loot);
    /// the main loot engine has no tool in its context.
    pub tool: Option<NativeLootTool>,
    /// The block a block-drop table breaks, if any. The items engine
    /// fills it; the main loot engine has no block in its context.
    pub block: Option<&'a str>,
    /// `LootContext.getLuck`.
    pub luck: f32,
    /// The biome the roll is in, if any.
    pub biome: Option<&'a str>,
    /// A seed from the roll's random, for a mod's own draws. Drawn only
    /// when a mod's kind is in the table.
    pub seed: i64,
    /// Where the roll happens: the origin, the block entity and the level,
    /// when the game rolled the table at a place (a broken block's drops,
    /// a mob's death loot); None for the other rolls. Either engine fills it.
    /// API 156.
    pub place: Option<Rc<NativeLootPlace>>,
}

/// Where a loot roll happens, as a mod's own loot kinds see it:
/// `LootContextParams.ORIGIN`, `LootContextParams.BLOCK_ENTITY`, and what
/// vanilla's own conditions read of `LootContext.getLevel` (`TimeCheck`:
/// the time; `WeatherCheck`: the rain and the thunder). The game sets it
/// around a roll with [`with_native_loot_place`]. API 156.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativeLootPlace {
    /// `ORIGIN`: a broken block's centre, a dead mob's position.
    pub origin: Option<[f64; 3]>,
    /// `BLOCK_ENTITY`: the broken block's entity as it was before the
    /// break, saved with its id and position (`saveWithFullMetadata`); a
    /// mod's block entity carries its own data and its `Items`.
    pub block_entity: Option<Tag>,
    /// The level the roll is in.
    pub level: Option<NativeLootLevel>,
}

/// Resolves a `StorageValue` number from the roll's level: `(storage id, NBT
/// path, level) -> (floatValue, intValue)`, None when missing or not one
/// numeric tag.
pub type LootStorageLookup = fn(&str, &str, &NativeLootLevel) -> Option<(f32, i32)>;

/// The level a loot roll is in, as a mod's own loot kinds see it.
#[derive(Clone, Debug, Default)]
pub struct NativeLootLevel {
    /// The dimension's id (`minecraft:overworld`).
    pub dimension: String,
    /// `Level.getGameTime`.
    pub game_time: i64,
    /// `Level.getDayTime`: it counts on from day to day, so the time of
    /// day is `day_time % 24000` (night from 13000 to 23000).
    pub day_time: i64,
    /// `Level.isRaining`.
    pub raining: bool,
    /// `Level.isThundering`.
    pub thundering: bool,
    /// `Scoreboard.getObjectiveNames`: every objective name on the board.
    pub objectives: Vec<String>,
    /// `Scoreboard.playerScores`: `(holder, objective, value)` entries present.
    pub scores: Vec<(String, String, i32)>,
    /// `MinecraftServer.getCommandStorage`: `(storage id, data)` contents.
    pub command_storage: Vec<(String, Tag)>,
    /// Reads a `StorageValue` path; the client sets it because NBT path
    /// parsing lives above this crate (`data_cmd::loot_storage_number`).
    pub storage_lookup: Option<LootStorageLookup>,
}
impl PartialEq for NativeLootLevel {
    fn eq(&self, other: &Self) -> bool {
        self.dimension == other.dimension
            && self.game_time == other.game_time
            && self.day_time == other.day_time
            && self.raining == other.raining
            && self.thundering == other.thundering
            && self.objectives == other.objectives
            && self.scores == other.scores
            && self.command_storage == other.command_storage
            && self.storage_lookup.is_some() == other.storage_lookup.is_some()
    }
}

thread_local! {
    static NATIVE_LOOT_PLACE: RefCell<Option<Rc<NativeLootPlace>>> = const { RefCell::new(None) };
}

/// Runs `roll` with `place` as where its loot rolls happen: every
/// [`NativeLootContext`] made inside it, by either engine, carries it. The
/// place before is back when `roll` returns, so these nest.
/// API 156.
pub fn with_native_loot_place<T>(place: NativeLootPlace, roll: impl FnOnce() -> T) -> T {
    struct Restore(Option<Rc<NativeLootPlace>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0.take();
            NATIVE_LOOT_PLACE.with(|p| *p.borrow_mut() = before);
        }
    }
    let _restore = Restore(NATIVE_LOOT_PLACE.with(|p| p.replace(Some(Rc::new(place)))));
    roll()
}

/// The place [`with_native_loot_place`] set for the rolls now running, if any.
pub fn current_native_loot_place() -> Option<Rc<NativeLootPlace>> {
    NATIVE_LOOT_PLACE.with(|p| p.borrow().clone())
}

/// One generated item stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LootStack {
    pub item: String,
    pub count: i32,
    pub damage: i32,
    pub enchantments: Vec<(String, i32)>,
    pub potion: Option<String>,
    /// Set by exploration_map (the map_id component of a found map).
    pub map: bool,
    /// The search an exploration_map function asked for, left to the game
    /// (it needs the level's structures and maps).
    pub exploration: Option<Box<ExplorationMap>>,
    /// Set by set_ominous_bottle_amplifier.
    pub ominous_amplifier: Option<i32>,
    /// Added by set_stew_effect (the `suspicious_stew_effects` component):
    /// (effect id, duration in ticks).
    pub stew_effects: Vec<(String, i32)>,
    /// Set by set_name: (`custom_name` or `item_name`, the text component).
    pub names: Vec<(String, Value)>,
    /// Set by set_components: (component id, its JSON value; null removes
    /// it), a later patch of the same id replacing an earlier one.
    pub components: Vec<(String, Value)>,
}
/// `ExplorationMapFunction`'s settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorationMap {
    /// A structure tag, without `#`.
    pub destination: String,
    pub decoration: String,
    pub zoom: u8,
    pub search_radius: i32,
    pub skip_existing_chunks: bool,
}
impl ExplorationMap {
    /// The function's fields with their codec defaults (`DEFAULT_DESTINATION`
    /// on_treasure_maps, `DEFAULT_DECORATION` mansion, zoom 2, radius 50,
    /// skipping known structures).
    pub fn from_json(f: &Value) -> Self {
        Self {
            destination: f["destination"]
                .as_str()
                .unwrap_or("#minecraft:on_treasure_maps")
                .trim_start_matches('#')
                .to_owned(),
            decoration: f["decoration"]
                .as_str()
                .unwrap_or("minecraft:mansion")
                .to_owned(),
            zoom: f["zoom"].as_u64().unwrap_or(2) as u8,
            search_radius: f["search_radius"].as_i64().unwrap_or(50) as i32,
            skip_existing_chunks: f["skip_existing_chunks"].as_bool().unwrap_or(true),
        }
    }
}
impl LootStack {
    fn new(item: &str) -> Self {
        Self {
            item: item.to_owned(),
            count: 1,
            damage: 0,
            enchantments: Vec::new(),
            potion: None,
            map: false,
            exploration: None,
            ominous_amplifier: None,
            stew_effects: Vec::new(),
            names: Vec::new(),
            components: Vec::new(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.count <= 0 || self.item == "minecraft:air"
    }
    /// `ItemStack.getCount`: 0 for an empty stack.
    pub fn get_count(&self) -> i32 {
        if self.is_empty() { 0 } else { self.count }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct ItemFacts {
    max_stack: i32,
    max_damage: i32,
    enchantable: Option<i32>,
}
#[derive(Debug)]
struct Enchantment {
    name: String,
    supported: Value,
    primary: Option<Value>,
    exclusive: Value,
    max_level: i32,
    weight: i32,
    min_cost: (i32, i32),
    max_cost: (i32, i32),
    /// `slots`: the equipment slot groups the enchantment works in.
    slots: Vec<String>,
    /// `effects` (equipment_drops and others).
    effects: Value,
}
impl Enchantment {
    fn min_cost(&self, level: i32) -> i32 {
        self.min_cost.0 + self.min_cost.1 * (level - 1)
    }
    fn max_cost(&self, level: i32) -> i32 {
        self.max_cost.0 + self.max_cost.1 * (level - 1)
    }
}

/// Loot tables, items, enchantments and the tags they reference.
pub struct LootData {
    tables: Arc<LootTables>,
    modifiers: HashMap<String, Value>,
    predicates: HashMap<String, Value>,
    items: HashMap<String, ItemFacts>,
    /// Enchantments in registry (identifier) order.
    enchantments: Vec<Enchantment>,
    /// Raw tag files by (registry, tag id).
    tags: HashMap<(String, String), Vec<Value>>,
    /// Smelting recipes in recipe id order: (ingredient, result, result count).
    smelting: Vec<(Value, String, i32)>,
    /// Each item's prototype `minecraft:attribute_modifiers` list.
    item_attribute_modifiers: HashMap<String, Value>,
}

/// An entity a loot context names (`this`, `attacker`, `direct_attacker`,
/// `attacking_player`): the facts entity predicates read.
#[derive(Clone, Debug, Default)]
pub struct LootEntity {
    /// Entity type id (`minecraft:zombie`).
    pub kind: String,
    /// A `LivingEntity` (has equipment and enchantment levels).
    pub living: bool,
    /// `Entity.isOnFire` (fire-immune entities never are).
    pub on_fire: bool,
    pub baby: bool,
    /// The entity it rides (`getVehicle`).
    pub vehicle: Option<Box<LootEntity>>,
    /// `AbstractCubeMob.getSize`.
    pub cube_size: Option<i32>,
    /// A sheep's colour name and whether it is sheared.
    pub sheep: Option<(String, bool)>,
    /// A raider: whether it is a captain (wears the ominous banner).
    pub captain: Option<bool>,
    /// A frog's variant id (`minecraft:warm`).
    pub frog_variant: Option<String>,
    /// A chicken's variant id (`minecraft:warm`).
    pub chicken_variant: Option<String>,
    /// A charged creeper (`Creeper.isPowered`).
    pub powered: bool,
    /// Worn and held items by `EquipmentSlot` name (mainhand, offhand,
    /// feet, legs, chest, head, body, saddle).
    pub equipment: Vec<(String, LootStack)>,
    /// `Nameable.getCustomName` as a text component JSON (copy_name).
    pub custom_name: Option<Value>,
    /// A player's `GameProfile` as a `minecraft:profile` component JSON
    /// (fill_player_head).
    pub profile: Option<Value>,
    /// `NbtPredicate.getEntityTagToCompare` as JSON (copy_custom_data).
    pub nbt: Option<Value>,
    /// `Entity.getScoreboardName` (a player's name or its UUID string), for
    /// `EntityHasScoreCondition` and `ScoreboardValue`.
    pub score_holder: Option<String>,
}
impl LootEntity {
    pub fn new(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            living: true,
            ..Self::default()
        }
    }
    pub fn item(&self, slot: &str) -> Option<&LootStack> {
        self.equipment
            .iter()
            .find(|(s, i)| s == slot && !i.is_empty())
            .map(|(_, i)| i)
    }
}
/// A `DamageSource`: its damage type and the entities behind it.
#[derive(Clone, Debug, Default)]
pub struct LootDamage {
    /// Damage type id (`minecraft:player_attack`).
    pub kind: String,
    /// `getEntity`: the attacker (the shooter of a projectile).
    pub source: Option<LootEntity>,
    /// `getDirectEntity`: the projectile, or the attacker itself.
    pub direct: Option<LootEntity>,
}
/// The parameters of `LivingEntity.dropFromLootTable`.
#[derive(Clone, Debug, Default)]
pub struct EntityLootParams {
    pub this: LootEntity,
    pub damage: Option<LootDamage>,
    /// `LAST_DAMAGE_PLAYER`: set when a player killed the entity.
    pub player: Option<LootEntity>,
    /// The killing player's luck.
    pub luck: f32,
}
/// `EquipmentSlot.VALUES` order.
pub const EQUIPMENT_SLOTS: [&str; 8] = [
    "mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle",
];
/// `EquipmentSlotGroup.test`.
fn slot_in_group(slot: &str, group: &str) -> bool {
    match group {
        "any" => true,
        "hand" => slot == "mainhand" || slot == "offhand",
        "armor" => matches!(slot, "feet" | "legs" | "chest" | "head" | "body"),
        _ => slot == group,
    }
}
/// The item a recipe's `result` names. `ItemStackTemplate.CODEC` and `TransmuteResult.CODEC`
/// read a stack's fields (`id`, `count`, `components`) or, as their alternative, a bare item id
/// (`Item.CODEC`): `"result": {"id": "mod:item"}` and `"result": "mod:item"` are the same item.
/// None for a stack without an `id` and for anything else, such as the `item` key of older
/// versions.
pub fn recipe_result_id(result: &Value) -> Option<&str> {
    match result {
        Value::String(id) => Some(id),
        Value::Object(fields) => fields.get("id")?.as_str(),
        _ => None,
    }
}
/// `LevelBasedValue.calculate`.
pub fn level_value(v: &Value, level: i32) -> f32 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.) as f32,
        Value::Object(_) => match v["type"].as_str().unwrap_or("") {
            "minecraft:linear" => {
                level_value(&v["base"], level)
                    + level_value(&v["per_level_above_first"], level) * (level - 1) as f32
            }
            "minecraft:constant" => level_value(&v["value"], level),
            "minecraft:clamped" => {
                let value = level_value(&v["value"], level);
                let min = v["min"].as_f64().unwrap_or(0.) as f32;
                let max = v["max"].as_f64().unwrap_or(0.) as f32;
                value.clamp(min, max)
            }
            "minecraft:fraction" => {
                level_value(&v["numerator"], level) / level_value(&v["denominator"], level)
            }
            "minecraft:levels_squared" => {
                (level * level) as f32 + v["added"].as_f64().unwrap_or(0.) as f32
            }
            "minecraft:lookup" => {
                let values = v["values"].as_array().map_or(&[][..], Vec::as_slice);
                match values.get((level - 1).max(0) as usize) {
                    Some(x) if level >= 1 => x.as_f64().unwrap_or(0.) as f32,
                    _ => level_value(&v["fallback"], level),
                }
            }
            _ => 0.,
        },
        _ => 0.,
    }
}
/// `MinMaxBounds.Ints.matches` (a number or `{min, max}`).
fn int_bounds(v: &Value, value: i32) -> bool {
    match v {
        Value::Null => true,
        Value::Number(n) => n.as_i64() == Some(i64::from(value)),
        Value::Object(o) => {
            o.get("min")
                .and_then(Value::as_i64)
                .is_none_or(|m| i64::from(value) >= m)
                && o.get("max")
                    .and_then(Value::as_i64)
                    .is_none_or(|m| i64::from(value) <= m)
        }
        _ => false,
    }
}

/// A JSON number read by an int codec (`Number.intValue`): `3.0`, which
/// 1.21.1 mods write for rolls and counts, is 3.
fn int_value(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

/// `ListOperation.apply`: a list operation object (`mode`, `offset`, `size`)
/// over `old`, given the replacement `new` list. `replace_all` is the
/// fallback when the mode is absent. A result over `max` leaves `old` as it
/// was, as `ListOperation`'s bounded codecs do.
fn apply_list_operation_bounded<T: Clone>(f: &Value, old: &[T], new: Vec<T>, max: usize) -> Vec<T> {
    let offset = f.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
    match f
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("replace_all")
    {
        "append" => {
            if old.len().saturating_add(new.len()) > max {
                return old.to_vec();
            }
            let mut out = old.to_vec();
            out.extend(new);
            out
        }
        "insert" => {
            if offset > old.len() || old.len().saturating_add(new.len()) > max {
                return old.to_vec();
            }
            let mut out = old[..offset].to_vec();
            out.extend(new);
            out.extend_from_slice(&old[offset..]);
            out
        }
        "replace_section" => {
            if offset > old.len() {
                return old.to_vec();
            }
            let size = f.get("size").and_then(Value::as_u64).map(|s| s as usize);
            let end = offset.saturating_add(size.unwrap_or(new.len()));
            let mut out = old[..offset].to_vec();
            out.extend(new);
            if end < old.len() {
                out.extend_from_slice(&old[end..]);
            }
            if out.len() > max { old.to_vec() } else { out }
        }
        _ => new,
    }
}
/// [`apply_list_operation_bounded`] without a page limit (`UNLIMITED_CODEC`).
pub fn apply_list_operation<T: Clone>(f: &Value, old: &[T], new: Vec<T>) -> Vec<T> {
    apply_list_operation_bounded(f, old, new, usize::MAX)
}

/// A stack's `written_book_content` component as JSON, or `WrittenBookContent.EMPTY`.
fn written_book_component(stack: &LootStack) -> Value {
    stack
        .components
        .iter()
        .rev()
        .find(|(id, _)| id == "minecraft:written_book_content")
        .map(|(_, v)| v)
        .filter(|v| !v.is_null())
        .cloned()
        .unwrap_or_else(|| {
            serde_json::json!({
                "title": {"raw": ""},
                "author": "",
                "generation": 0,
                "pages": [],
                "resolved": true
            })
        })
}

fn set_written_book_component(stack: &mut LootStack, value: Value) {
    stack
        .components
        .retain(|(id, _)| id != "minecraft:written_book_content");
    stack
        .components
        .push(("minecraft:written_book_content".to_owned(), value));
}

/// A stack's `writable_book_content` component as JSON, or `WritableBookContent.EMPTY`.
fn writable_book_component(stack: &LootStack) -> Value {
    stack
        .components
        .iter()
        .rev()
        .find(|(id, _)| id == "minecraft:writable_book_content")
        .map(|(_, v)| v)
        .filter(|v| !v.is_null())
        .cloned()
        .unwrap_or_else(|| serde_json::json!({"pages": []}))
}

fn set_writable_book_component(stack: &mut LootStack, value: Value) {
    stack
        .components
        .retain(|(id, _)| id != "minecraft:writable_book_content");
    stack
        .components
        .push(("minecraft:writable_book_content".to_owned(), value));
}

/// 1.21.5's loot JSON as the engine reads it: a function is `{"function": id}`
/// in `"functions"` and a condition `{"condition": id}` (26.x writes both as
/// `"type"`, a list as `"modifier"`). Idempotent, so 26.x-shaped pack files still read.
pub fn normalize_1215(v: &mut Value) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(normalize_1215),
        Value::Object(o) => {
            match o
                .get("condition")
                .or_else(|| o.get("type"))
                .and_then(Value::as_str)
            {
                Some("minecraft:entity_properties") => {
                    o.get_mut("predicate").map(entity_predicate_1215);
                }
                Some("minecraft:damage_source_properties") => {
                    if let Some(Value::Object(p)) = o.get_mut("predicate") {
                        for key in ["source_entity", "direct_entity"] {
                            p.get_mut(key).map(entity_predicate_1215);
                        }
                    }
                }
                // `TagEntry.CODEC` names the item tag in `"name"` (`TagKey.codec`, no `#`);
                // the engine reads it as the holder set `"items"` (`"#tag"`).
                Some("minecraft:tag") => {
                    if !o.contains_key("items")
                        && let Some(Value::String(name)) = o.get("name")
                    {
                        let items = format!("#{}", name.trim_start_matches('#'));
                        o.insert("items".into(), Value::String(items));
                    }
                }
                _ => {}
            }
            // 1.21.5 names a function's kind `function` and a condition's
            // `condition`; a function's payload may itself have a `type`
            // field (SetContainerLootTable's block entity type), so the kind
            // key wins over a payload `type`.
            if let Some(id) = o.get("function").filter(|v| v.is_string()).cloned() {
                o.remove("function");
                o.insert("type".into(), id);
            } else if !o.contains_key("type")
                && o.get("condition").is_some_and(Value::is_string)
                && let Some(id) = o.remove("condition")
            {
                o.insert("type".into(), id);
            }
            if !o.contains_key("modifier")
                && let Some(list) = o.remove("functions")
            {
                o.insert("modifier".into(), list);
            }
            o.values_mut().for_each(normalize_1215);
        }
        _ => {}
    }
}

/// 1.21.5's `EntityPredicate` fields (`type`, `flags`, `equipment`, `components`,
/// `movement`, `vehicle`, `type_specific` with its `type`) under the names the engine
/// reads (26.x writes them as components: `minecraft:entity_type`, `minecraft:flags`, ...).
fn entity_predicate_1215(p: &mut Value) {
    let Value::Object(o) = p else { return };
    for (old, new) in [
        ("type", "minecraft:entity_type"),
        ("distance", "minecraft:distance"),
        ("location", "minecraft:location"),
        ("stepping_on", "minecraft:stepping_on"),
        ("movement_affected_by", "minecraft:movement_affected_by"),
        ("movement", "minecraft:movement"),
        ("effects", "minecraft:effects"),
        ("nbt", "minecraft:nbt"),
        ("flags", "minecraft:flags"),
        ("equipment", "minecraft:equipment"),
        ("periodic_tick", "minecraft:periodic_tick"),
        ("vehicle", "minecraft:vehicle"),
        ("passenger", "minecraft:passenger"),
        ("targeted_entity", "minecraft:targeted_entity"),
        ("team", "minecraft:team"),
        ("slots", "minecraft:slots"),
        ("components", "minecraft:components"),
        ("predicates", "minecraft:predicates"),
    ] {
        if !o.contains_key(new)
            && let Some(v) = o.remove(old)
        {
            o.insert(new.into(), v);
        }
    }
    for key in [
        "minecraft:vehicle",
        "passenger",
        "minecraft:passenger",
        "targeted_entity",
        "minecraft:targeted_entity",
    ] {
        if let Some(inner) = o.get_mut(key) {
            entity_predicate_1215(inner);
        }
    }
    if let Some(Value::Object(mut specific)) = o.remove("type_specific") {
        let kind = specific
            .remove("type")
            .and_then(|t| {
                t.as_str()
                    .map(|t| t.trim_start_matches("minecraft:").to_owned())
            })
            .unwrap_or_default();
        if let Some(looking_at) = specific.get_mut("looking_at") {
            entity_predicate_1215(looking_at);
        }
        // 1.21.5's slime predicate is 26.x's cube mob.
        let kind = if kind == "slime" { "cube_mob" } else { &kind };
        o.insert(
            format!("minecraft:type_specific/{kind}"),
            Value::Object(specific),
        );
    }
}

const COMPAT_1215_TABLES: &[(&str, &str)] = &[
    (
        "minecraft:harvest/sweet_berry_bush",
        r#"{"type":"minecraft:block_interact","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:sweet_berries","functions":[
        {"function":"minecraft:set_count","count":{"type":"minecraft:uniform","min":1,"max":2}},
        {"function":"minecraft:set_count","add":true,"count":1,"conditions":[{"condition":"minecraft:block_state_property","block":"minecraft:sweet_berry_bush","properties":{"age":"3"}}]}]}]}]}"#,
    ),
    (
        "minecraft:harvest/cave_vine",
        r#"{"type":"minecraft:block_interact","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:glow_berries"}]}]}"#,
    ),
    (
        "minecraft:harvest/beehive",
        r#"{"type":"minecraft:block_interact","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:honeycomb","functions":[{"function":"minecraft:set_count","count":3}]}]}]}"#,
    ),
    (
        "minecraft:carve/pumpkin",
        r#"{"type":"minecraft:block_interact","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:pumpkin_seeds","functions":[{"function":"minecraft:set_count","count":4}]}]}]}"#,
    ),
    (
        "minecraft:brush/armadillo",
        r#"{"type":"minecraft:entity_interact","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:armadillo_scute"}]}]}"#,
    ),
    (
        "minecraft:gameplay/turtle_grow",
        r#"{"type":"minecraft:gift","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:turtle_scute"}]}]}"#,
    ),
];

/// `data/<ns>/<kind>/` of every namespace, as `ns:path`: vanilla's, and in
/// a content mods' root theirs (docs/modpacks.md), whose chests name their
/// own loot tables.
/// A kind's overlay files over what the resource root provided: the top
/// pack's file for each id replaces the rest (`SimpleJsonResourceReloadListener`
/// sees one resource per id).
fn overlay_map(overlay: &PackOverlay, kind: &str, out: &mut HashMap<String, Value>) {
    for (id, files) in overlay.kind(kind) {
        let Ok(v) = serde_json::from_slice::<Value>(PackOverlay::top(files)) else {
            continue;
        };
        out.insert(id.to_owned(), v);
    }
}

/// Loot tables by id. Each is kept as its JSON text and read into a [`Value`]
/// the first time it is rolled: of vanilla's ~1,450 tables a game rolls a
/// few, and as `Value`s they took ~7 MB for 0.6 MB of JSON. Every table was
/// read whole when it loaded, so reading it again cannot fail.
#[derive(Debug, Default)]
pub struct LootTables(HashMap<String, LazyJson>);
impl LootTables {
    /// The table `id`.
    pub fn get(&self, id: &str) -> Option<&Value> {
        self.0.get(id).map(LazyJson::get)
    }
    pub fn contains_key(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
/// Each table kept as its JSON, the last of an id winning as in a map.
impl FromIterator<(String, Value)> for LootTables {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(tables: I) -> Self {
        Self(
            tables
                .into_iter()
                .map(|(id, table)| (id, LazyJson::new(&table)))
                .collect(),
        )
    }
}
impl std::ops::Index<&str> for LootTables {
    type Output = Value;
    /// As a map indexes: panics on a missing table.
    fn index(&self, id: &str) -> &Value {
        self.get(id).unwrap_or_else(|| panic!("no loot table {id}"))
    }
}

/// The loot tables of every namespace in `root`'s `data/`, with `overlay`'s
/// over them. Shared while one is alive: `Items` and [`LootData`] of the
/// same root and packs hold one map, not a copy each (7 MB). The key holds
/// the packs' bytes and each root file's size and modification time, so a
/// table changed on disk is read again rather than taken from a held map.
pub fn shared_tables(root: &Path, overlay: &PackOverlay) -> io::Result<Arc<LootTables>> {
    static LOADED: Mutex<Vec<(u64, Weak<LootTables>)>> = Mutex::new(Vec::new());
    let key = {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        root.hash(&mut hasher);
        let data = root.join("data");
        let mut namespaces: Vec<_> = fs::read_dir(&data)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        namespaces.sort();
        for namespace in namespaces {
            hash_files(&namespace.join("loot_table"), &mut hasher);
        }
        overlay
            .kind("loot_table")
            .for_each(|file| file.hash(&mut hasher));
        hasher.finish()
    };
    let held = |loaded: &mut Vec<(u64, Weak<LootTables>)>| {
        loaded.retain(|(_, tables)| tables.strong_count() > 0);
        loaded
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, tables)| tables.upgrade())
    };
    if let Some(tables) = held(&mut LOADED.lock().unwrap_or_else(|e| e.into_inner())) {
        return Ok(tables);
    }
    let mut tables = HashMap::new();
    load_kind(&root.join("data"), "loot_table", &mut tables)?;
    overlay_map(overlay, "loot_table", &mut tables);
    // The mods' hooks run outside the lock.
    let mut each: Vec<_> = tables.into_iter().collect();
    each.sort_by(|a, b| a.0.cmp(&b.0));
    // 1.21.5 keeps these in Java (`SweetBerryBushBlock`, `CaveVines.use`,
    // `BeehiveBlock.dropHoneycomb`, `PumpkinBlock`, `Armadillo.brushOffScute`,
    // `Turtle`): the tables 26.x moved to data, with no random sequence (the
    // level random draws, as 1.21.5's `random.nextInt(2)`).
    for (id, text) in COMPAT_1215_TABLES {
        if !each.iter().any(|(have, _)| have == id)
            && let Ok(table) = serde_json::from_str(text)
        {
            each.push(((*id).to_owned(), table));
        }
    }
    each.sort_by(|a, b| a.0.cmp(&b.0));
    let tables: LootTables = each
        .into_iter()
        .map(|(id, mut table)| {
            normalize_1215(&mut table);
            native_loot_table_load(&id, &mut table);
            (id, table)
        })
        .collect();
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    // Another thread may have loaded the same tables meanwhile: keep one.
    if let Some(tables) = held(&mut loaded) {
        return Ok(tables);
    }
    let tables = Arc::new(tables);
    loaded.push((key, Arc::downgrade(&tables)));
    Ok(tables)
}

/// A native mod's hook point (docs/native-mods.md), listed in `native-hooks.json` with the game's:
/// the loot table `id` (`minecraft:chests/simple_dungeon`, `minecraft:blocks/stone`,
/// `minecraft:entities/zombie`) as it loads, its JSON after the data packs', before anything
/// rolls it (NeoForge's `LootTableLoadEvent`, Fabric's `LootTableEvents.MODIFY`). Add pools to
/// `table["pools"]` or entries to a pool's `entries`, change or replace it (no pools: it drops
/// nothing; keep its `random_sequence` when replacing it, as a mob's table without one drops
/// nothing). Called once per table and load, in id order, wherever the tables load: the server,
/// and a client too, so make the same change each time, and don't load loot tables from here.
/// Two loads may run at once on two threads. A `/reload` or a world opened with other packs
/// may load them again, or keep the tables already loaded from the same files. API
/// 75.
#[inline(never)]
pub fn native_loot_table_load(id: &str, table: &mut Value) {
    crate::native_load_hooks::loot_table_load(id, table);
}

fn load_kind(data: &Path, kind: &str, out: &mut HashMap<String, Value>) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(data) else {
        return Ok(());
    };
    let mut namespaces: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    namespaces.sort();
    for ns in namespaces {
        load_dir(&data.join(&ns).join(kind), &ns, "", out)?;
    }
    Ok(())
}

/// Every file's path, size and modification time under `dir`, in name order.
fn hash_files(dir: &Path, hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            hash_files(&path, hasher);
        } else {
            path.hash(hasher);
            meta.len().hash(hasher);
            meta.modified().ok().hash(hasher);
        }
    }
}

fn load_dir(
    dir: &Path,
    namespace: &str,
    prefix: &str,
    out: &mut HashMap<String, Value>,
) -> io::Result<()> {
    // Through `json_folder`: a load holding the folder (the recipes, read by
    // the item tables, the recipe book and the server's sync too) shares one
    // read of it.
    let Ok(folder) = crate::json_folder::read(dir) else {
        return Ok(());
    };
    for file in &folder.files {
        let value = serde_json::from_slice(file.bytes()?)?;
        out.insert(format!("{namespace}:{prefix}{}", file.name), value);
    }
    Ok(())
}
fn cost(v: &Value) -> (i32, i32) {
    (
        v["base"].as_i64().unwrap_or(0) as i32,
        v["per_level_above_first"].as_i64().unwrap_or(0) as i32,
    )
}

impl LootData {
    /// Load from a resource root holding `items.json` and `data/`: loot
    /// tables, item modifiers, predicates, tags and recipes of every
    /// namespace, vanilla's enchantments. `overlay` adds a world's data
    /// packs over it.
    pub fn load(root: &Path, overlay: &PackOverlay) -> io::Result<Self> {
        let all = root.join("data");
        let data = all.join("minecraft");
        let tables = shared_tables(root, overlay)?;
        let mut modifiers = HashMap::new();
        load_kind(&all, "item_modifier", &mut modifiers)?;
        overlay_map(overlay, "item_modifier", &mut modifiers);
        modifiers.values_mut().for_each(normalize_1215);
        let mut predicates = HashMap::new();
        load_kind(&all, "predicate", &mut predicates)?;
        overlay_map(overlay, "predicate", &mut predicates);
        predicates.values_mut().for_each(normalize_1215);
        let raw = crate::item_defaults::shared(root)?;
        let item_attribute_modifiers = raw
            .iter()
            .filter_map(|(name, c)| {
                Some((
                    name.clone(),
                    c.get("minecraft:attribute_modifiers")?.clone(),
                ))
            })
            .collect();
        let items = raw
            .iter()
            .map(|(name, c)| {
                (
                    name.clone(),
                    ItemFacts {
                        max_stack: c["minecraft:max_stack_size"].as_i64().unwrap_or(64) as i32,
                        max_damage: c["minecraft:max_damage"].as_i64().unwrap_or(0) as i32,
                        enchantable: c["minecraft:enchantable"]["value"]
                            .as_i64()
                            .map(|v| v as i32),
                    },
                )
            })
            .collect();
        let mut raw_enchantments = HashMap::new();
        load_dir(
            &data.join("enchantment"),
            "minecraft",
            "",
            &mut raw_enchantments,
        )?;
        raw_enchantments.values_mut().for_each(normalize_1215);
        let mut names: Vec<&String> = raw_enchantments.keys().collect();
        names.sort();
        let enchantments = names
            .into_iter()
            .map(|name| {
                let e = &raw_enchantments[name];
                Enchantment {
                    name: name.clone(),
                    supported: e["supported_items"].clone(),
                    primary: e.get("primary_items").cloned(),
                    exclusive: e.get("exclusive_set").cloned().unwrap_or(Value::Null),
                    max_level: e["max_level"].as_i64().unwrap_or(1) as i32,
                    weight: e["weight"].as_i64().unwrap_or(1) as i32,
                    min_cost: cost(&e["min_cost"]),
                    max_cost: cost(&e["max_cost"]),
                    slots: e["slots"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect(),
                    effects: e["effects"].clone(),
                }
            })
            .collect();
        let mut tags = HashMap::new();
        for registry in [
            "item",
            "enchantment",
            "instrument",
            "entity_type",
            "damage_type",
            // What `location_check`'s `biomes` names.
            "worldgen/biome",
        ] {
            let mut raw = HashMap::new();
            load_kind(&all, &format!("tags/{registry}"), &mut raw)?;
            for (name, value) in raw {
                let values = value["values"].as_array().cloned().unwrap_or_default();
                tags.insert((registry.to_owned(), name), values);
            }
            // The packs' entries join the game's own, in pack order; a
            // `replace` file drops what the lower sources put in
            // (`TagLoader.load` walks the resource stack the same way).
            for (id, files) in overlay.tag_kind(registry) {
                let slot = tags
                    .entry((registry.to_owned(), id.to_owned()))
                    .or_default();
                for bytes in files {
                    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
                        continue;
                    };
                    if v["replace"].as_bool() == Some(true) {
                        slot.clear();
                    }
                    slot.extend(v["values"].as_array().cloned().unwrap_or_default());
                }
            }
        }
        let mut recipes = HashMap::new();
        load_kind(&all, "recipe", &mut recipes)?;
        overlay_map(overlay, "recipe", &mut recipes);
        let mut ids: Vec<&String> = recipes.keys().collect();
        ids.sort();
        let smelting = ids
            .into_iter()
            .map(|id| &recipes[id])
            .filter(|r| r["type"] == "minecraft:smelting")
            .filter_map(|r| {
                let result = recipe_result_id(&r["result"])?.to_owned();
                let count = r["result"]["count"].as_i64().unwrap_or(1) as i32;
                Some((r["ingredient"].clone(), result, count))
            })
            .collect();
        Ok(Self {
            tables,
            modifiers,
            predicates,
            items,
            enchantments,
            tags,
            smelting,
            item_attribute_modifiers,
        })
    }
    pub fn has_table(&self, table: &str) -> bool {
        self.tables.contains_key(table)
    }
    /// The table's `random_sequence` (where `getRandomItems` draws from).
    pub fn random_sequence(&self, table: &str) -> Option<&str> {
        self.tables.get(table)?["random_sequence"].as_str()
    }
    pub fn max_stack(&self, item: &str) -> i32 {
        self.facts(item).max_stack
    }
    pub fn max_damage(&self, item: &str) -> i32 {
        self.facts(item).max_damage
    }
    /// Whether a registry tag (`entity_type`, `damage_type`, `item`...) holds `id`.
    pub fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool {
        self.tag(registry, tag).iter().any(|m| m == id)
    }
    /// `EnchantmentHelper.getEnchantmentLevel(enchantment, entity)`: the best
    /// level on the items in the enchantment's slots.
    pub fn enchantment_level(&self, enchantment: &str, entity: &LootEntity) -> i32 {
        let Some(e) = self.enchantments.iter().find(|e| e.name == enchantment) else {
            return 0;
        };
        if !entity.living {
            return 0;
        }
        EQUIPMENT_SLOTS
            .iter()
            .filter(|slot| e.slots.iter().any(|g| slot_in_group(slot, g)))
            .filter_map(|slot| entity.item(slot))
            .map(|stack| item_level(stack, enchantment))
            .max()
            .unwrap_or(0)
    }
    /// Whether an item carries an enchantment with `prevent_equipment_drop`.
    pub fn prevents_equipment_drop(&self, stack: &LootStack) -> bool {
        stack.enchantments.iter().any(|(name, _)| {
            self.enchantments.iter().any(|e| {
                &e.name == name && !e.effects["minecraft:prevent_equipment_drop"].is_null()
            })
        })
    }
    /// `EnchantmentHelper.processEquipmentDropChance`: the victim's and the
    /// attacker's `equipment_drops` effects (Looting) applied to `chance`.
    pub fn equipment_drop_chance(&self, params: &EntityLootParams, chance: f32) -> f32 {
        // Enchantment.damageContext: no luck and no killing player.
        let damage_params = EntityLootParams {
            this: params.this.clone(),
            damage: params.damage.clone(),
            player: None,
            luck: 0.0,
        };
        let mut c = Context {
            data: self,
            random: LegacyRandom::new(0),
            biome: None,
            visited: Vec::new(),
            luck: 0.0,
            open_water: None,
            entity: Some(&damage_params),
        };
        let mut chance = chance;
        c.equipment_drops(&params.this, "victim", &mut chance);
        if let Some(attacker) = params
            .damage
            .as_ref()
            .and_then(|d| d.source.as_ref())
            .filter(|a| a.living)
        {
            c.equipment_drops(attacker, "attacker", &mut chance);
        }
        chance
    }
    /// Tag members in tag order (nested tags expanded in place, duplicates
    /// dropped).
    fn tag(&self, registry: &str, name: &str) -> Vec<String> {
        fn visit(data: &LootData, registry: &str, name: &str, out: &mut Vec<String>, depth: u32) {
            if depth > 16 {
                return;
            }
            let Some(values) = data.tags.get(&(registry.to_owned(), name.to_owned())) else {
                return;
            };
            for v in values {
                let id = match v {
                    Value::String(s) => s.as_str(),
                    Value::Object(o) => o.get("id").and_then(Value::as_str).unwrap_or(""),
                    _ => continue,
                };
                match id.strip_prefix('#') {
                    Some(tag) => visit(data, registry, tag, out, depth + 1),
                    None if !out.iter().any(|x| x == id) => out.push(id.to_owned()),
                    None => {}
                }
            }
        }
        let mut out = Vec::new();
        visit(self, registry, name, &mut out, 0);
        out
    }
    /// A HolderSet: "#tag", "id" or a list of ids.
    fn holder_set(&self, registry: &str, v: &Value) -> Vec<String> {
        match v {
            Value::String(s) => match s.strip_prefix('#') {
                Some(tag) => self.tag(registry, tag),
                None => vec![s.clone()],
            },
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        }
    }
    fn item_in(&self, item: &str, set: &Value) -> bool {
        self.holder_set("item", set).iter().any(|i| i == item)
    }
    fn facts(&self, item: &str) -> ItemFacts {
        self.items.get(item).copied().unwrap_or(ItemFacts {
            max_stack: 64,
            ..ItemFacts::default()
        })
    }

    /// LootTable.getRandomItems with the given random (its state is
    /// advanced), luck and, for fishing, whether the hook is in open water.
    pub fn roll(
        &self,
        table: &str,
        random: &mut LegacyRandom,
        luck: f32,
        biome: Option<&str>,
        open_water: Option<bool>,
    ) -> Vec<LootStack> {
        let Some(json) = self.tables.get(table) else {
            return Vec::new();
        };
        let mut c = Context {
            data: self,
            random: random.clone(),
            biome,
            visited: Vec::new(),
            luck,
            open_water,
            entity: None,
        };
        let mut items = Vec::new();
        c.table_raw(table, json, &mut |_, stack| items.push(stack));
        *random = c.random;
        items
    }
    /// LootTable.getRandomItems for an entity context: the generated stacks
    /// after the stack splitter, in order. `random` is the table's random
    /// sequence (or the level random) and is advanced.
    pub fn roll_entity<R: RandomSource + Clone>(
        &self,
        table: &str,
        random: &mut R,
        params: &EntityLootParams,
    ) -> Vec<LootStack> {
        let Some(json) = self.tables.get(table) else {
            return Vec::new();
        };
        let mut c = Context {
            data: self,
            random: random.clone(),
            biome: None,
            visited: Vec::new(),
            luck: params.luck,
            open_water: None,
            entity: Some(params),
        };
        let mut items = Vec::new();
        c.table_raw(table, json, &mut |c, stack| c.data.split(stack, &mut items));
        *random = c.random;
        items
    }
    /// LootTable.getRandomItems with an empty context (a trial spawner's
    /// reward): the stacks after the stack splitter. `random` is the table's
    /// random sequence (or the level random) and is advanced.
    pub fn roll_split<R: RandomSource + Clone>(
        &self,
        table: &str,
        random: &mut R,
    ) -> Vec<LootStack> {
        let Some(json) = self.tables.get(table) else {
            return Vec::new();
        };
        let mut c = Context {
            data: self,
            random: random.clone(),
            biome: None,
            visited: Vec::new(),
            luck: 0.0,
            open_water: None,
            entity: None,
        };
        let mut items = Vec::new();
        c.table_raw(table, json, &mut |c, stack| c.data.split(stack, &mut items));
        *random = c.random;
        items
    }
    /// LootTable.createStackSplitter (every item is enabled).
    fn split(&self, stack: LootStack, items: &mut Vec<LootStack>) {
        let max = self.facts(&stack.item).max_stack.max(1);
        if stack.count < max {
            items.push(stack);
        } else {
            let mut count = stack.count;
            while count > 0 {
                let mut copy = stack.clone();
                copy.count = max.min(count);
                count -= copy.count;
                items.push(copy);
            }
        }
    }
    /// LootTable.fill into an empty container of `slots` slots with
    /// `RandomSource.create(seed)`; `biome` is the container's biome for
    /// location checks (None: no origin, checks fail).
    pub fn fill(
        &self,
        table: &str,
        seed: i64,
        slots: usize,
        biome: Option<&str>,
    ) -> Vec<Option<LootStack>> {
        self.fill_with(table, &mut LegacyRandom::new(seed), slots, biome)
    }
    /// LootTable.fill drawing from `random` (a seeded random or the table's
    /// random sequence), which is advanced.
    pub fn fill_with<R: RandomSource + Clone>(
        &self,
        table: &str,
        random: &mut R,
        slots: usize,
        biome: Option<&str>,
    ) -> Vec<Option<LootStack>> {
        let mut out = vec![None; slots];
        let Some(json) = self.tables.get(table) else {
            return out;
        };
        let mut c = Context {
            data: self,
            random: random.clone(),
            biome,
            visited: Vec::new(),
            luck: 0.0,
            open_water: None,
            entity: None,
        };
        let mut items = Vec::new();
        c.table_raw(table, json, &mut |c, stack| c.data.split(stack, &mut items));
        *random = c.random;
        let mut available: Vec<usize> = (0..slots).collect();
        shuffle(&mut available, random);
        shuffle_and_split(&mut items, available.len(), random);
        for stack in items {
            let Some(slot) = available.pop() else { break };
            out[slot] = (!stack.is_empty()).then_some(stack);
        }
        out
    }
}

/// `MobEffect.isInstantaneous`.
fn is_instantaneous(effect: &str) -> bool {
    matches!(
        effect,
        "minecraft:saturation" | "minecraft:instant_health" | "minecraft:instant_damage"
    )
}
/// The level of one enchantment on a stack (its `enchantments` component).
fn item_level(stack: &LootStack, enchantment: &str) -> i32 {
    stack
        .enchantments
        .iter()
        .find(|(n, _)| n == enchantment)
        .map_or(0, |(_, l)| *l)
}
/// Util.shuffle.
fn shuffle<T>(list: &mut [T], random: &mut impl RandomSource) {
    for i in (2..=list.len()).rev() {
        let j = random.next_int_bound(i as i32).unwrap_or(0) as usize;
        list.swap(i - 1, j);
    }
}
/// Mth.nextInt.
fn next_int(random: &mut impl RandomSource, min: i32, max: i32) -> i32 {
    if min >= max {
        min
    } else {
        random.next_int_bound(max - min + 1).unwrap_or(0) + min
    }
}
/// LootTable.shuffleAndSplitItems.
fn shuffle_and_split(result: &mut Vec<LootStack>, slots: usize, random: &mut impl RandomSource) {
    let mut splittable = Vec::new();
    result.retain(|s| {
        if s.is_empty() {
            false
        } else if s.count > 1 {
            splittable.push(s.clone());
            false
        } else {
            true
        }
    });
    while slots as i64 - result.len() as i64 - splittable.len() as i64 > 0 && !splittable.is_empty()
    {
        let index = next_int(random, 0, splittable.len() as i32 - 1) as usize;
        let mut stack = splittable.remove(index);
        let remove = next_int(random, 1, stack.count / 2).min(stack.count);
        let mut copy = stack.clone();
        copy.count = remove;
        stack.count -= remove;
        if stack.count > 1 && random.next_boolean() {
            splittable.push(stack);
        } else {
            result.push(stack);
        }
        if copy.count > 1 && random.next_boolean() {
            splittable.push(copy);
        } else {
            result.push(copy);
        }
    }
    result.append(&mut splittable);
    shuffle(result, random);
}

/// The current value of a component patch entry (`set_components` / a
/// component-setting loot function), or None when absent or removed.
fn stack_component<'a>(stack: &'a LootStack, id: &str) -> Option<&'a Value> {
    stack
        .components
        .iter()
        .rev()
        .find(|(k, v)| k == id && !v.is_null())
        .map(|(_, v)| v)
}

/// Replace one component in the stack's patch.
fn set_stack_component(stack: &mut LootStack, id: &str, value: Value) {
    stack.components.retain(|(k, _)| k != id);
    stack.components.push((id.to_owned(), value));
}

/// Remove one component from the stack's patch.
fn remove_stack_component(stack: &mut LootStack, id: &str) {
    stack.components.retain(|(k, _)| k != id);
    if id == "minecraft:custom_name" || id == "minecraft:item_name" {
        stack.names.retain(|(k, _)| k != id);
    }
}

/// A `LootStack` as an `ItemStack` component JSON object (`{id, count,
/// components?}`), for stacks stored inside container components.
fn loot_stack_item_json(stack: &LootStack) -> Value {
    let mut comps = Map::new();
    for (id, value) in &stack.components {
        if matches!(
            id.as_str(),
            "minecraft:damage"
                | "minecraft:enchantments"
                | "minecraft:stored_enchantments"
                | "minecraft:custom_name"
                | "minecraft:item_name"
                | "minecraft:potion_contents"
                | "minecraft:suspicious_stew_effects"
                | "minecraft:ominous_bottle_amplifier"
        ) {
            continue;
        }
        if value.is_null() {
            comps.remove(id);
        } else {
            comps.insert(id.clone(), value.clone());
        }
    }
    for (id, value) in &stack.names {
        if value.is_null() {
            comps.remove(id);
        } else {
            comps.insert(id.clone(), value.clone());
        }
    }
    let damage = if stack.damage != 0 {
        stack.damage
    } else {
        stack
            .components
            .iter()
            .rev()
            .find(|(id, _)| id == "minecraft:damage")
            .and_then(|(_, v)| int_value(v))
            .unwrap_or(0) as i32
    };
    if damage != 0 {
        comps.insert("minecraft:damage".into(), Value::from(damage));
    }
    if !stack.enchantments.is_empty() {
        let key = if stack.item == "minecraft:enchanted_book" {
            "minecraft:stored_enchantments"
        } else {
            "minecraft:enchantments"
        };
        let mut levels = Map::new();
        for (id, level) in &stack.enchantments {
            if *level > 0 {
                levels.insert(id.clone(), Value::from(*level));
            }
        }
        if !levels.is_empty() {
            comps.insert(key.into(), Value::Object(levels));
        }
    }
    if let Some(potion) = &stack.potion {
        comps.insert(
            "minecraft:potion_contents".into(),
            json!({"potion": potion}),
        );
    }
    if let Some(amplifier) = stack.ominous_amplifier {
        comps.insert(
            "minecraft:ominous_bottle_amplifier".into(),
            Value::from(amplifier),
        );
    }
    if !stack.stew_effects.is_empty() {
        comps.insert(
            "minecraft:suspicious_stew_effects".into(),
            Value::Array(
                stack
                    .stew_effects
                    .iter()
                    .map(|(id, duration)| json!({"id": id, "duration": duration}))
                    .collect(),
            ),
        );
    }
    let count = stack.get_count();
    let mut item = Map::new();
    item.insert("id".into(), Value::String(stack.item.clone()));
    item.insert("count".into(), Value::from(count));
    if !comps.is_empty() {
        item.insert("components".into(), Value::Object(comps));
    }
    Value::Object(item)
}

/// Parse an `ItemStack` component JSON object back into a `LootStack` for a
/// container modifier.
fn loot_stack_from_item_json(value: &Value) -> Option<LootStack> {
    let id = value.get("id").and_then(Value::as_str)?;
    let mut stack = LootStack::new(id);
    stack.count = int_value(&value["count"]).unwrap_or(1) as i32;
    if let Some(comps) = value.get("components").and_then(Value::as_object) {
        for (key, val) in comps {
            match key.as_str() {
                "minecraft:damage" => {
                    stack.damage = int_value(val).unwrap_or(0) as i32;
                }
                "minecraft:enchantments" | "minecraft:stored_enchantments" => {
                    if let Some(levels) = val.as_object() {
                        for (id, level) in levels {
                            let level = int_value(level).unwrap_or(0) as i32;
                            if level > 0 {
                                enchant(&mut stack, id, level);
                            }
                        }
                    }
                }
                "minecraft:custom_name" | "minecraft:item_name" => {
                    stack.names.retain(|(k, _)| k != key);
                    stack.names.push((key.clone(), val.clone()));
                }
                "minecraft:potion_contents" => {
                    stack.potion = val
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| val.get("potion").and_then(Value::as_str).map(str::to_owned));
                }
                "minecraft:suspicious_stew_effects" => {
                    if let Some(list) = val.as_array() {
                        for entry in list {
                            if let Some(id) = entry.get("id").and_then(Value::as_str) {
                                stack.stew_effects.push((
                                    id.to_owned(),
                                    int_value(&entry["duration"]).unwrap_or(160) as i32,
                                ));
                            }
                        }
                    }
                }
                "minecraft:ominous_bottle_amplifier" => {
                    stack.ominous_amplifier = int_value(val).map(|v| v as i32);
                }
                _ => stack.components.push((key.clone(), val.clone())),
            }
        }
    }
    Some(stack)
}

/// The items of one container component on a stack, as a sparse slot list
/// (`minecraft:container`) or an ordered list (`minecraft:bundle_contents`,
/// `minecraft:charged_projectiles`).
fn container_items(stack: &LootStack, component: &str) -> Option<Vec<Option<LootStack>>> {
    let value = stack_component(stack, component)?;
    match component {
        "minecraft:container" => {
            let list = value.as_array()?;
            let last = list
                .iter()
                .filter_map(|entry| int_value(&entry["slot"]))
                .max()
                .unwrap_or(-1);
            if last < 0 {
                return Some(Vec::new());
            }
            let mut slots: Vec<Option<LootStack>> = vec![None; last as usize + 1];
            for entry in list {
                let Some(slot) = int_value(&entry["slot"]) else {
                    continue;
                };
                if slot < 0 {
                    continue;
                }
                let index = slot as usize;
                if index >= slots.len() {
                    slots.resize(index + 1, None);
                }
                if let Some(item) = entry.get("item").and_then(loot_stack_from_item_json)
                    && !item.is_empty()
                {
                    slots[index] = Some(item);
                }
            }
            Some(slots)
        }
        "minecraft:bundle_contents" | "minecraft:charged_projectiles" => Some(
            value
                .as_array()?
                .iter()
                .map(|item| loot_stack_from_item_json(item).filter(|s| !s.is_empty()))
                .collect(),
        ),
        _ => None,
    }
}

/// An `NbtPathArgument.NbtPath` parsed to the step subset the loot engine
/// reads: compound fields, indices and `[]`.
#[derive(Clone, Debug)]
enum PathStep {
    Child(String),
    Index(i32),
    All,
}

fn parse_nbt_path(text: &str) -> Result<Vec<PathStep>, ()> {
    let b = text.as_bytes();
    let mut steps = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'.' => {
                i += 1;
                if i >= b.len() || matches!(b[i], b'.' | b'[' | b']' | b'{' | b'}') {
                    return Err(());
                }
            }
            b'[' => {
                i += 1;
                if i < b.len() && b[i] == b']' {
                    steps.push(PathStep::All);
                    i += 1;
                    continue;
                }
                let start = i;
                if i < b.len() && b[i] == b'-' {
                    i += 1;
                }
                let digits = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i == digits || i >= b.len() || b[i] != b']' {
                    return Err(());
                }
                let index: i32 = text[start..i].parse().map_err(|_| ())?;
                steps.push(PathStep::Index(index));
                i += 1;
            }
            b'"' | b'\'' => {
                let quote = b[i];
                i += 1;
                let mut name = String::new();
                let mut closed = false;
                while i < b.len() {
                    if b[i] == b'\\' && i + 1 < b.len() {
                        name.push(b[i + 1] as char);
                        i += 2;
                    } else if b[i] == quote {
                        i += 1;
                        closed = true;
                        break;
                    } else {
                        name.push(b[i] as char);
                        i += 1;
                    }
                }
                if !closed {
                    return Err(());
                }
                steps.push(PathStep::Child(name));
            }
            b'{' | b'}' | b']' => return Err(()),
            _ => {
                let start = i;
                while i < b.len() && !matches!(b[i], b'.' | b'[' | b']' | b'{' | b'}') {
                    i += 1;
                }
                if i == start {
                    return Err(());
                }
                steps.push(PathStep::Child(text[start..i].to_owned()));
            }
        }
    }
    if steps.is_empty() {
        return Err(());
    }
    Ok(steps)
}

fn preferred_parent(step: &PathStep) -> Value {
    match step {
        PathStep::Index(_) | PathStep::All => json!([]),
        PathStep::Child(_) => json!({}),
    }
}

/// `NbtPath.get` over JSON NBT.
fn nbt_path_get(root: &Value, steps: &[PathStep]) -> Vec<Value> {
    let mut current = vec![root.clone()];
    for step in steps {
        let mut next = Vec::new();
        for value in &current {
            match step {
                PathStep::Child(name) => {
                    if let Some(child) = value.as_object().and_then(|o| o.get(name)) {
                        next.push(child.clone());
                    }
                }
                PathStep::Index(index) => {
                    if let Some(list) = value.as_array() {
                        let n = list.len() as i64;
                        let idx = if *index < 0 {
                            n + i64::from(*index)
                        } else {
                            i64::from(*index)
                        };
                        if (0..n).contains(&idx) {
                            next.push(list[idx as usize].clone());
                        }
                    }
                }
                PathStep::All => {
                    if let Some(list) = value.as_array() {
                        next.extend(list.iter().cloned());
                    }
                }
            }
        }
        if next.is_empty() {
            return Vec::new();
        }
        current = next;
    }
    current
}

/// `NbtPath.set` over JSON NBT.
fn nbt_path_set(root: &mut Value, steps: &[PathStep], value: &Value) {
    let Some((node, rest)) = steps.split_first() else {
        *root = value.clone();
        return;
    };
    match node {
        PathStep::Child(name) => {
            let Some(obj) = root.as_object_mut() else {
                return;
            };
            if rest.is_empty() {
                obj.insert(name.clone(), value.clone());
            } else {
                let child = obj
                    .entry(name.clone())
                    .or_insert_with(|| preferred_parent(&rest[0]));
                nbt_path_set(child, rest, value);
            }
        }
        PathStep::Index(index) => {
            let Some(list) = root.as_array_mut() else {
                return;
            };
            let n = list.len() as i64;
            let idx = if *index < 0 {
                n + i64::from(*index)
            } else {
                i64::from(*index)
            };
            if !(0..n).contains(&idx) {
                return;
            }
            if rest.is_empty() {
                list[idx as usize] = value.clone();
            } else {
                nbt_path_set(&mut list[idx as usize], rest, value);
            }
        }
        PathStep::All => {
            let Some(list) = root.as_array_mut() else {
                return;
            };
            if rest.is_empty() {
                if list.is_empty() {
                    list.push(value.clone());
                } else {
                    for entry in list.iter_mut() {
                        *entry = value.clone();
                    }
                }
            } else if list.is_empty() {
                let mut child = preferred_parent(&rest[0]);
                nbt_path_set(&mut child, rest, value);
                list.push(child);
            } else {
                for entry in list.iter_mut() {
                    nbt_path_set(entry, rest, value);
                }
            }
        }
    }
}

/// Walk an NBT path, creating missing nodes with `default` at the path end.
fn with_path_mut(
    root: &mut Value,
    steps: &[PathStep],
    default: &Value,
    f: &mut dyn FnMut(&mut Value),
) {
    let Some((node, rest)) = steps.split_first() else {
        f(root);
        return;
    };
    match node {
        PathStep::Child(name) => {
            let Some(obj) = root.as_object_mut() else {
                return;
            };
            let child_default = if rest.is_empty() {
                default.clone()
            } else {
                preferred_parent(&rest[0])
            };
            let child = obj.entry(name.clone()).or_insert(child_default);
            with_path_mut(child, rest, default, f);
        }
        PathStep::Index(index) => {
            let Some(list) = root.as_array_mut() else {
                return;
            };
            let n = list.len() as i64;
            let idx = if *index < 0 {
                n + i64::from(*index)
            } else {
                i64::from(*index)
            };
            if (0..n).contains(&idx) {
                with_path_mut(&mut list[idx as usize], rest, default, f);
            }
        }
        PathStep::All => {
            let Some(list) = root.as_array_mut() else {
                return;
            };
            if list.is_empty() {
                let child_default = if rest.is_empty() {
                    default.clone()
                } else {
                    preferred_parent(&rest[0])
                };
                list.push(child_default);
                if let Some(last) = list.last_mut() {
                    with_path_mut(last, rest, default, f);
                }
            } else {
                let mut i = 0;
                while i < list.len() {
                    with_path_mut(&mut list[i], rest, default, f);
                    i += 1;
                }
            }
        }
    }
}

fn merge_json_objects(target: &mut Map<String, Value>, source: &Map<String, Value>) {
    for (key, value) in source {
        match (target.get_mut(key), value) {
            (Some(Value::Object(t)), Value::Object(s)) => merge_json_objects(t, s),
            _ => {
                target.insert(key.clone(), value.clone());
            }
        }
    }
}

struct Context<'a, R> {
    data: &'a LootData,
    random: R,
    biome: Option<&'a str>,
    visited: Vec<String>,
    /// LootContext.getLuck.
    luck: f32,
    /// A fishing hook's `is_open_water` for `entity_properties` (None: no entity).
    open_water: Option<bool>,
    /// The entity, damage source and killer parameters.
    entity: Option<&'a EntityLootParams>,
}
type Sink<'s, R> = dyn FnMut(&mut Context<'_, R>, LootStack) + 's;

impl<R: RandomSource> Context<'_, R> {
    /// A `LootContext.EntityTarget` parameter.
    fn target(&self, name: &str) -> Option<&LootEntity> {
        let p = self.entity?;
        match name {
            "this" => Some(&p.this),
            "attacker" => p.damage.as_ref()?.source.as_ref(),
            "direct_attacker" => p.damage.as_ref()?.direct.as_ref(),
            "attacking_player" => p.player.as_ref(),
            _ => None,
        }
    }
    /// The `ATTACKING_ENTITY` parameter when it is a living entity.
    fn living_attacker(&self) -> Option<&LootEntity> {
        self.target("attacker").filter(|a| a.living)
    }
    /// The `equipment_drops` effects on one entity's equipment
    /// (`runIterationOnEquipment`), for the given `enchanted` target.
    fn equipment_drops(&mut self, holder: &LootEntity, enchanted: &str, chance: &mut f32) {
        let data = self.data;
        for slot in EQUIPMENT_SLOTS {
            let Some(stack) = holder.item(slot) else {
                continue;
            };
            for (name, level) in &stack.enchantments {
                let Some(e) = data.enchantments.iter().find(|e| &e.name == name) else {
                    continue;
                };
                if !e.slots.iter().any(|g| slot_in_group(slot, g)) {
                    continue;
                }
                for effect in e.effects["minecraft:equipment_drops"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if effect["enchanted"].as_str() != Some(enchanted)
                        || effect["affected"].as_str().unwrap_or("victim") != "victim"
                    {
                        continue;
                    }
                    if !effect["requirements"].is_null() && !self.condition(&effect["requirements"])
                    {
                        continue;
                    }
                    let value = level_value(&effect["effect"]["value"], *level);
                    *chance = match effect["effect"]["type"].as_str().unwrap_or("") {
                        "minecraft:add" => *chance + value,
                        "minecraft:multiply" => *chance * value,
                        "minecraft:set" => value,
                        _ => *chance,
                    };
                }
            }
        }
    }
    /// EntityPredicate.matches (false without an entity).
    fn entity_matches(&self, p: &Value, e: Option<&LootEntity>) -> bool {
        let Some(e) = e else { return false };
        let Some(parts) = p.as_object() else {
            return true;
        };
        let data = self.data;
        parts.iter().all(|(key, v)| match key.as_str() {
            "minecraft:entity_type" => match v.as_str() {
                Some(s) => match s.strip_prefix('#') {
                    Some(tag) => data.in_tag("entity_type", tag, &e.kind),
                    None => s == e.kind,
                },
                None => v
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(&e.kind))),
            },
            "minecraft:flags" => v.as_object().into_iter().flatten().all(|(flag, want)| {
                let want = want.as_bool().unwrap_or(false);
                match flag.as_str() {
                    "is_on_fire" => e.on_fire == want,
                    // EntityFlagsPredicate: only living entities have an age.
                    "is_baby" => !e.living || e.baby == want,
                    "is_fall_flying" => !e.living || !want,
                    _ => !want,
                }
            }),
            "minecraft:equipment" => {
                e.living
                    && v.as_object().into_iter().flatten().all(|(slot, item)| {
                        e.item(slot)
                            .is_some_and(|stack| self.item_matches(item, stack))
                    })
            }
            "minecraft:components" => v.as_object().into_iter().flatten().all(|(c, want)| match c
                .as_str()
            {
                "minecraft:sheep/color" => e
                    .sheep
                    .as_ref()
                    .is_some_and(|(color, _)| want.as_str() == Some(color)),
                "minecraft:frog/variant" => {
                    e.frog_variant.is_some() && want.as_str() == e.frog_variant.as_deref()
                }
                "minecraft:chicken/variant" => {
                    e.chicken_variant.is_some() && want.as_str() == e.chicken_variant.as_deref()
                }
                _ => false,
            }),
            "minecraft:type_specific/sheep" => e
                .sheep
                .as_ref()
                .is_some_and(|(_, sheared)| v["sheared"].as_bool().is_none_or(|w| w == *sheared)),
            "minecraft:type_specific/cube_mob" => {
                e.cube_size.is_some_and(|size| int_bounds(&v["size"], size))
            }
            // RaiderPredicate: no raid is running here.
            "minecraft:type_specific/raider" => e.captain.is_some_and(|captain| {
                !v["has_raid"].as_bool().unwrap_or(false)
                    && captain == v["is_captain"].as_bool().unwrap_or(false)
            }),
            "minecraft:vehicle" => self.entity_matches(v, e.vehicle.as_deref()),
            _ => false,
        })
    }
    /// `StorageValue.getFloat`/`getInt`: `(storage, path)` read from the
    /// level's command storage through the client's NBT path lookup.
    fn storage_number(&self, v: &Value) -> Option<(f32, i32)> {
        let storage = v["storage"].as_str()?;
        let path = v["path"].as_str()?;
        let place = current_native_loot_place()?;
        let level = place.level.as_ref()?;
        (level.storage_lookup?)(storage, path, level)
    }
    /// `ScoreboardValue.getFloat`: the `target` holder's score in the `score`
    /// objective, scaled by `scale`; 0 when the holder, objective or score is
    /// absent. `target` is an inline `EntityTarget` or a typed `fixed`/`context`
    /// name provider.
    fn score_number(&self, v: &Value) -> Option<f32> {
        let place = current_native_loot_place()?;
        let level = place.level.as_ref()?;
        let holder = match &v["target"] {
            Value::String(target) => self.target(target)?.score_holder.clone()?,
            Value::Object(o) => match o.get("type").and_then(Value::as_str).unwrap_or("") {
                "minecraft:fixed" | "fixed" => o.get("name")?.as_str()?.to_owned(),
                "minecraft:context" | "context" => {
                    let target = o.get("target").and_then(Value::as_str)?;
                    self.target(target)?.score_holder.clone()?
                }
                _ => return None,
            },
            _ => return None,
        };
        let objective = v["score"].as_str()?;
        if !level.objectives.iter().any(|o| o == objective) {
            return Some(0.0);
        }
        let Some(value) = level
            .scores
            .iter()
            .find(|(h, o, _)| h == &holder && o == objective)
            .map(|(_, _, value)| *value)
        else {
            return Some(0.0);
        };
        let scale = v["scale"].as_f64().unwrap_or(1.0) as f32;
        Some(value as f32 * scale)
    }
    /// `IntRange.test`: `value` within the range's min and max number
    /// providers (inclusive), drawn in vanilla's `min` then `max` order.
    fn int_range_test(&mut self, range: &Value, value: i32) -> bool {
        match range {
            Value::Number(_) => int_value(range).is_some_and(|n| i64::from(value) == n),
            Value::Object(o) => {
                let min = o.get("min").filter(|v| !v.is_null());
                let max = o.get("max").filter(|v| !v.is_null());
                match (min, max) {
                    (Some(min), Some(max)) => {
                        let min = self.int(min);
                        if value < min {
                            false
                        } else {
                            value <= self.int(max)
                        }
                    }
                    (Some(min), None) => value >= self.int(min),
                    (None, Some(max)) => value <= self.int(max),
                    (None, None) => true,
                }
            }
            _ => false,
        }
    }
    /// `EntityHasScoreCondition.hasScore`: the holder has a score in an
    /// objective that exists, and its value is inside `range`.
    fn entity_has_score(
        &mut self,
        level: &NativeLootLevel,
        holder: &str,
        objective: &str,
        range: &Value,
    ) -> bool {
        if !level.objectives.iter().any(|o| o == objective) {
            return false;
        }
        let Some(value) = level
            .scores
            .iter()
            .find(|(h, o, _)| h == holder && o == objective)
            .map(|(_, _, value)| *value)
        else {
            return false;
        };
        self.int_range_test(range, value)
    }
    /// A number provider. An unknown type gives 0, as in items.rs `number`
    /// (a data pack's typo yields nothing rather than a full roll).
    fn int(&mut self, v: &Value) -> i32 {
        match v {
            Value::Number(_) => int_value(v).unwrap_or(0) as i32,
            Value::Object(_) => match v["type"].as_str().unwrap_or("") {
                "minecraft:constant" => self.int(&v["value"]),
                "minecraft:uniform" => {
                    let min = self.int(&v["min"]);
                    let max = self.int(&v["max"]);
                    next_int(&mut self.random, min, max)
                }
                "minecraft:binomial" => {
                    let n = self.int(&v["n"]);
                    let p = self.float(&v["p"]);
                    (0..n).filter(|_| self.random.next_float() < p).count() as i32
                }
                // NumberProvider.getInt's default: Math.round(getFloat).
                "minecraft:score" => {
                    let x = self.score_number(v).unwrap_or(0.0);
                    if x.is_nan() {
                        0
                    } else {
                        (f64::from(x) + 0.5).floor() as i32
                    }
                }
                "minecraft:storage" => self.storage_number(v).map_or(0, |(_, int)| int),
                _ => 0,
            },
            _ => 0,
        }
    }
    fn float(&mut self, v: &Value) -> f32 {
        match v {
            Value::Number(n) => n.as_f64().unwrap_or(0.) as f32,
            Value::Object(_) => match v["type"].as_str().unwrap_or("") {
                "minecraft:constant" => self.float(&v["value"]),
                "minecraft:uniform" => {
                    let min = self.float(&v["min"]);
                    let max = self.float(&v["max"]);
                    if min >= max {
                        min
                    } else {
                        self.random.next_float() * (max - min) + min
                    }
                }
                "minecraft:score" => self.score_number(v).unwrap_or(0.0),
                "minecraft:storage" => self.storage_number(v).map_or(0.0, |(float, _)| float),
                _ => 0.,
            },
            _ => 0.,
        }
    }
    /// Pool, entry, and modifier codecs store their conditions as lists in
    /// 1.21.5. Keep accepting the singular shape used by older packs.
    fn conditions_pass(&mut self, value: &Value) -> bool {
        if let Some(conditions) = value["conditions"].as_array() {
            conditions.iter().all(|condition| self.condition(condition))
        } else if !value["condition"].is_null() {
            self.condition(&value["condition"])
        } else {
            true
        }
    }
    fn condition(&mut self, c: &Value) -> bool {
        let data = self.data;
        match c {
            Value::Null => true,
            Value::Array(list) => list.iter().all(|c| self.condition(c)),
            Value::String(id) => match data.predicates.get(id) {
                Some(p) => self.condition(p),
                None => false,
            },
            Value::Object(_) => match c["type"].as_str().unwrap_or("") {
                "minecraft:inverted" => !self.condition(&c["term"]),
                "minecraft:all_of" => c["terms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .all(|t| self.condition(t)),
                "minecraft:any_of" => c["terms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|t| self.condition(t)),
                "minecraft:entity_properties" if self.entity.is_some() => {
                    let target = self.target(c["entity"].as_str().unwrap_or("this"));
                    c["predicate"].is_null() || self.entity_matches(&c["predicate"], target)
                }
                // FishingHookPredicate: the only entity property a hook has.
                "minecraft:entity_properties" => {
                    let predicate = &c["predicate"];
                    let fishing = &predicate["minecraft:type_specific/fishing_hook"];
                    let only_hook = predicate.as_object().is_some_and(|o| o.len() == 1);
                    match self.open_water {
                        Some(open) if only_hook && fishing.is_object() => fishing["in_open_water"]
                            .as_bool()
                            .is_none_or(|want| want == open),
                        _ => false,
                    }
                }
                "minecraft:killed_by_player" => self.entity.is_some_and(|p| p.player.is_some()),
                // EntityHasScoreCondition.test: every score entry of the target
                // entity holds against its IntRange.
                "minecraft:entity_scores" => {
                    let Some(holder) = self
                        .target(c["entity"].as_str().unwrap_or("this"))
                        .and_then(|e| e.score_holder.clone())
                    else {
                        return false;
                    };
                    let Some(scores) = c["scores"].as_object() else {
                        return false;
                    };
                    let place = current_native_loot_place();
                    let Some(level) = place.as_ref().and_then(|p| p.level.as_ref()) else {
                        return false;
                    };
                    scores.iter().all(|(objective, range)| {
                        self.entity_has_score(level, &holder, objective, range)
                    })
                }
                // TimeCheck.test: Level.getDayTime modulo `period` when present,
                // cast to int, tested against the value range.
                "minecraft:time_check" => {
                    let place = current_native_loot_place();
                    let Some(level) = place.as_ref().and_then(|p| p.level.as_ref()) else {
                        return false;
                    };
                    let mut time = level.day_time;
                    if let Some(period) = int_value(&c["period"]) {
                        if period == 0 {
                            return false;
                        }
                        time %= period;
                    }
                    self.int_range_test(&c["value"], time as i32)
                }
                "minecraft:random_chance_with_enchanted_bonus" => {
                    let level = self.living_attacker().map_or(0, |a| {
                        data.enchantment_level(c["enchantment"].as_str().unwrap_or(""), a)
                    });
                    let chance = if level > 0 {
                        level_value(&c["enchanted_chance"], level)
                    } else {
                        c["unenchanted_chance"].as_f64().unwrap_or(0.) as f32
                    };
                    self.random.next_float() < chance
                }
                // DamageSourcePredicate (false without a damage source).
                "minecraft:damage_source_properties" => {
                    let Some(damage) = self.entity.and_then(|p| p.damage.as_ref()) else {
                        return false;
                    };
                    let p = &c["predicate"];
                    // `DamageSourcePredicate.matches`: every `TagPredicate` tests the damage
                    // type against a TAG (`TagKey.codec`: `"id": "minecraft:is_lightning"`, no
                    // `#`; a leading `#` is tolerated for pack files that write one).
                    let tags_ok = p["tags"].as_array().into_iter().flatten().all(|t| {
                        let id = t["id"].as_str().unwrap_or("").trim_start_matches('#');
                        let has = data.in_tag("damage_type", id, &damage.kind);
                        has == t["expected"].as_bool().unwrap_or(false)
                    });
                    tags_ok
                        && (p["direct_entity"].is_null()
                            || self.entity_matches(&p["direct_entity"], damage.direct.as_ref()))
                        && (p["source_entity"].is_null()
                            || self.entity_matches(&p["source_entity"], damage.source.as_ref()))
                        && p["is_direct"].as_bool().is_none_or(|want| {
                            let direct = match (&damage.source, &damage.direct) {
                                (Some(a), Some(b)) => a.kind == b.kind,
                                (None, None) => true,
                                _ => false,
                            };
                            direct == want
                        })
                }
                "minecraft:random_chance" => {
                    let chance = self.float(&c["chance"]);
                    self.random.next_float() < chance
                }
                "minecraft:location_check" => {
                    let Some(biome) = self.biome else {
                        return false;
                    };
                    // `LocationPredicate.biomes`: a HolderSet, so a `#tag`
                    // (the loot data's biome tags, packs included), an id or
                    // a list of ids.
                    match &c["predicate"]["biomes"] {
                        Value::Null => true,
                        set => data
                            .holder_set("worldgen/biome", set)
                            .iter()
                            .any(|b| b == biome),
                    }
                }
                // A mod's own kind: the hook answers; a bare type name is
                // minecraft's own and an unknown one fails.
                k if k.contains(':') && !k.starts_with("minecraft:") => {
                    let mut holds = false;
                    native_loot_condition(k, c, &self.native_ctx(), &mut holds);
                    holds
                }
                // An unknown type fails, as in items.rs `condition`.
                _ => false,
            },
            _ => false,
        }
    }
    /// An item modifier (typed object, inline list or registry reference).
    fn modify(&mut self, m: &Value, stack: LootStack) -> LootStack {
        let data = self.data;
        match m {
            Value::Null => stack,
            Value::Array(list) => list.iter().fold(stack, |s, f| self.modify(f, s)),
            Value::String(id) => match data.modifiers.get(id) {
                Some(f) => self.modify(f, stack),
                None => stack,
            },
            Value::Object(_) => {
                if !self.conditions_pass(m) {
                    return stack;
                }
                self.run(m, stack)
            }
            _ => stack,
        }
    }
    /// The context a mod's own loot kinds see: drawn lazily, only when
    /// the table has a mod's kind, so the random stays untouched without.
    fn native_ctx(&mut self) -> NativeLootContext<'_> {
        let seed = self.random.next_long();
        NativeLootContext {
            entity: self.entity.map(|e| &e.this),
            damage: self.entity.and_then(|e| e.damage.as_ref()),
            player: self.entity.and_then(|e| e.player.as_ref()),
            tool: None, // The tool is not in this engine's context.
            block: None,
            luck: self.luck,
            biome: self.biome,
            seed,
            place: current_native_loot_place(),
        }
    }
    /// The NBT source named by an `NbtProvider` codec (`ContextNbtProvider`
    /// from an entity target's saved data, or the inline target string).
    /// Command storage and block-entity NBT are not in this engine's context.
    fn nbt_provider(&self, provider: &Value) -> Option<Value> {
        let target = |name: &str| -> Option<Value> {
            if name == "block_entity" {
                return None;
            }
            self.target(name).and_then(|entity| entity.nbt.clone())
        };
        match provider {
            Value::String(name) => target(name),
            Value::Object(obj) => match obj.get("type").and_then(Value::as_str).unwrap_or("") {
                "minecraft:context" | "context" => {
                    target(obj.get("target").and_then(Value::as_str).unwrap_or(""))
                }
                _ => None,
            },
            _ => None,
        }
    }
    /// `CopyCustomDataFunction.run` and `CopyOperation.apply`: copy paths from
    /// the source NBT into the stack's `minecraft:custom_data` component.
    fn copy_custom_data(&self, stack: &mut LootStack, f: &Value) {
        let Some(source) = self.nbt_provider(&f["source"]) else {
            return;
        };
        let mut target = stack_component(stack, "minecraft:custom_data")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if !target.is_object() {
            return;
        }
        let mut changed = false;
        for op in f["ops"].as_array().into_iter().flatten() {
            let Ok(source_path) = parse_nbt_path(op["source"].as_str().unwrap_or("")) else {
                continue;
            };
            let Ok(target_path) = parse_nbt_path(op["target"].as_str().unwrap_or("")) else {
                continue;
            };
            let values = nbt_path_get(&source, &source_path);
            if values.is_empty() {
                continue;
            }
            match op["op"].as_str().unwrap_or("replace") {
                "replace" => {
                    if let Some(value) = values.last() {
                        nbt_path_set(&mut target, &target_path, value);
                        changed = true;
                    }
                }
                "append" => {
                    with_path_mut(&mut target, &target_path, &json!([]), &mut |node| {
                        if let Some(list) = node.as_array_mut() {
                            for value in &values {
                                if let Some(source) = value.as_array() {
                                    list.extend(source.iter().cloned());
                                }
                            }
                        }
                    });
                    changed = true;
                }
                "merge" => {
                    with_path_mut(&mut target, &target_path, &json!({}), &mut |node| {
                        if let Some(obj) = node.as_object_mut() {
                            for value in &values {
                                if let Some(source) = value.as_object() {
                                    merge_json_objects(obj, source);
                                }
                            }
                        }
                    });
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            if target.as_object().is_some_and(|obj| obj.is_empty()) {
                remove_stack_component(stack, "minecraft:custom_data");
            } else {
                set_stack_component(stack, "minecraft:custom_data", target);
            }
        }
    }
    /// `ItemStack.getMaxStackSize` for a `LootStack`: its own
    /// `max_stack_size` component, else the item's default.
    fn max_stack_for(&self, stack: &LootStack) -> i32 {
        stack_component(stack, "minecraft:max_stack_size")
            .and_then(int_value)
            .map(|v| v.clamp(1, 99) as i32)
            .unwrap_or_else(|| self.data.facts(&stack.item).max_stack.max(1))
    }
    /// `BundleContents.getWeight` for one stack.
    fn bundle_item_weight(&self, stack: &LootStack) -> Option<crate::bundle_weight::Fraction> {
        if let Some(bundle) = stack_component(stack, "minecraft:bundle_contents") {
            let mut total = crate::bundle_weight::Fraction::ZERO;
            for item in bundle.as_array().into_iter().flatten() {
                let Some(inner) = loot_stack_from_item_json(item) else {
                    continue;
                };
                let weight = self.bundle_item_weight(&inner)?;
                let count =
                    crate::bundle_weight::Fraction::new(inner.get_count().max(1), 1).ok()?;
                let scaled = weight.checked_multiply(count).ok()?;
                total = total.checked_add(scaled).ok()?;
            }
            return crate::bundle_weight::Fraction::new(1, 16)
                .ok()?
                .checked_add(total)
                .ok();
        }
        if stack_component(stack, "minecraft:bees")
            .and_then(Value::as_array)
            .is_some_and(|bees| !bees.is_empty())
        {
            return Some(crate::bundle_weight::Fraction::ONE);
        }
        crate::bundle_weight::Fraction::new(1, self.max_stack_for(stack).max(1)).ok()
    }
    /// `BundleContents.Mutable.tryInsert` over a list of generated stacks:
    /// each inserted stack joins an equal stack and moves to the front, or
    /// splits off as much as fits under the bundle's weight limit of one.
    fn bundle_pack(&self, items: &[LootStack]) -> Vec<LootStack> {
        use crate::bundle_weight::Fraction;
        let mut out: Vec<LootStack> = Vec::new();
        let mut weight = Fraction::ZERO;
        let same = |a: &LootStack, b: &LootStack| {
            if a.item != b.item {
                return false;
            }
            let mut x = loot_stack_item_json(a);
            let mut y = loot_stack_item_json(b);
            if let (Some(xo), Some(yo)) = (x.as_object_mut(), y.as_object_mut()) {
                xo.remove("count");
                yo.remove("count");
            }
            x == y
        };
        for item in items {
            if item.is_empty() || item.item.ends_with("_shulker_box") {
                continue;
            }
            let Some(item_weight) = self.bundle_item_weight(item) else {
                continue;
            };
            let negative = Fraction::new(-weight.numerator(), weight.denominator());
            let Ok(negative) = negative else { break };
            let Ok(remaining) = Fraction::ONE.checked_add(negative) else {
                break;
            };
            if remaining.numerator() <= 0 {
                break;
            }
            let numerator = i64::from(remaining.numerator()) * i64::from(item_weight.denominator());
            let denominator =
                i64::from(remaining.denominator()) * i64::from(item_weight.numerator());
            if denominator == 0 {
                continue;
            }
            let max_add = numerator / denominator;
            let add = i64::from(item.count).min(max_add);
            if add <= 0 {
                continue;
            }
            let Ok(count) = Fraction::new(add as i32, 1) else {
                continue;
            };
            let Ok(added) = item_weight.checked_multiply(count) else {
                continue;
            };
            let Ok(next_weight) = weight.checked_add(added) else {
                break;
            };
            weight = next_weight;
            if let Some(pos) = out.iter().position(|existing| same(existing, item)) {
                let mut existing = out.remove(pos);
                existing.count += add as i32;
                out.insert(0, existing);
            } else {
                let mut part = item.clone();
                part.count = add as i32;
                out.insert(0, part);
            }
        }
        out
    }
    /// `ContainerComponentManipulator.setContents` for the three 1.21.5
    /// manipulators (`container`, `bundle_contents`, `charged_projectiles`).
    fn set_container_contents(
        &self,
        stack: &mut LootStack,
        component: &str,
        items: Vec<LootStack>,
    ) {
        match component {
            "minecraft:container" => {
                let last = items.iter().rposition(|item| !item.is_empty());
                let list = match last {
                    Some(last) => items[..=last]
                        .iter()
                        .enumerate()
                        .filter_map(|(slot, item)| {
                            (!item.is_empty())
                                .then(|| json!({"slot": slot, "item": loot_stack_item_json(item)}))
                        })
                        .collect(),
                    None => Vec::new(),
                };
                set_stack_component(stack, component, Value::Array(list));
            }
            "minecraft:bundle_contents" => {
                let list: Vec<Value> = self
                    .bundle_pack(&items)
                    .iter()
                    .map(loot_stack_item_json)
                    .collect();
                set_stack_component(stack, component, Value::Array(list));
            }
            "minecraft:charged_projectiles" => {
                let list: Vec<Value> = items
                    .iter()
                    .filter(|item| !item.is_empty())
                    .map(loot_stack_item_json)
                    .collect();
                set_stack_component(stack, component, Value::Array(list));
            }
            _ => {}
        }
    }
    /// `ContainerComponentManipulator.modifyItems`: apply `modifier` to each
    /// non-empty item in a container component and clamp the result to its
    /// max stack size.
    fn modify_container_contents(
        &mut self,
        stack: &mut LootStack,
        component: &str,
        modifier: &Value,
    ) {
        let Some(slots) = container_items(stack, component) else {
            return;
        };
        let modify_one = |this: &mut Self, mut item: LootStack| -> Option<LootStack> {
            if item.is_empty() {
                return None;
            }
            item = this.modify(modifier, item);
            if item.is_empty() {
                return None;
            }
            let max = this.max_stack_for(&item).max(1);
            if item.count > max {
                item.count = max;
            }
            Some(item)
        };
        if component == "minecraft:container" {
            let mut slots = slots;
            for slot in slots.iter_mut() {
                if let Some(item) = slot.take() {
                    *slot = modify_one(self, item);
                }
            }
            let list = slots
                .iter()
                .enumerate()
                .filter_map(|(index, slot)| {
                    slot.as_ref()
                        .filter(|item| !item.is_empty())
                        .map(|item| json!({"slot": index, "item": loot_stack_item_json(item)}))
                })
                .collect();
            set_stack_component(stack, component, Value::Array(list));
        } else {
            let items: Vec<LootStack> = slots
                .into_iter()
                .flatten()
                .filter_map(|item| modify_one(self, item))
                .collect();
            self.set_container_contents(stack, component, items);
        }
    }
    /// `SetAttributesFunction.updateModifiers`: pick one slot group per
    /// modifier (in random order as vanilla), evaluate its amount and add the
    /// modifier entry to `minecraft:attribute_modifiers`.
    fn add_attribute_modifiers(&mut self, stack: &mut LootStack, f: &Value) {
        let replace = f["replace"].as_bool().unwrap_or(true);
        let mut entries: Vec<Value> = if replace {
            Vec::new()
        } else {
            let existing = stack_component(stack, "minecraft:attribute_modifiers")
                .and_then(Value::as_array)
                .cloned()
                .or_else(|| {
                    self.data
                        .item_attribute_modifiers
                        .get(&stack.item)
                        .and_then(Value::as_array)
                        .cloned()
                })
                .unwrap_or_default();
            existing
        };
        for modifier in f["modifiers"].as_array().into_iter().flatten() {
            let Some(attribute) = modifier
                .get("attribute")
                .or_else(|| modifier.get("type"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            let id = modifier.get("id").and_then(Value::as_str).unwrap_or("");
            let operation = modifier
                .get("operation")
                .and_then(Value::as_str)
                .unwrap_or("add_value");
            let slots: Vec<&str> = match &modifier["slot"] {
                Value::String(slot) => vec![slot.as_str()],
                Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
                _ => vec!["any"],
            };
            if slots.is_empty() {
                continue;
            }
            let picked = self.random.next_int_bound(slots.len() as i32).unwrap_or(0) as usize;
            let slot = slots[picked.min(slots.len() - 1)];
            let amount = self.float(&modifier["amount"]);
            entries.retain(|entry| {
                !(entry["type"].as_str() == Some(attribute) && entry["id"].as_str() == Some(id))
            });
            entries.push(json!({
                "type": attribute,
                "id": id,
                "amount": amount,
                "operation": operation,
                "slot": slot,
            }));
        }
        set_stack_component(
            stack,
            "minecraft:attribute_modifiers",
            Value::Array(entries),
        );
    }
    fn run(&mut self, f: &Value, mut stack: LootStack) -> LootStack {
        let data = self.data;
        match f["type"].as_str().unwrap_or("") {
            "minecraft:sequence" => {
                for function in f["functions"].as_array().into_iter().flatten() {
                    stack = self.modify(function, stack);
                }
            }
            "minecraft:set_count" => {
                let base = if f["add"].as_bool() == Some(true) {
                    stack.get_count()
                } else {
                    0
                };
                stack.count = base + self.int(&f["count"]);
            }
            "minecraft:limit_count" => {
                let limit = &f["limit"];
                let mut count = stack.get_count();
                if let Some(min) = int_value(&limit["min"]) {
                    count = count.max(min as i32);
                }
                if let Some(max) = int_value(&limit["max"]) {
                    count = count.min(max as i32);
                }
                stack.count = count;
            }
            "minecraft:set_damage" => {
                let max = data.facts(&stack.item).max_damage;
                if max > 0 {
                    let base = if f["add"].as_bool() == Some(true) {
                        1. - stack.damage as f32 / max as f32
                    } else {
                        0.
                    };
                    let pct = 1. - (self.float(&f["damage"]) + base).clamp(0., 1.);
                    stack.damage = (pct * max as f32).floor() as i32;
                }
            }
            "minecraft:enchant_randomly" => {
                let book = stack.item == "minecraft:book";
                let check = !book && f["only_compatible"].as_bool().unwrap_or(true);
                let options: Vec<usize> = match f.get("options") {
                    Some(o) => data
                        .holder_set("enchantment", o)
                        .iter()
                        .filter_map(|n| data.enchantments.iter().position(|e| &e.name == n))
                        .collect(),
                    None => (0..data.enchantments.len()).collect(),
                };
                let options: Vec<usize> = options
                    .into_iter()
                    .filter(|&i| {
                        !check || data.item_in(&stack.item, &data.enchantments[i].supported)
                    })
                    .collect();
                if !options.is_empty() {
                    let pick = self
                        .random
                        .next_int_bound(options.len() as i32)
                        .unwrap_or(0) as usize;
                    let e = &data.enchantments[options[pick]];
                    let level = next_int(&mut self.random, 1, e.max_level);
                    if book {
                        stack.item = "minecraft:enchanted_book".into();
                    }
                    enchant(&mut stack, &e.name, level);
                }
            }
            "minecraft:enchant_with_levels" => {
                let cost = self.int(&f["levels"]);
                let source: Vec<usize> = match f.get("options") {
                    Some(o) => data
                        .holder_set("enchantment", o)
                        .iter()
                        .filter_map(|n| data.enchantments.iter().position(|e| &e.name == n))
                        .collect(),
                    None => (0..data.enchantments.len()).collect(),
                };
                let chosen = self.select_enchantments(&stack.item, cost, &source);
                if stack.item == "minecraft:book" {
                    stack.item = "minecraft:enchanted_book".into();
                }
                for (i, level) in chosen {
                    enchant(&mut stack, &data.enchantments[i].name, level);
                }
            }
            "minecraft:set_enchantments" => {
                if let Some(map) = f["enchantments"].as_object() {
                    if stack.item == "minecraft:book" {
                        stack.item = "minecraft:enchanted_book".into();
                    }
                    for (name, level) in map {
                        let level = self.int(level);
                        enchant(&mut stack, name, level);
                    }
                }
            }
            "minecraft:set_potion" => stack.potion = f["id"].as_str().map(str::to_owned),
            "minecraft:set_stew_effect" => {
                let effects = f["effects"].as_array().cloned().unwrap_or_default();
                if stack.item == "minecraft:suspicious_stew" && !effects.is_empty() {
                    let pick = self
                        .random
                        .next_int_bound(effects.len() as i32)
                        .unwrap_or(0) as usize;
                    let effect = effects[pick]["type"].as_str().unwrap_or("");
                    let mut duration = self.int(&effects[pick]["duration"]);
                    // Seconds, unless the effect is instantaneous.
                    if !is_instantaneous(effect) {
                        duration *= 20;
                    }
                    // SuspiciousStewEffects.withEffectAdded
                    stack.stew_effects.push((effect.to_owned(), duration));
                }
            }
            "minecraft:set_ominous_bottle_amplifier" => {
                stack.ominous_amplifier = Some(self.int(&f["amplifier"]));
            }
            // SetInstrumentFunction: `options.getRandomElement(random)` becomes the item's
            // `instrument` component (a goat horn's tune).
            "minecraft:set_instrument" => {
                let options = data.holder_set("instrument", &f["options"]);
                if !options.is_empty() {
                    let pick = self
                        .random
                        .next_int_bound(options.len() as i32)
                        .unwrap_or(0) as usize;
                    stack
                        .components
                        .retain(|(k, _)| k != "minecraft:instrument");
                    stack.components.push((
                        "minecraft:instrument".to_owned(),
                        Value::String(options[pick].clone()),
                    ));
                }
            }
            "minecraft:set_item" => {
                if let Some(item) = f["item"].as_str() {
                    stack.item = item.to_owned();
                }
            }
            // ExplorationMapFunction needs an origin; with one, the map is
            // taken as found here and the game runs the structure search
            // (it drops the map when nothing is found, as the filtered
            // map_id check after it would).
            "minecraft:exploration_map" => {
                stack.map = self.biome.is_some();
                if stack.map {
                    stack.exploration = Some(Box::new(ExplorationMap::from_json(f)));
                }
            }
            "minecraft:filtered" => {
                let pass = self.item_matches(&f["item_filter"], &stack);
                let branch = if pass { &f["on_pass"] } else { &f["on_fail"] };
                stack = self.modify(branch, stack);
            }
            "minecraft:discard" => stack.count = 0,
            "minecraft:enchanted_count_increase" => {
                if let Some(attacker) = self.living_attacker() {
                    let level =
                        data.enchantment_level(f["enchantment"].as_str().unwrap_or(""), attacker);
                    if level != 0 {
                        let addition = level as f32 * self.float(&f["count"]);
                        // ItemStack.grow(Math.round(addition)).
                        stack.count = stack.get_count() + (addition + 0.5).floor() as i32;
                        let limit = int_value(&f["limit"]).unwrap_or(0) as i32;
                        if limit > 0 && !stack.is_empty() && stack.count > limit {
                            stack.count = limit;
                        }
                    }
                }
            }
            "minecraft:furnace_smelt" => {
                if !stack.is_empty()
                    && let Some((_, result, count)) = data
                        .smelting
                        .iter()
                        .find(|(ingredient, _, _)| data.item_in(&stack.item, ingredient))
                {
                    let input = if f["use_input_count"].as_bool().unwrap_or(true) {
                        stack.count
                    } else {
                        1
                    };
                    let mut smelted = LootStack::new(result);
                    smelted.count = (input * count).min(data.facts(result).max_stack);
                    stack = smelted;
                }
            }
            // SetNameFunction: the component the target names (custom_name by
            // default). The entity-resolved selectors and scores are not
            // modelled; no table uses `entity`.
            "minecraft:set_name" if !f["name"].is_null() => {
                let target = f["target"].as_str().unwrap_or("custom_name");
                let id = format!("minecraft:{target}");
                stack.names.retain(|(k, _)| *k != id);
                stack.names.push((id, f["name"].clone()));
            }
            // SetComponentsFunction: the patch's components, applied when the
            // stack becomes an item (trim on worn armour, see `mobs::finalize`).
            "minecraft:set_components" => {
                for (id, value) in f["components"].as_object().into_iter().flatten() {
                    stack.components.retain(|(k, _)| k != id);
                    stack.components.push((id.clone(), value.clone()));
                }
            }
            // SetWrittenBookPagesFunction: pages through the list operation,
            // resolved reset to false (WrittenBookContent.withReplacedPages).
            "minecraft:set_written_book_pages" => {
                let mut book = written_book_component(&stack);
                let old = book
                    .get("pages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let new = f
                    .get("pages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let pages = apply_list_operation(f, &old, new);
                if let Value::Object(o) = &mut book {
                    o.insert("pages".into(), Value::Array(pages));
                    o.insert("resolved".into(), Value::Bool(false));
                }
                set_written_book_component(&mut stack, book);
            }
            // SetWritableBookPagesFunction: pages through the list operation,
            // with the 100-page limit (`ListOperation.codec(100)` and
            // `WritableBookContent.withReplacedPages`).
            "minecraft:set_writable_book_pages" => {
                let mut book = writable_book_component(&stack);
                let old = book
                    .get("pages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let new = f
                    .get("pages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let pages = apply_list_operation_bounded(f, &old, new, 100);
                if let Value::Object(o) = &mut book {
                    o.insert("pages".into(), Value::Array(pages));
                }
                set_writable_book_component(&mut stack, book);
            }
            // SetBookCoverFunction: the named title, author or generation.
            "minecraft:set_book_cover" => {
                let mut book = written_book_component(&stack);
                if let Value::Object(o) = &mut book {
                    if let Some(title) = f.get("title") {
                        o.insert("title".into(), title.clone());
                    }
                    if let Some(author) = f.get("author") {
                        o.insert("author".into(), author.clone());
                    }
                    if let Some(generation) = f.get("generation") {
                        o.insert("generation".into(), generation.clone());
                    }
                }
                set_written_book_component(&mut stack, book);
            }
            // CopyNameFunction: copy the named source entity's CUSTOM_NAME.
            "minecraft:copy_name" => {
                let source = f["source"].as_str().unwrap_or("this");
                let target = match source {
                    "this" => self.target("this"),
                    "attacking_entity" => self.target("attacker"),
                    "last_damage_player" => self.target("attacking_player"),
                    _ => None,
                };
                if let Some(entity) = target {
                    remove_stack_component(&mut stack, "minecraft:custom_name");
                    if let Some(name) = &entity.custom_name {
                        stack
                            .names
                            .push(("minecraft:custom_name".into(), name.clone()));
                    }
                }
            }
            // FillPlayerHead: a player head takes the Player's profile.
            "minecraft:fill_player_head" => {
                if stack.item == "minecraft:player_head"
                    && let Some(entity) = self.target(f["entity"].as_str().unwrap_or("this"))
                    && entity.kind == "minecraft:player"
                    && let Some(profile) = &entity.profile
                {
                    set_stack_component(&mut stack, "minecraft:profile", profile.clone());
                }
            }
            // CopyCustomDataFunction: copy NBT paths into CUSTOM_DATA.
            "minecraft:copy_custom_data" => self.copy_custom_data(&mut stack, f),
            // ModifyContainerContents: a loot function over each non-empty
            // item of a container component.
            "minecraft:modify_contents" => {
                if !stack.is_empty() {
                    let raw = f["component"].as_str().unwrap_or("");
                    let component = if raw.contains(':') {
                        raw.to_owned()
                    } else {
                        format!("minecraft:{raw}")
                    };
                    self.modify_container_contents(&mut stack, &component, &f["modifier"]);
                }
            }
            // SetAttributesFunction: pick slot groups, evaluate amounts and
            // replace or extend ATTRIBUTE_MODIFIERS.
            "minecraft:set_attributes" => self.add_attribute_modifiers(&mut stack, f),
            // SetBannerPatternFunction: set or append BANNER_PATTERNS layers.
            "minecraft:set_banner_pattern" => {
                let mut list = if f["append"].as_bool().unwrap_or(false) {
                    stack_component(&stack, "minecraft:banner_patterns")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                list.extend(f["patterns"].as_array().into_iter().flatten().cloned());
                set_stack_component(&mut stack, "minecraft:banner_patterns", Value::Array(list));
            }
            // SetContainerContents: expand the entries with the pools'
            // expansion and stack splitter, then write the component.
            "minecraft:set_contents" => {
                if !stack.is_empty() {
                    let raw = f["component"].as_str().unwrap_or("");
                    let component = if raw.contains(':') {
                        raw.to_owned()
                    } else {
                        format!("minecraft:{raw}")
                    };
                    let mut generated = Vec::new();
                    for entry in f["entries"].as_array().into_iter().flatten() {
                        let mut choices = Vec::new();
                        self.expand(entry, &mut choices);
                        for choice in choices {
                            let mut produced = Vec::new();
                            self.create(&choice, &mut |_, stack| produced.push(stack));
                            for item in produced {
                                self.data.split(item, &mut generated);
                            }
                        }
                    }
                    self.set_container_contents(&mut stack, &component, generated);
                }
            }
            // SetContainerLootTable: the item carries a seeded container loot
            // table reference (CONTAINER_LOOT).
            "minecraft:set_loot_table" => {
                if !stack.is_empty() {
                    let name = f["name"].as_str().unwrap_or("");
                    let seed = int_value(&f["seed"]).unwrap_or(0);
                    let mut value = Map::new();
                    value.insert("loot_table".into(), Value::String(name.to_owned()));
                    if seed != 0 {
                        value.insert("seed".into(), Value::from(seed));
                    }
                    set_stack_component(
                        &mut stack,
                        "minecraft:container_loot",
                        Value::Object(value),
                    );
                }
            }
            // SetCustomModelDataFunction: each list operation updates one of
            // the four CUSTOM_MODEL_DATA lists.
            "minecraft:set_custom_model_data" => {
                let old = stack_component(&stack, "minecraft:custom_model_data")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let mut floats: Vec<Value> = old
                    .get("floats")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut flags: Vec<Value> = old
                    .get("flags")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut strings: Vec<Value> = old
                    .get("strings")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut colors: Vec<Value> = old
                    .get("colors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if let Some(standalone) = f.get("floats").filter(|v| !v.is_null()) {
                    let values: Vec<Value> = standalone["values"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|value| Value::from(self.float(value)))
                        .collect();
                    floats = apply_list_operation(standalone, &floats, values);
                }
                if let Some(standalone) = f.get("flags").filter(|v| !v.is_null()) {
                    let values: Vec<Value> = standalone["values"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|value| Value::Bool(value.as_bool().unwrap_or(false)))
                        .collect();
                    flags = apply_list_operation(standalone, &flags, values);
                }
                if let Some(standalone) = f.get("strings").filter(|v| !v.is_null()) {
                    let values: Vec<Value> = standalone["values"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|value| Value::String(value.as_str().unwrap_or("").to_owned()))
                        .collect();
                    strings = apply_list_operation(standalone, &strings, values);
                }
                if let Some(standalone) = f.get("colors").filter(|v| !v.is_null()) {
                    let values: Vec<Value> = standalone["values"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|value| Value::from(self.int(value)))
                        .collect();
                    colors = apply_list_operation(standalone, &colors, values);
                }
                let mut value = Map::new();
                if !floats.is_empty() {
                    value.insert("floats".into(), Value::Array(floats));
                }
                if !flags.is_empty() {
                    value.insert("flags".into(), Value::Array(flags));
                }
                if !strings.is_empty() {
                    value.insert("strings".into(), Value::Array(strings));
                }
                if !colors.is_empty() {
                    value.insert("colors".into(), Value::Array(colors));
                }
                set_stack_component(
                    &mut stack,
                    "minecraft:custom_model_data",
                    Value::Object(value),
                );
            }
            // SetFireworkExplosionFunction: update the FIREWORK_EXPLOSION
            // component, keeping fields the function does not name.
            "minecraft:set_firework_explosion" => {
                let old = stack_component(&stack, "minecraft:firework_explosion")
                    .cloned()
                    .unwrap_or_else(|| json!({"shape": "small_ball"}));
                let mut shape = old["shape"].as_str().unwrap_or("small_ball").to_owned();
                let mut colors: Vec<Value> = old
                    .get("colors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut fade: Vec<Value> = old
                    .get("fade_colors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut trail = old
                    .get("has_trail")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut twinkle = old
                    .get("has_twinkle")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(value) = f.get("shape").and_then(Value::as_str) {
                    shape = value.to_owned();
                }
                if let Some(list) = f.get("colors").and_then(Value::as_array) {
                    colors = list
                        .iter()
                        .map(|value| Value::from(int_value(value).unwrap_or(0) as i32))
                        .collect();
                }
                if let Some(list) = f.get("fade_colors").and_then(Value::as_array) {
                    fade = list
                        .iter()
                        .map(|value| Value::from(int_value(value).unwrap_or(0) as i32))
                        .collect();
                }
                if let Some(value) = f.get("trail").and_then(Value::as_bool) {
                    trail = value;
                }
                if let Some(value) = f.get("twinkle").and_then(Value::as_bool) {
                    twinkle = value;
                }
                let mut value = Map::new();
                value.insert("shape".into(), Value::String(shape));
                if !colors.is_empty() {
                    value.insert("colors".into(), Value::Array(colors));
                }
                if !fade.is_empty() {
                    value.insert("fade_colors".into(), Value::Array(fade));
                }
                if trail {
                    value.insert("has_trail".into(), Value::Bool(true));
                }
                if twinkle {
                    value.insert("has_twinkle".into(), Value::Bool(true));
                }
                set_stack_component(
                    &mut stack,
                    "minecraft:firework_explosion",
                    Value::Object(value),
                );
            }
            // SetFireworksFunction: update FIREWORKS flight duration and the
            // explosions list operation, keeping un-named fields.
            "minecraft:set_fireworks" => {
                let old = stack_component(&stack, "minecraft:fireworks")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let mut flight = old
                    .get("flight_duration")
                    .and_then(int_value)
                    .unwrap_or(0)
                    .clamp(0, 255);
                let mut explosions: Vec<Value> = old
                    .get("explosions")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if let Some(value) = f.get("flight_duration").filter(|v| !v.is_null()) {
                    flight = int_value(value).unwrap_or(0).clamp(0, 255);
                }
                if let Some(standalone) = f.get("explosions").filter(|v| !v.is_null()) {
                    let values: Vec<Value> =
                        standalone["values"].as_array().cloned().unwrap_or_default();
                    explosions = apply_list_operation(standalone, &explosions, values);
                    if explosions.len() > 256 {
                        explosions.truncate(256);
                    }
                }
                let mut value = Map::new();
                if flight != 0 {
                    value.insert("flight_duration".into(), Value::from(flight));
                }
                if !explosions.is_empty() {
                    value.insert("explosions".into(), Value::Array(explosions));
                }
                set_stack_component(&mut stack, "minecraft:fireworks", Value::Object(value));
            }
            // A mod's own kind: the hook changes the stack.
            k if k.contains(':') && !k.starts_with("minecraft:") => {
                native_loot_function(k, f, &self.native_ctx(), &mut stack);
            }
            // Lore and other data without random draws.
            _ => {}
        }
        stack
    }
    /// ItemPredicate subset used by filtered modifiers and equipment.
    fn item_matches(&self, p: &Value, stack: &LootStack) -> bool {
        if !p["items"].is_null() && !self.data.item_in(&stack.item, &p["items"]) {
            return false;
        }
        if !int_bounds(&p["count"], stack.count) {
            return false;
        }
        if p["predicates"].get("minecraft:map_id").is_some() && !stack.map {
            return false;
        }
        // EnchantmentsPredicate: every entry must hold.
        if let Some(list) = p["predicates"]["minecraft:enchantments"].as_array() {
            let data = self.data;
            let ok = list.iter().all(|e| {
                let levels = &e["levels"];
                match &e["enchantments"] {
                    Value::Null => stack
                        .enchantments
                        .iter()
                        .any(|(_, l)| int_bounds(levels, *l)),
                    set => data.holder_set("enchantment", set).iter().any(|name| {
                        let level = item_level(stack, name);
                        level != 0 && int_bounds(levels, level)
                    }),
                }
            });
            if !ok {
                return false;
            }
        }
        true
    }
    /// EnchantmentHelper.selectEnchantment.
    fn select_enchantments(
        &mut self,
        item: &str,
        mut cost: i32,
        source: &[usize],
    ) -> Vec<(usize, i32)> {
        let data = self.data;
        let mut results = Vec::new();
        let Some(value) = data.facts(item).enchantable else {
            return results;
        };
        cost += 1
            + self.random.next_int_bound(value / 4 + 1).unwrap_or(0)
            + self.random.next_int_bound(value / 4 + 1).unwrap_or(0);
        let span = (self.random.next_float() + self.random.next_float() - 1.) * 0.15;
        cost = ((cost as f32 + cost as f32 * span + 0.5).floor() as i32).max(1);
        let book = item == "minecraft:book";
        let mut available: Vec<(usize, i32)> = Vec::new();
        for &i in source {
            let e = &data.enchantments[i];
            let primary = data.item_in(item, &e.supported)
                && e.primary.as_ref().is_none_or(|p| data.item_in(item, p));
            if !primary && !book {
                continue;
            }
            for level in (1..=e.max_level).rev() {
                if cost >= e.min_cost(level) && cost <= e.max_cost(level) {
                    available.push((i, level));
                    break;
                }
            }
        }
        if available.is_empty() {
            return results;
        }
        let pick = |random: &mut R, list: &[(usize, i32)]| -> Option<(usize, i32)> {
            let total: i32 = list.iter().map(|&(i, _)| data.enchantments[i].weight).sum();
            if total <= 0 {
                return None;
            }
            let mut selection = random.next_int_bound(total).unwrap_or(0);
            for &entry in list {
                selection -= data.enchantments[entry.0].weight;
                if selection < 0 {
                    return Some(entry);
                }
            }
            None
        };
        results.extend(pick(&mut self.random, &available));
        while self.random.next_int_bound(50).unwrap_or(0) <= cost {
            if let Some(&(last, _)) = results.last() {
                available.retain(|&(i, _)| self.compatible(last, i));
            }
            if available.is_empty() {
                break;
            }
            results.extend(pick(&mut self.random, &available));
            cost /= 2;
        }
        results
    }
    /// Enchantment.areCompatible.
    fn compatible(&self, a: usize, b: usize) -> bool {
        let data = self.data;
        let (ea, eb) = (&data.enchantments[a], &data.enchantments[b]);
        a != b
            && !data
                .holder_set("enchantment", &ea.exclusive)
                .contains(&eb.name)
            && !data
                .holder_set("enchantment", &eb.exclusive)
                .contains(&ea.name)
    }
    /// LootTable.getRandomItemsRaw.
    fn table_raw(&mut self, name: &str, table: &Value, sink: &mut Sink<'_, R>) {
        if self.visited.iter().any(|v| v == name) {
            return;
        }
        self.visited.push(name.to_owned());
        let table_modifier = &table["modifier"];
        for pool in table["pools"].as_array().into_iter().flatten() {
            if !self.conditions_pass(pool) {
                continue;
            }
            let bonus = if pool["bonus_rolls"].is_null() {
                0.0
            } else {
                self.float(&pool["bonus_rolls"])
            };
            let rolls = self.int(&pool["rolls"]) + (bonus * self.luck).floor() as i32;
            for _ in 0..rolls {
                self.add_random_item(pool, &mut |c, stack| {
                    let stack = c.modify(&pool["modifier"], stack);
                    let stack = c.modify(table_modifier, stack);
                    sink(c, stack);
                });
            }
        }
        self.visited.pop();
    }
    /// LootPool.addRandomItem.
    fn add_random_item(&mut self, pool: &Value, sink: &mut Sink<'_, R>) {
        let mut valid: Vec<Choice<'_>> = Vec::new();
        for entry in pool["entries"].as_array().into_iter().flatten() {
            self.expand(entry, &mut valid);
        }
        // EntryBase.getWeight: max(floor(weight + quality * luck), 0).
        let luck = self.luck;
        let weight = |c: &Choice<'_>| {
            let e = c.entry;
            let w = int_value(&e["weight"]).unwrap_or(1) as f32
                + int_value(&e["quality"]).unwrap_or(0) as f32 * luck;
            w.floor().max(0.0) as i32
        };
        let total: i32 = valid.iter().map(&weight).sum();
        if total == 0 || valid.is_empty() {
            return;
        }
        // LootPool.addRandomItem bypasses the random draw for a single
        // positive-weight entry; it only calls nextInt for multiple entries.
        let at = if valid.len() == 1 {
            0
        } else {
            let mut index = self.random.next_int_bound(total).unwrap_or(0);
            let Some(at) = valid.iter().position(|e| {
                index -= weight(e);
                index < 0
            }) else {
                return;
            };
            at
        };
        let chosen = valid.swap_remove(at);
        self.create(&chosen, sink);
    }
    /// LootPoolEntryContainer.expand: the singleton entries that can run.
    fn expand<'v>(&mut self, entry: &'v Value, out: &mut Vec<Choice<'v>>) -> bool {
        if !self.conditions_pass(entry) {
            return false;
        }
        let children = || entry["children"].as_array().into_iter().flatten();
        match entry["type"].as_str().unwrap_or("") {
            "minecraft:alternatives" => children().any(|c| self.expand(c, out)),
            "minecraft:group" => {
                for c in children() {
                    self.expand(c, out);
                }
                true
            }
            "minecraft:sequence" => {
                for c in children() {
                    if !self.expand(c, out) {
                        return false;
                    }
                }
                true
            }
            "minecraft:item" | "minecraft:empty" | "minecraft:loot_table" => {
                if int_value(&entry["weight"]).unwrap_or(1) > 0 {
                    out.push(Choice { entry, item: None });
                }
                true
            }
            // TagEntry: one choice per item when expanded, else one for all.
            "minecraft:tag" => {
                if entry["expand"].as_bool().unwrap_or(false) {
                    let items = self.data.holder_set("item", &entry["items"]);
                    for item in items {
                        if int_value(&entry["weight"]).unwrap_or(1) > 0 {
                            out.push(Choice {
                                entry,
                                item: Some(item),
                            });
                        }
                    }
                    true
                } else {
                    if int_value(&entry["weight"]).unwrap_or(1) > 0 {
                        out.push(Choice { entry, item: None });
                    }
                    true
                }
            }
            _ => false,
        }
    }
    /// LootPoolEntry.createItemStack with the entry's modifier.
    fn create(&mut self, choice: &Choice<'_>, sink: &mut Sink<'_, R>) {
        let entry = choice.entry;
        let modifier = &entry["modifier"];
        let mut out = |c: &mut Context<'_, R>, stack: LootStack| {
            let stack = c.modify(modifier, stack);
            sink(c, stack);
        };
        match entry["type"].as_str().unwrap_or("") {
            "minecraft:item" => {
                let stack = LootStack::new(entry["name"].as_str().unwrap_or("minecraft:air"));
                out(self, stack);
            }
            "minecraft:tag" => match &choice.item {
                Some(item) => out(self, LootStack::new(item)),
                None => {
                    for item in self.data.holder_set("item", &entry["items"]) {
                        out(self, LootStack::new(&item));
                    }
                }
            },
            "minecraft:loot_table" => match &entry["value"] {
                Value::String(name) => {
                    if let Some(table) = self.data.tables.get(name) {
                        self.table_raw(name, table, &mut out);
                    }
                }
                inline @ Value::Object(_) => self.table_raw("<inline>", inline, &mut out),
                _ => {}
            },
            _ => {}
        }
    }
}
/// A pool entry that can be chosen (an expanded tag entry names its item).
struct Choice<'v> {
    entry: &'v Value,
    item: Option<String>,
}
fn enchant(stack: &mut LootStack, name: &str, level: i32) {
    match stack.enchantments.iter_mut().find(|(n, _)| n == name) {
        Some(slot) => slot.1 = level,
        None => stack.enchantments.push((name.to_owned(), level)),
    }
}

#[cfg(test)]
mod namespace_tests {
    use super::*;

    /// The same root and packs share one map while it is held; other packs
    /// get their own.
    #[test]
    fn loot_tables_are_shared_per_root_and_packs() {
        let root = std::env::temp_dir().join(format!("horizon-loot-share-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data/minecraft/loot_table/chests")).unwrap();
        fs::write(
            root.join("data/minecraft/loot_table/chests/a.json"),
            r#"{"pools": []}"#,
        )
        .unwrap();
        let first = shared_tables(&root, &PackOverlay::NONE).unwrap();
        let again = shared_tables(&root, &PackOverlay::NONE).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert!(first.contains_key("minecraft:chests/a"));
        let files = [(
            "loot_table/minecraft:chests/b".to_owned(),
            vec![br#"{"pools": []}"#.to_vec()],
        )];
        let packs = shared_tables(&root, &PackOverlay { files: &files }).unwrap();
        assert!(!Arc::ptr_eq(&first, &packs));
        assert!(packs.contains_key("minecraft:chests/b"));
        // A table changed at the same path while `first` is still held: the
        // new file is read, not the held map.
        fs::write(
            root.join("data/minecraft/loot_table/chests/a.json"),
            r#"{"pools": [], "random_sequence": "minecraft:chests/a"}"#,
        )
        .unwrap();
        let changed = shared_tables(&root, &PackOverlay::NONE).unwrap();
        assert!(!Arc::ptr_eq(&first, &changed));
        assert!(
            changed["minecraft:chests/a"]
                .get("random_sequence")
                .is_some()
        );
        assert!(first["minecraft:chests/a"].get("random_sequence").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    /// A table kept as its text reads back as the file's JSON (floats, big
    /// integers, nesting, key order); a file that is not JSON still fails
    /// the load.
    #[test]
    fn loot_tables_read_back_as_loaded() {
        let root = std::env::temp_dir().join(format!("horizon-loot-text-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("data/minecraft/loot_table/blocks");
        fs::create_dir_all(&dir).unwrap();
        let table = r#"{"type": "minecraft:block", "pools": [{"rolls": 1.5,
            "bonus_rolls": 0.1, "entries": [{"type": "minecraft:item", "name": "minecraft:stone",
            "weight": 9007199254740993, "functions": [{"function": "minecraft:set_count",
            "count": {"type": "minecraft:uniform", "min": -2.25e-7, "max": 1e300}}]}]}],
            "z": null, "a": [true, false, "\u00e9\n"]}"#;
        fs::write(dir.join("stone.json"), table).unwrap();
        let tables = shared_tables(&root, &PackOverlay::NONE).unwrap();
        let mut expected: Value = serde_json::from_str(table).unwrap();
        normalize_1215(&mut expected);
        assert_eq!(tables.get("minecraft:blocks/stone"), Some(&expected));
        assert_eq!(tables.len(), 1 + COMPAT_1215_TABLES.len());
        assert!(tables.get("minecraft:blocks/dirt").is_none());
        drop(tables);
        fs::write(dir.join("dirt.json"), r#"{"pools": [}"#).unwrap();
        assert!(shared_tables(&root, &PackOverlay::NONE).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    /// A content mods' root: the mods' loot tables and tags load beside
    /// vanilla's, under their own namespaces.
    #[test]
    fn loads_every_namespace() {
        let root = std::env::temp_dir().join(format!("horizon-loot-ns-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let files = [
            ("items.json", r#"{"minecraft:bread": {}}"#),
            (
                "data/minecraft/loot_table/chests/village.json",
                r#"{"pools": []}"#,
            ),
            (
                "data/kaisyn/loot_table/village/forest/house.json",
                r#"{"pools": []}"#,
            ),
            (
                "data/kaisyn/tags/item/food.json",
                r#"{"values": ["minecraft:bread"]}"#,
            ),
        ];
        for (name, text) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        assert!(data.has_table("minecraft:chests/village"));
        assert!(data.has_table("kaisyn:village/forest/house"));
        assert!(!data.has_table("minecraft:village/forest/house"));
        assert!(data.in_tag("item", "kaisyn:food", "minecraft:bread"));
        // Rolls and weights written as floats (Towns and Towers' tables).
        let table = r#"{"pools": [{"rolls": {"type": "minecraft:uniform", "min": 3.0, "max": 3.0},
            "entries": [{"type": "minecraft:item", "name": "minecraft:bread", "weight": 2.0}]}]}"#;
        fs::write(
            root.join("data/kaisyn/loot_table/village/forest/house.json"),
            table,
        )
        .unwrap();
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let filled = data.fill("kaisyn:village/forest/house", 1, 27, None);
        let count: i32 = filled.iter().flatten().map(|s| s.count).sum();
        assert_eq!(count, 3);
        let _ = fs::remove_dir_all(&root);
    }

    /// `SetInstrumentFunction`: a goat horn from a loot table gets one of the options as its instrument.
    #[test]
    fn set_instrument_picks_one_of_its_options() {
        let root = std::env::temp_dir().join(format!("horizon-loot-horn-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let table = r##"{"pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": "minecraft:goat_horn",
            "modifier": [{"type": "minecraft:set_instrument", "options": ["minecraft:ponder_goat_horn", "minecraft:sing_goat_horn"]}]}]}]}"##;
        let files = [
            ("items.json", r#"{"minecraft:goat_horn": {}}"#),
            ("data/minecraft/loot_table/chests/horn.json", table),
        ];
        for (name, text) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for seed in (0..40).map(|n| n * 7_919) {
            let filled = data.fill("minecraft:chests/horn", seed, 27, None);
            let horn = filled.iter().flatten().next().expect("a horn");
            let instrument: Vec<_> = horn
                .components
                .iter()
                .filter(|(k, _)| k == "minecraft:instrument")
                .collect();
            assert_eq!(instrument.len(), 1, "{:?}", horn.components);
            seen.insert(instrument[0].1.as_str().unwrap().to_owned());
        }
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            ["minecraft:ponder_goat_horn", "minecraft:sing_goat_horn"]
        );
        let _ = fs::remove_dir_all(&root);
    }

    // `content_id`'s tag key shape (`tags/<ns>:<registry>/<path>`) through
    // `tag_kind`: the id loses the registry segment, keeps the namespace.
    #[test]
    fn tag_kind_yields_tag_loader_ids_for_content_id_keys() {
        let overlay = PackOverlay {
            files: &[
                (
                    "tags/minecraft:item/food".to_owned(),
                    vec![br#"{"values": ["minecraft:bread"]}"#.to_vec()],
                ),
                (
                    "tags/minecraft:enchantment/trades/desert_common".to_owned(),
                    vec![br#"{"values": ["minecraft:infinity"]}"#.to_vec()],
                ),
            ],
        };
        let item: Vec<_> = overlay.tag_kind("item").map(|(id, _)| id).collect();
        assert_eq!(item, ["minecraft:food"]);
        let enchantment: Vec<_> = overlay.tag_kind("enchantment").map(|(id, _)| id).collect();
        assert_eq!(enchantment, ["minecraft:trades/desert_common"]);
        // Another registry's files stay out.
        assert_eq!(overlay.tag_kind("instrument").count(), 0);
    }

    /// A pack's tag file joins the game's own in `TagLoader` order, and its
    /// `replace` drops what the lower sources put in.
    #[test]
    fn pack_tags_join_and_replace_the_game_own() {
        let root = std::env::temp_dir().join(format!("horizon-loot-tag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data/minecraft/tags/item")).unwrap();
        fs::write(root.join("items.json"), "{}").unwrap();
        fs::write(
            root.join("data/minecraft/tags/item/food.json"),
            r#"{"values": ["minecraft:bread", "minecraft:cookie"]}"#,
        )
        .unwrap();
        let overlay = PackOverlay {
            files: &[(
                "tags/minecraft:item/food".to_owned(),
                vec![
                    br#"{"values": ["minecraft:kelp"]}"#.to_vec(),
                    br#"{"replace": true, "values": ["minecraft:apple"]}"#.to_vec(),
                ],
            )],
        };
        let data = LootData::load(&root, &overlay).unwrap();
        assert!(data.in_tag("item", "minecraft:food", "minecraft:apple"));
        assert!(!data.in_tag("item", "minecraft:food", "minecraft:bread"));
        assert!(!data.in_tag("item", "minecraft:food", "minecraft:kelp"));
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod native_kinds_tests {
    use super::*;

    fn table(name: &str, json: &str) -> LootData {
        let root = std::env::temp_dir().join(format!("loot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("data/minecraft/loot_table");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("test.json"), json).unwrap();
        // LootData::load reads items.json too.
        std::fs::write(root.join("items.json"), "{}").unwrap();
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        data
    }

    /// An unclaimed condition fails (the pool drops nothing) and an
    /// unclaimed function leaves the stack's count as it was.
    #[test]
    fn unclaimed_kinds_fail_the_condition_and_leave_the_stack() {
        let data = table(
            "cond",
            r#"{"pools":[{"rolls":1,"condition":{"type":"mymod:always_true"},
                "entries":[{"type":"minecraft:item","name":"minecraft:stone"}]}]}"#,
        );
        let mut random = horizon_core::random::LegacyRandom::new(42);
        let items = data.roll("minecraft:test", &mut random, 0.0, None, None);
        assert!(items.is_empty());

        let data = table(
            "func",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}],
                "modifier":[{"type":"mymod:duplicate","factor":2}]}]}"#,
        );
        let mut random = horizon_core::random::LegacyRandom::new(42);
        let items = data.roll("minecraft:test", &mut random, 0.0, None, None);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].count, 1);
    }

    /// A table without a mod's kind doesn't shift the random; one with a
    /// kind draws exactly one `next_long`; the same seed gives the same
    /// result.
    #[test]
    fn a_mod_kind_draws_exactly_one_long_and_a_vanilla_table_none() {
        // A vanilla table: the random is untouched.
        let vanilla = table(
            "seed_vanilla",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}]}]}"#,
        );
        let mut r1 = horizon_core::random::LegacyRandom::new(100);
        let mut r2 = horizon_core::random::LegacyRandom::new(100);
        let _ = vanilla.roll("minecraft:test", &mut r1, 0.0, None, None);
        let expected: Vec<_> = (0..5).map(|_| r2.next_long()).collect();
        let got: Vec<_> = (0..5).map(|_| r1.next_long()).collect();
        assert_eq!(got, expected, "vanilla table shifted the random");

        // A mod kind: exactly one next_long is drawn.
        let modded = table(
            "seed_mod",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}],
                "modifier":[{"type":"lootmod:x"}]}]}"#,
        );
        let mut r3 = horizon_core::random::LegacyRandom::new(100);
        let mut r4 = horizon_core::random::LegacyRandom::new(100);
        let _ = modded.roll("minecraft:test", &mut r3, 0.0, None, None);
        let _ = r4.next_long(); // the one draw
        let after_mod: Vec<_> = (0..5).map(|_| r4.next_long()).collect();
        let after_run: Vec<_> = (0..5).map(|_| r3.next_long()).collect();
        assert_eq!(after_run, after_mod, "mod table drew != 1 next_long");

        // Same seed, same result.
        let mut r5 = horizon_core::random::LegacyRandom::new(42);
        let a = modded.roll("minecraft:test", &mut r5, 0.0, None, None);
        let mut r6 = horizon_core::random::LegacyRandom::new(42);
        let b = modded.roll("minecraft:test", &mut r6, 0.0, None, None);
        assert_eq!(a, b, "same seed, different result");
    }

    fn place(x: f64) -> NativeLootPlace {
        NativeLootPlace {
            origin: Some([x, 64.0, 0.5]),
            ..NativeLootPlace::default()
        }
    }

    /// A roll sees the innermost place set around it; the outer one is back
    /// after the inner returns, and nothing after the outer, even when the
    /// roll panicked.
    #[test]
    fn a_place_holds_for_its_roll_only() {
        assert_eq!(current_native_loot_place(), None);
        with_native_loot_place(place(1.5), || {
            with_native_loot_place(place(2.5), || {
                assert_eq!(
                    current_native_loot_place().unwrap().origin,
                    Some([2.5, 64.0, 0.5])
                );
            });
            assert_eq!(
                current_native_loot_place().unwrap().origin,
                Some([1.5, 64.0, 0.5])
            );
        });
        assert_eq!(current_native_loot_place(), None);

        let panicked = std::panic::catch_unwind(|| {
            with_native_loot_place(place(3.5), || panic!("a roll failed"));
        });
        assert!(panicked.is_err());
        assert_eq!(current_native_loot_place(), None);
    }

    /// A place changes nothing a table rolls: the same items, and the random
    /// left where it was, with a mod's kind in the table or not.
    #[test]
    fn a_place_leaves_the_roll_as_it_was() {
        for (name, json) in [
            (
                "place_vanilla",
                r#"{"pools":[{"rolls":{"type":"minecraft:uniform","min":1,"max":4},
                    "entries":[{"type":"minecraft:item","name":"minecraft:stone"},
                               {"type":"minecraft:item","name":"minecraft:dirt"}]}]}"#,
            ),
            (
                "place_mod",
                r#"{"pools":[{"rolls":2,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}],
                    "modifier":[{"type":"lootmod:x"}]}]}"#,
            ),
        ] {
            let data = table(name, json);
            let mut plain = horizon_core::random::LegacyRandom::new(7);
            let mut placed = horizon_core::random::LegacyRandom::new(7);
            let without = data.roll("minecraft:test", &mut plain, 0.0, None, None);
            let with = with_native_loot_place(place(0.5), || {
                data.roll("minecraft:test", &mut placed, 0.0, None, None)
            });
            assert_eq!(with, without, "{name}");
            assert_eq!(placed.next_long(), plain.next_long(), "{name}");
        }
    }

    #[test]
    fn an_unknown_minecraft_function_is_skipped() {
        let data = table(
            "vanilla",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}],
                "modifier":[{"type":"minecraft:future_function"},{"type":"minecraft:set_count","count":5}]}]}"#,
        );
        let mut random = horizon_core::random::LegacyRandom::new(42);
        let items = data.roll("minecraft:test", &mut random, 0.0, None, None);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].count, 5);
    }
}

#[cfg(test)]
mod recipe_result_tests {
    use super::*;

    /// `ItemStackTemplate.CODEC` reads a stack's fields or a bare item id.
    #[test]
    fn a_result_is_an_object_with_an_id_or_a_bare_item_id() {
        let id = |json: &str| {
            let v: Value = serde_json::from_str(json).unwrap();
            recipe_result_id(&v).map(str::to_owned)
        };
        assert_eq!(
            id(r#"{"id": "ruby:ruby", "count": 3}"#).as_deref(),
            Some("ruby:ruby")
        );
        assert_eq!(id(r#""ruby:ruby""#).as_deref(), Some("ruby:ruby"));
        // No `id` (a transmuting recipe keeps its input's item), the `item` key of older
        // versions and anything that is neither an object nor a string name no item.
        assert_eq!(id(r#"{"count": 2}"#), None);
        assert_eq!(id(r#"{"item": "minecraft:stick"}"#), None);
        assert_eq!(id(r#"{"id": 7}"#), None);
        assert_eq!(id("null"), None);
        assert_eq!(id("[]"), None);
    }
}

#[cfg(test)]
mod location_check_biome_tests {
    use super::*;

    /// A table that drops one stone where `biomes` matches, read with a
    /// jungle biome tag of the game's own and `packs` over it.
    fn table(name: &str, biomes: &str, packs: &[(String, Vec<Vec<u8>>)]) -> LootData {
        let root = std::env::temp_dir().join(format!("loot-biomes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("data/minecraft/loot_table");
        fs::create_dir_all(&dir).unwrap();
        let json = format!(
            r#"{{"pools":[{{"rolls":1,"entries":[{{"type":"minecraft:item","name":"minecraft:stone",
                "condition":{{"type":"minecraft:location_check","predicate":{{"biomes":{biomes}}}}}}}]}}]}}"#
        );
        fs::write(dir.join("test.json"), json).unwrap();
        let tags = root.join("data/minecraft/tags/worldgen/biome");
        fs::create_dir_all(&tags).unwrap();
        fs::write(
            tags.join("is_jungle.json"),
            r#"{"values": ["minecraft:jungle", "minecraft:bamboo_jungle"]}"#,
        )
        .unwrap();
        fs::write(root.join("items.json"), "{}").unwrap();
        let data = LootData::load(&root, &PackOverlay { files: packs }).unwrap();
        let _ = fs::remove_dir_all(&root);
        data
    }

    fn drops(data: &LootData, biome: Option<&str>) -> bool {
        !data
            .roll(
                "minecraft:test",
                &mut LegacyRandom::new(1),
                0.0,
                biome,
                None,
            )
            .is_empty()
    }

    /// `LocationPredicate.biomes` is a HolderSet: a `#tag` names the biomes
    /// of the tag, which used to fail everywhere.
    #[test]
    fn a_biome_tag_matches_its_biomes() {
        let data = table("tag", r##""#minecraft:is_jungle""##, &[]);
        assert!(drops(&data, Some("minecraft:jungle")));
        assert!(drops(&data, Some("minecraft:bamboo_jungle")));
        assert!(!drops(&data, Some("minecraft:desert")));
        // `LocationCheck.test`: no origin, no match.
        assert!(!drops(&data, None));
        // An unknown tag is empty.
        let data = table("unknown", r##""#minecraft:is_nothing""##, &[]);
        assert!(!drops(&data, Some("minecraft:jungle")));
    }

    /// A single id and a list of ids keep matching as before.
    #[test]
    fn an_id_and_a_list_of_ids_still_match() {
        let data = table("id", r#""minecraft:desert""#, &[]);
        assert!(drops(&data, Some("minecraft:desert")));
        assert!(!drops(&data, Some("minecraft:jungle")));
        let data = table(
            "list",
            r#"["minecraft:jungle", "minecraft:sparse_jungle"]"#,
            &[],
        );
        assert!(drops(&data, Some("minecraft:sparse_jungle")));
        assert!(!drops(&data, Some("minecraft:bamboo_jungle")));
    }

    /// The world's packs' biome tags join the game's own, as
    /// `TagLoader.loadTagsForExistingRegistries` binds them.
    #[test]
    fn a_pack_biome_tag_counts() {
        let packs = vec![
            (
                "tags/minecraft:worldgen/biome/is_jungle".to_owned(),
                vec![br#"{"values":["minecraft:plains"]}"#.to_vec()],
            ),
            (
                "tags/mypack:worldgen/biome/warm".to_owned(),
                vec![br##"{"values":["#minecraft:is_jungle","minecraft:desert"]}"##.to_vec()],
            ),
        ];
        let data = table("pack", r##""#minecraft:is_jungle""##, &packs);
        assert!(drops(&data, Some("minecraft:plains")));
        assert!(drops(&data, Some("minecraft:jungle")));
        let data = table("packown", r##""#mypack:warm""##, &packs);
        assert!(drops(&data, Some("minecraft:bamboo_jungle")));
        assert!(drops(&data, Some("minecraft:desert")));
        assert!(!drops(&data, Some("minecraft:savanna")));
    }
}

#[cfg(test)]
mod loot_1215_tests {
    use super::*;

    #[test]
    fn functions_and_conditions_read_as_the_engine_expects() {
        let mut table: Value = serde_json::from_str(
            r#"{"pools":[{"conditions":[{"condition":"minecraft:survives_explosion"}],
            "entries":[{"type":"minecraft:item","name":"minecraft:dirt",
            "functions":[{"function":"minecraft:set_count","count":2}]}]}]}"#,
        )
        .unwrap();
        normalize_1215(&mut table);
        normalize_1215(&mut table);
        let pool = &table["pools"][0];
        assert_eq!(
            pool["conditions"][0]["type"],
            "minecraft:survives_explosion"
        );
        assert_eq!(
            pool["entries"][0]["modifier"][0]["type"],
            "minecraft:set_count"
        );
        assert!(pool["entries"][0].get("functions").is_none());
    }

    /// `TagEntry.CODEC`'s `"name"` is the item tag (no `#`), read as the holder set `"items"`.
    #[test]
    fn a_tag_entry_names_its_tag() {
        let mut table: Value = serde_json::from_str(
            r#"{"pools":[{"entries":[{"type":"minecraft:tag","expand":true,
            "name":"minecraft:creeper_drop_music_discs"}]}]}"#,
        )
        .unwrap();
        normalize_1215(&mut table);
        assert_eq!(
            table["pools"][0]["entries"][0]["items"],
            "#minecraft:creeper_drop_music_discs"
        );
    }

    /// A turtle struck by lightning drops a bowl (`damage_source_properties` with the
    /// `TagPredicate` `minecraft:is_lightning`), and a creeper killed by a skeleton a music
    /// disc (an expanded item tag entry).
    #[test]
    fn prepared_1215_tag_conditions_and_entries_roll() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/horizon-client/1.21.5");
        if !root.join("items.json").exists() {
            return;
        }
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let mut random = LegacyRandom::new(5);
        let lightning = EntityLootParams {
            this: LootEntity::new("minecraft:turtle"),
            damage: Some(LootDamage {
                kind: "minecraft:lightning_bolt".into(),
                source: None,
                direct: None,
            }),
            ..EntityLootParams::default()
        };
        let items = data.roll_entity("minecraft:entities/turtle", &mut random, &lightning);
        assert!(
            items.iter().any(|s| s.item == "minecraft:bowl"),
            "{items:?}"
        );
        let mut skeleton = LootEntity::new("minecraft:skeleton");
        skeleton.living = true;
        let shot = EntityLootParams {
            this: LootEntity::new("minecraft:creeper"),
            damage: Some(LootDamage {
                kind: "minecraft:arrow".into(),
                source: Some(skeleton),
                direct: None,
            }),
            ..EntityLootParams::default()
        };
        let items = data.roll_entity("minecraft:entities/creeper", &mut random, &shot);
        assert!(
            items.iter().any(|s| s.item.contains("music_disc")),
            "{items:?}"
        );
    }

    /// 1.21.5's own tables, loaded from the prepared resources: a chest fills
    /// and a cow drops (its `functions` run, `on_fire` smelting included).
    #[test]
    fn prepared_1215_tables_roll() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/horizon-client/1.21.5");
        if !root.join("items.json").exists() {
            return;
        }
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let filled = data.fill("minecraft:chests/simple_dungeon", 1, 27, None);
        assert!(filled.iter().flatten().count() >= 3);
        let mut random = LegacyRandom::new(5);
        let cow = data.roll_split("minecraft:entities/cow", &mut random);
        let items: Vec<_> = cow.iter().map(|s| s.item.as_str()).collect();
        assert!(items.iter().any(|i| i.ends_with("beef")), "{items:?}");
        assert!(items.contains(&"minecraft:leather"), "{items:?}");
    }
}

#[cfg(test)]
mod loot_function_1215_tests {
    use super::*;

    fn table_with(name: &str, json: &str, items: &str) -> LootData {
        let root = std::env::temp_dir().join(format!("loot-fn-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("data/minecraft/loot_table");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("test.json"), json).unwrap();
        std::fs::write(root.join("items.json"), items).unwrap();
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        data
    }

    fn table(name: &str, json: &str) -> LootData {
        table_with(name, json, "{}")
    }

    fn roll_one(data: &LootData, seed: i64) -> LootStack {
        data.roll(
            "minecraft:test",
            &mut LegacyRandom::new(seed),
            0.0,
            None,
            None,
        )
        .into_iter()
        .next()
        .expect("one drop")
    }

    fn roll_entity_one(data: &LootData, params: &EntityLootParams) -> LootStack {
        let items = data.roll_entity("minecraft:test", &mut LegacyRandom::new(1), params);
        assert_eq!(items.len(), 1);
        items.into_iter().next().unwrap()
    }

    #[test]
    fn copy_name_and_fill_player_head_use_the_context_entity() {
        let data = table(
            "copy_name",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
                "functions":[{"function":"minecraft:copy_name","source":"this"}]}]}]}"#,
        );
        let named = json!({"text": "Captain", "color": "red"});
        let params = EntityLootParams {
            this: LootEntity {
                custom_name: Some(named.clone()),
                ..LootEntity::new("minecraft:zombie")
            },
            ..Default::default()
        };
        let drop = roll_entity_one(&data, &params);
        assert_eq!(
            drop.names
                .iter()
                .find(|(id, _)| id == "minecraft:custom_name")
                .map(|(_, value)| value),
            Some(&named)
        );

        let data = table(
            "fill_head",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:player_head",
                "functions":[{"function":"minecraft:fill_player_head","entity":"attacking_player"}]}]}]}"#,
        );
        let profile = json!({"name": "Alex"});
        let params = EntityLootParams {
            this: LootEntity::new("minecraft:skeleton"),
            player: Some(LootEntity {
                profile: Some(profile.clone()),
                ..LootEntity::new("minecraft:player")
            }),
            ..Default::default()
        };
        let drop = roll_entity_one(&data, &params);
        assert_eq!(stack_component(&drop, "minecraft:profile"), Some(&profile));
    }

    #[test]
    fn set_contents_and_modify_contents_fill_each_component() {
        let data = table(
            "set_contents_container",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:white_shulker_box",
                "functions":[
                  {"function":"minecraft:set_contents","component":"minecraft:container","entries":[
                    {"type":"minecraft:item","name":"minecraft:diamond",
                     "functions":[{"function":"minecraft:set_count","count":2}]},
                    {"type":"minecraft:item","name":"minecraft:stick"}
                  ]},
                  {"function":"minecraft:modify_contents","component":"minecraft:container",
                   "modifier":{"function":"minecraft:set_count","count":3,"add":true}}
                ]}]}]}"#,
        );
        let drop = roll_one(&data, 1);
        assert_eq!(
            stack_component(&drop, "minecraft:container"),
            Some(&json!([
                {"slot": 0, "item": {"id": "minecraft:diamond", "count": 5}},
                {"slot": 1, "item": {"id": "minecraft:stick", "count": 4}}
            ]))
        );

        let data = table(
            "set_contents_bundle",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:bundle",
                "functions":[{"function":"minecraft:set_contents","component":"minecraft:bundle_contents","entries":[
                  {"type":"minecraft:item","name":"minecraft:diamond",
                   "functions":[{"function":"minecraft:set_count","count":40}]},
                  {"type":"minecraft:item","name":"minecraft:stick",
                   "functions":[{"function":"minecraft:set_count","count":40}]}
                ]}]}]}]}"#,
        );
        let drop = roll_one(&data, 1);
        assert_eq!(
            stack_component(&drop, "minecraft:bundle_contents"),
            Some(&json!([
                {"id": "minecraft:stick", "count": 24},
                {"id": "minecraft:diamond", "count": 40}
            ]))
        );

        let data = table(
            "set_contents_charged",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:crossbow",
                "functions":[{"function":"minecraft:set_contents","component":"minecraft:charged_projectiles","entries":[
                  {"type":"minecraft:item","name":"minecraft:arrow",
                   "functions":[{"function":"minecraft:set_count","count":2}]},
                  {"type":"minecraft:item","name":"minecraft:stick"}
                ]}]}]}]}"#,
        );
        let drop = roll_one(&data, 1);
        assert_eq!(
            stack_component(&drop, "minecraft:charged_projectiles"),
            Some(&json!([
                {"id": "minecraft:arrow", "count": 2},
                {"id": "minecraft:stick", "count": 1}
            ]))
        );
    }

    #[test]
    fn banner_patterns_append_or_replace_layers() {
        let data = table(
            "banner_patterns",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:white_banner",
                "functions":[
                  {"function":"minecraft:set_banner_pattern","append":false,
                   "patterns":[{"pattern":"minecraft:bricks","color":"red"}]},
                  {"function":"minecraft:set_banner_pattern","append":true,
                   "patterns":[{"pattern":"minecraft:skull","color":"blue"}]}
                ]}]}]}"#,
        );
        let drop = roll_one(&data, 1);
        assert_eq!(
            stack_component(&drop, "minecraft:banner_patterns"),
            Some(&json!([
                {"pattern": "minecraft:bricks", "color": "red"},
                {"pattern": "minecraft:skull", "color": "blue"}
            ]))
        );
    }

    #[test]
    fn custom_model_data_applies_each_list_operation() {
        let data = table(
            "custom_model_data",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stick",
                "functions":[
                  {"function":"minecraft:set_custom_model_data",
                   "floats":{"values":[{"type":"minecraft:constant","value":1.5}],"mode":"replace_all"},
                   "flags":{"values":[true,false],"mode":"replace_all"},
                   "strings":{"values":["a"],"mode":"append"},
                   "colors":{"values":[16711680],"mode":"replace_all"}},
                  {"function":"minecraft:set_custom_model_data",
                   "floats":{"values":[{"type":"minecraft:constant","value":2.0}],"mode":"append"},
                   "strings":{"values":["b"],"mode":"insert","offset":0}}
                ]}]}]}"#,
        );
        let drop = roll_one(&data, 1);
        assert_eq!(
            stack_component(&drop, "minecraft:custom_model_data"),
            Some(&json!({
                "floats": [1.5, 2.0],
                "flags": [true, false],
                "strings": ["b", "a"],
                "colors": [16711680]
            }))
        );
    }

    #[test]
    fn firework_functions_update_explosion_and_rocket_components() {
        let data_star = table(
            "firework_explosion",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:firework_star",
                "functions":[
                  {"function":"minecraft:set_firework_explosion","shape":"star","colors":[16711680],"trail":true},
                  {"function":"minecraft:set_firework_explosion","twinkle":true}
                ]}]}]}"#,
        );
        let star = roll_one(&data_star, 1);
        assert_eq!(
            stack_component(&star, "minecraft:firework_explosion"),
            Some(&json!({
                "shape": "star",
                "colors": [16711680],
                "has_trail": true,
                "has_twinkle": true
            }))
        );
        let data_rocket = table(
            "firework_rocket",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:firework_rocket",
                "functions":[
                  {"function":"minecraft:set_fireworks","flight_duration":2,
                   "explosions":{"values":[{"shape":"burst","colors":[255],"has_twinkle":true}],"mode":"replace_all"}},
                  {"function":"minecraft:set_fireworks",
                   "explosions":{"values":[{"shape":"star"}],"mode":"append"}}
                ]}]}]}"#,
        );
        let rocket = roll_one(&data_rocket, 1);
        assert_eq!(
            stack_component(&rocket, "minecraft:fireworks"),
            Some(&json!({
                "flight_duration": 2,
                "explosions": [
                    {"shape": "burst", "colors": [255], "has_twinkle": true},
                    {"shape": "star"}
                ]
            }))
        );
    }

    #[test]
    fn set_attributes_replaces_or_extends_modifier_list() {
        let items = r#"{"minecraft:diamond_sword":{"minecraft:attribute_modifiers":[
            {"type":"minecraft:attack_damage","amount":6.0,"id":"minecraft:base_attack_damage",
             "operation":"add_value","slot":"mainhand"}]}}"#;
        let data = table_with(
            "attributes",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond_sword",
                "functions":[
                  {"function":"minecraft:set_attributes","replace":false,"modifiers":[
                    {"id":"test:bonus","attribute":"minecraft:attack_damage","operation":"add_value",
                     "amount":{"type":"minecraft:constant","value":2.5},"slot":["mainhand","offhand"]},
                    {"id":"minecraft:base_attack_damage","attribute":"minecraft:attack_damage",
                     "operation":"add_multiplied_base","amount":1.0,"slot":"mainhand"}
                  ]}
                ]}]}]}"#,
            items,
        );
        let drop = roll_one(&data, 1);
        let list = stack_component(&drop, "minecraft:attribute_modifiers")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1]["type"], "minecraft:attack_damage");
        assert_eq!(list[1]["id"], "minecraft:base_attack_damage");
        assert_eq!(list[1]["amount"], 1.0);
        assert_eq!(list[1]["operation"], "add_multiplied_base");
        assert_eq!(list[0]["id"], "test:bonus");
        assert_eq!(list[0]["amount"], 2.5);
        assert!(matches!(
            list[0]["slot"].as_str(),
            Some("mainhand" | "offhand")
        ));
    }

    #[test]
    fn set_loot_table_sets_the_container_loot_component() {
        let data = table(
            "set_loot_table",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:chest",
                "functions":[{"function":"minecraft:set_loot_table",
                  "name":"minecraft:chests/simple_dungeon","seed":42,"type":"minecraft:chest"}]}]}]}"#,
        );
        let drop = roll_one(&data, 1);
        assert_eq!(
            stack_component(&drop, "minecraft:container_loot"),
            Some(&json!({"loot_table": "minecraft:chests/simple_dungeon", "seed": 42}))
        );
    }

    #[test]
    fn copy_custom_data_replaces_appends_and_merges_paths() {
        let data = table(
            "copy_custom_data",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
                "functions":[
                  {"function":"minecraft:set_components","components":{
                    "minecraft:custom_data":{"list":[0],"target":{"a":1}}}},
                  {"function":"minecraft:copy_custom_data","source":"this","ops":[
                    {"source":"list","target":"list","op":"append"},
                    {"source":"add","target":"target","op":"merge"},
                    {"source":"replace","target":"replaced","op":"replace"},
                    {"source":"deep.value","target":"nested.value","op":"replace"}
                  ]}
                ]}]}]}"#,
        );
        let params = EntityLootParams {
            this: LootEntity {
                nbt: Some(json!({
                    "list": [1, 2],
                    "add": {"y": 2},
                    "replace": "new",
                    "deep": {"value": "ok"}
                })),
                ..LootEntity::new("minecraft:zombie")
            },
            ..Default::default()
        };
        let drop = roll_entity_one(&data, &params);
        assert_eq!(
            stack_component(&drop, "minecraft:custom_data"),
            Some(&json!({
                "list": [0, 1, 2],
                "target": {"a": 1, "y": 2},
                "replaced": "new",
                "nested": {"value": "ok"}
            }))
        );
    }
}

#[cfg(test)]
mod classes09_loot_tests {
    use super::*;
    use serde_json::json;

    fn table(name: &str, json: &str, items: &str) -> LootData {
        let root = std::env::temp_dir().join(format!("loot-c09-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("data/minecraft/loot_table");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("test.json"), json).unwrap();
        std::fs::write(root.join("items.json"), items).unwrap();
        let data = LootData::load(&root, &PackOverlay::NONE).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        data
    }

    fn level_place(level: NativeLootLevel) -> NativeLootPlace {
        NativeLootPlace {
            level: Some(level),
            ..NativeLootPlace::default()
        }
    }

    #[test]
    fn writable_and_written_book_pages_apply_the_list_operation() {
        let data = table(
            "books",
            r#"{"pools":[
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:writable_book",
                "functions":[
                  {"function":"minecraft:set_writable_book_pages","mode":"replace_all",
                   "pages":["a",{"raw":"b","filtered":"bb"}]},
                  {"function":"minecraft:set_writable_book_pages","mode":"append","pages":["c"]}
                ]}]},
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:written_book",
                "functions":[
                  {"function":"minecraft:set_written_book_pages","mode":"replace_all","pages":["p1"]},
                  {"function":"minecraft:set_written_book_pages","mode":"insert","offset":1,"pages":["p2"]}
                ]}]}
            ]}"#,
            "{}",
        );
        let drops = data.roll("minecraft:test", &mut LegacyRandom::new(1), 0.0, None, None);
        assert_eq!(drops.len(), 2);
        let writable = drops
            .iter()
            .find(|s| s.item == "minecraft:writable_book")
            .unwrap();
        let pages = &stack_component(writable, "minecraft:writable_book_content").unwrap()["pages"];
        assert_eq!(pages, &json!(["a", {"raw": "b", "filtered": "bb"}, "c"]));
        let written = drops
            .iter()
            .find(|s| s.item == "minecraft:written_book")
            .unwrap();
        let content = stack_component(written, "minecraft:written_book_content").unwrap();
        assert_eq!(content["pages"], json!(["p1", "p2"]));
        assert_eq!(content["resolved"], json!(false));
    }

    #[test]
    fn the_writable_pages_list_operation_is_bounded_at_100() {
        let old: Vec<i32> = (0..100).collect();
        assert_eq!(
            apply_list_operation_bounded(&json!({"mode":"append"}), &old, vec![1], 100),
            old
        );
        assert_eq!(
            apply_list_operation_bounded(&json!({"mode":"insert","offset":0}), &old, vec![1], 100),
            old
        );
        assert_eq!(
            apply_list_operation_bounded(
                &json!({"mode":"replace_section","offset":0,"size":1}),
                &old,
                vec![1, 2],
                100
            ),
            old
        );
        assert_eq!(
            apply_list_operation_bounded(&json!({"mode":"append"}), &old[..99], vec![1], 100).len(),
            100
        );
    }

    #[test]
    fn time_check_reads_the_level_day_time_and_period() {
        let data = table(
            "time_check",
            r#"{"pools":[{"conditions":[{"condition":"minecraft:time_check",
              "period":24000,"value":{"min":{"type":"minecraft:constant","value":1000},
              "max":2000}}],
              "rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}]}]}"#,
            "{}",
        );
        let roll_at = |day_time| {
            let place = level_place(NativeLootLevel {
                day_time,
                ..NativeLootLevel::default()
            });
            with_native_loot_place(place, || {
                data.roll("minecraft:test", &mut LegacyRandom::new(1), 0.0, None, None)
            })
            .len()
        };
        // 25000 % 24000 = 1000, the lower bound (inclusive).
        assert_eq!(roll_at(25000), 1);
        assert_eq!(roll_at(1500), 1);
        assert_eq!(roll_at(2000), 1);
        assert_eq!(roll_at(2001), 0);
        assert_eq!(roll_at(999), 0);
        // No place/level fails, as TimeCheck cannot read getLevel there.
        let no_place = data.roll("minecraft:test", &mut LegacyRandom::new(1), 0.0, None, None);
        assert!(no_place.is_empty());
    }

    #[test]
    fn entity_scores_reads_the_target_holders_scores() {
        let data = table(
            "entity_scores",
            r#"{"pools":[{"conditions":[{"condition":"minecraft:entity_scores",
              "entity":"this","scores":{"kills":{"min":1,"max":5}}}],
              "rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone"}]}]}"#,
            "{}",
        );
        let roll = |holder: Option<&str>,
                    objectives: &[&str],
                    scores: &[(&str, &str, i32)],
                    has_level: bool| {
            let params = EntityLootParams {
                this: LootEntity {
                    score_holder: holder.map(str::to_owned),
                    ..LootEntity::new("minecraft:player")
                },
                ..EntityLootParams::default()
            };
            let place = NativeLootPlace {
                level: has_level.then(|| NativeLootLevel {
                    objectives: objectives.iter().map(|s| (*s).to_owned()).collect(),
                    scores: scores
                        .iter()
                        .map(|(h, o, v)| ((*h).to_owned(), (*o).to_owned(), *v))
                        .collect(),
                    ..NativeLootLevel::default()
                }),
                ..NativeLootPlace::default()
            };
            with_native_loot_place(place, || {
                data.roll_entity("minecraft:test", &mut LegacyRandom::new(1), &params)
                    .len()
            })
        };
        assert_eq!(
            roll(Some("Steve"), &["kills"], &[("Steve", "kills", 1)], true),
            1
        );
        assert_eq!(
            roll(Some("Steve"), &["kills"], &[("Steve", "kills", 5)], true),
            1
        );
        assert_eq!(
            roll(Some("Steve"), &["kills"], &[("Steve", "kills", 0)], true),
            0
        );
        assert_eq!(
            roll(Some("Steve"), &["kills"], &[("Steve", "kills", 6)], true),
            0
        );
        // Objective absent, holder absent, holder mismatch, level absent.
        assert_eq!(roll(Some("Steve"), &[], &[("Steve", "kills", 3)], true), 0);
        assert_eq!(
            roll(Some("Steve"), &["kills"], &[("Alex", "kills", 3)], true),
            0
        );
        assert_eq!(roll(None, &["kills"], &[("Steve", "kills", 3)], true), 0);
        assert_eq!(
            roll(Some("Steve"), &["kills"], &[("Steve", "kills", 3)], false),
            0
        );
    }

    fn test_storage_lookup(
        storage: &str,
        path: &str,
        level: &NativeLootLevel,
    ) -> Option<(f32, i32)> {
        if storage != "minecraft:test" {
            return None;
        }
        let tag = &level
            .command_storage
            .iter()
            .find(|(id, _)| id == storage)?
            .1;
        match (path, tag.get(path)?) {
            (_, Tag::Int(v)) => Some((*v as f32, *v)),
            (_, Tag::Double(bits)) => {
                let value = f64::from_bits(*bits);
                Some((value as f32, value as i32))
            }
            _ => None,
        }
    }

    #[test]
    fn score_and_storage_number_providers_evaluate() {
        let data = table(
            "providers",
            r#"{"pools":[
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
                "functions":[{"function":"minecraft:set_count",
                  "count":{"type":"minecraft:score","target":"this","score":"kills","scale":0.5}}]}]},
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
                "functions":[{"function":"minecraft:set_count",
                  "count":{"type":"minecraft:score","target":{"type":"minecraft:fixed","name":"Alex"},"score":"kills"}}]}]},
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
                "functions":[{"function":"minecraft:set_count",
                  "count":{"type":"minecraft:score","target":{"type":"minecraft:context","target":"this"},"score":"missing"}}]}]},
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
                "functions":[{"function":"minecraft:set_count",
                  "count":{"type":"minecraft:storage","storage":"minecraft:test","path":"n"}}]}]},
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond_sword",
                "functions":[{"function":"minecraft:set_damage",
                  "damage":{"type":"minecraft:storage","storage":"minecraft:test","path":"f"}}]}]},
              {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond_sword",
                "functions":[{"function":"minecraft:set_damage",
                  "damage":{"type":"minecraft:score","target":"this","score":"kills","scale":0.25}}]}]}
            ]}"#,
            r#"{"minecraft:diamond_sword":{"minecraft:max_damage":100}}"#,
        );
        let params = EntityLootParams {
            this: LootEntity {
                score_holder: Some("Steve".into()),
                ..LootEntity::new("minecraft:player")
            },
            ..EntityLootParams::default()
        };
        let place = level_place(NativeLootLevel {
            objectives: vec!["kills".into()],
            scores: vec![
                ("Steve".into(), "kills".into(), 3),
                ("Alex".into(), "kills".into(), 4),
            ],
            command_storage: vec![(
                "minecraft:test".into(),
                Tag::compound([("n", Tag::Int(7)), ("f", Tag::Double(0.25f64.to_bits()))]),
            )],
            storage_lookup: Some(test_storage_lookup),
            ..NativeLootLevel::default()
        });
        let drops = with_native_loot_place(place, || {
            data.roll_entity("minecraft:test", &mut LegacyRandom::new(1), &params)
        });
        assert_eq!(drops.len(), 6);
        // Math.round(3 * 0.5f) = 2; fixed target; missing objective 0; storage int 7.
        assert_eq!(drops[0].count, 2);
        assert_eq!(drops[1].count, 4);
        assert_eq!(drops[2].count, 0);
        assert_eq!(drops[3].count, 7);
        // set_damage: storage float 0.25 -> 75 damage remaining; score 3*0.25=0.75 -> 25.
        assert_eq!(drops[4].damage, 75);
        assert_eq!(drops[5].damage, 25);
        // Without the place, score/storage providers read as 0.
        let no_place = table(
            "providers_no_place",
            r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stone",
              "functions":[{"function":"minecraft:set_count",
                "count":{"type":"minecraft:storage","storage":"minecraft:test","path":"n"}}]}]}]}"#,
            "{}",
        );
        let drops = no_place.roll_entity("minecraft:test", &mut LegacyRandom::new(1), &params);
        assert_eq!(drops[0].count, 0);
    }
}
