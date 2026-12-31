//! Advancements: the tree loaded from `data/*/advancement`, the player's
//! progress (`PlayerAdvancements`) and the predicates criteria test
//! (`EntityPredicate`, `ItemPredicate`, `LocationPredicate`, the loot
//! conditions advancements use).
use horizon_core::random::{LegacyRandom, RandomSource};
use horizon_items::{
    firework::FireworkExplosion,
    item_data::WrittenBook,
    items::{ItemInfo, ItemStack, Items},
};
use horizon_world::lazy_json::LazyJson;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Task,
    Goal,
    Challenge,
}
#[derive(Clone, Debug)]
pub struct Display {
    pub icon: String,
    pub title: Value,
    pub description: Value,
    pub frame: Frame,
    pub background: Option<String>,
    pub show_toast: bool,
    pub announce: bool,
    pub hidden: bool,
}
#[derive(Clone, Debug)]
pub struct Criterion {
    pub name: String,
    pub trigger: String,
    /// Read on first test: ~1,300 recipe advancements' criteria, most never
    /// tested in a game, took ~4 MB as `Value`s.
    pub conditions: LazyJson,
}
#[derive(Clone, Debug, Default)]
pub struct Rewards {
    pub recipes: Vec<String>,
    pub experience: i32,
    pub loot: Vec<String>,
    pub function: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Advancement {
    pub id: String,
    pub parent: Option<String>,
    pub display: Option<Display>,
    pub criteria: Vec<Criterion>,
    pub requirements: Vec<Vec<String>>,
    pub rewards: Rewards,
}
impl Advancement {
    /// `Advancement.validate`: the 1.21.5 codec check that there is at least
    /// one criterion and the requirement groups name every criterion and
    /// nothing else. The report-time trigger/predicate validator is
    /// [`Advancement::validate_report`]; the root/background check is
    /// 26.3-only.
    pub fn validate(&self) -> Result<(), String> {
        if self.criteria.is_empty() {
            return Err("Advancement criteria cannot be empty".into());
        }
        let names: Vec<&str> = self.criteria.iter().map(|c| c.name.as_str()).collect();
        validate_requirements(&self.requirements, &names)
    }
    /// `Advancement.validate(ProblemReporter, HolderGetter.Provider)`: the
    /// report-time pass `ServerAdvancementManager.validate` runs after the
    /// codec loads each file. Every criterion's trigger instance validates the
    /// context-aware predicates it holds through `CriterionValidator` and
    /// `ValidationContext`; problems are collected (never reject the file)
    /// and the caller logs them. `predicates` are the datapack's
    /// `data/<ns>/predicate` files, used to resolve `minecraft:reference`
    /// conditions.
    pub fn validate_report(&self) -> ValidationReport {
        self.validate_report_with_predicates(None)
    }
    /// [`Self::validate_report`] with the datapack's predicate files.
    /// `None` means no resolver is available, as a `ValidationContext` built
    /// without one: a `reference` then reports that references are not
    /// allowed.
    pub fn validate_report_with_predicates(
        &self,
        predicates: Option<&BTreeMap<String, Value>>,
    ) -> ValidationReport {
        let mut report = ValidationReport::default();
        for c in &self.criteria {
            let conditions = c.conditions.read();
            validate_criterion(c, conditions.as_ref(), &mut report, predicates);
        }
        report
    }
}
/// `ProblemReporter.Collector`: the validation problems of an advancement,
/// each with the path of the field that reported it, formatted as
/// `Collector.getReport` does (`" at <path>: <problem>; <problem>"` lines).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidationReport {
    pub entries: Vec<(String, String)>,
}
impl ValidationReport {
    pub fn push(&mut self, path: impl Into<String>, problem: impl Into<String>) {
        self.entries.push((path.into(), problem.into()));
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.entries.iter().map(|(p, m)| (p.as_str(), m.as_str()))
    }
    /// `ProblemReporter.Collector.getReport`: the problems grouped by path,
    /// or `None` when there are none.
    pub fn report(&self) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        let mut paths: Vec<&str> = Vec::new();
        for (path, _) in &self.entries {
            if !paths.contains(&path.as_str()) {
                paths.push(path.as_str());
            }
        }
        let text = paths
            .into_iter()
            .map(|path| {
                let messages: Vec<&str> = self
                    .entries
                    .iter()
                    .filter(|(p, _)| p.as_str() == path)
                    .map(|(_, message)| message.as_str())
                    .collect();
                format!(" at {path}: {}", messages.join("; "))
            })
            .collect::<Vec<_>>()
            .join("\n");
        Some(text)
    }
}
/// Every advancement, indexed by id and by trigger.
#[derive(Default)]
pub struct Tree {
    pub list: Vec<Advancement>,
    pub by_id: HashMap<String, usize>,
    /// trigger id -> (advancement index, criterion index).
    pub by_trigger: HashMap<String, Vec<(usize, usize)>>,
    /// `recipe_unlocked` criteria by the recipe they name (`index_recipes`);
    /// those naming none in `recipes_any`.
    by_recipe: HashMap<String, Vec<(usize, usize)>>,
    recipes_any: Vec<(usize, usize)>,
    /// The triggers with a criterion that may test what the player looks at
    /// (`index_looking_at`).
    looking_at_triggers: BTreeSet<String>,
    /// The triggers with a criterion that may test an entity's `nbt`
    /// (`index_nbt`).
    nbt_triggers: BTreeSet<String>,
    /// What the criteria of each trigger may ask of the player's level,
    /// statistics, advancements and recipes (`index_player_facts`).
    player_fact_triggers: HashMap<String, FactsAsked>,
    /// The datapack's predicate files when some criterion uses a
    /// `minecraft:reference` condition (`load_predicates`): their ids to
    /// their JSON, for the report-time validator.
    predicates: BTreeMap<String, Value>,
}
/// Which of `PlayerPredicate`'s level, `stats`, `advancements` and `recipes`
/// a trigger's criteria may test: only those are filled in its player view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FactsAsked {
    pub level: bool,
    pub stats: bool,
    pub advancements: bool,
    pub recipes: bool,
}
impl FactsAsked {
    pub const ALL: Self = Self {
        level: true,
        stats: true,
        advancements: true,
        recipes: true,
    };
    /// Asked by either.
    pub fn or(self, other: Self) -> Self {
        Self {
            level: self.level || other.level,
            stats: self.stats || other.stats,
            advancements: self.advancements || other.advancements,
            recipes: self.recipes || other.recipes,
        }
    }
}
/// Whether `v` still uses 1.21.5 condition names (`condition`), which
/// [`normalized_1215`] rewrites to the shape the evaluator matches.
fn has_condition_key(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().any(has_condition_key),
        Value::Object(o) => {
            o.get("condition").is_some_and(Value::is_string)
                || o.values().any(has_condition_key)
        }
        _ => false,
    }
}
/// A 1.21.5-shaped predicate or condition list in the normalized names the
/// evaluators read (`loot::normalize_1215`; idempotent).
fn normalized_1215(v: &Value) -> Value {
    let mut out = v.clone();
    horizon_world::loot::normalize_1215(&mut out);
    out
}
/// What `v` (a predicate, a list of conditions or an item modifier) may ask
/// of the player's level, statistics, advancements and recipes: the fields
/// of its player predicates, and all four for a `minecraft:reference` to a
/// predicate file. Walked without reading anything else, for the commands
/// that test a predicate on the player.
pub fn facts_asked_in(v: &Value) -> FactsAsked {
    // A raw 1.21.5 predicate names `type_specific` as an object with `type`;
    // normalize it so the player-predicate keys below are recognized.
    let normalized = has_condition_key(v).then(|| normalized_1215(v));
    let v = normalized.as_ref().unwrap_or(v);
    let mut asked = FactsAsked::default();
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
        match v {
            Value::Array(list) => todo.extend(list),
            Value::Object(o) => {
                // A predicate file, or (`function`) an item modifier file.
                let kind =
                    (o.get("condition").or_else(|| o.get("type"))).or_else(|| o.get("function"));
                if kind
                    .and_then(Value::as_str)
                    .is_some_and(|k| full(k) == "minecraft:reference")
                {
                    return FactsAsked::ALL;
                }
                for (key, value) in o {
                    if full(key) == "minecraft:type_specific/player"
                        && let Some(p) = value.as_object()
                    {
                        asked = asked.or(FactsAsked {
                            level: p.contains_key("level"),
                            stats: p.contains_key("stats"),
                            advancements: p.contains_key("advancements"),
                            recipes: p.contains_key("recipes"),
                        });
                    }
                    todo.push(value);
                }
            }
            _ => {}
        }
    }
    asked
}
fn frame(v: &Value) -> Frame {
    match v.as_str() {
        Some("goal") => Frame::Goal,
        Some("challenge") => Frame::Challenge,
        _ => Frame::Task,
    }
}
impl Tree {
    /// [`Tree::load`], shared while anyone holds it: a server's advancement
    /// packets (`ServerAdvancements`) and its game's criteria read the same
    /// files, and each kept its own copy (7 MB). A world whose data packs bring
    /// advancements gets its own tree ([`Tree::load_with`]).
    pub fn shared(data: &Path, overlay: &horizon_world::loot::PackOverlay) -> Arc<Tree> {
        if overlay.kind("advancement").next().is_some() {
            return Arc::new(Tree::load_with(data, overlay));
        }
        static TREES: Mutex<Vec<(PathBuf, Weak<Tree>)>> = Mutex::new(Vec::new());
        // Held while loading: a second reader waits for the first one's tree.
        let mut trees = TREES.lock().unwrap_or_else(|e| e.into_inner());
        trees.retain(|(_, tree)| tree.strong_count() > 0);
        if let Some(tree) = trees
            .iter()
            .find(|(path, _)| path == data)
            .and_then(|(_, tree)| tree.upgrade())
        {
            return tree;
        }
        let tree = Arc::new(Tree::load(data));
        trees.push((data.to_path_buf(), Arc::downgrade(&tree)));
        tree
    }
    /// Loads `<data>/<namespace>/advancement/**/*.json`.
    pub fn load(data: &Path) -> Tree {
        Self::load_with(data, &horizon_world::loot::PackOverlay::NONE)
    }
    /// The tree with a world's data packs' advancement files over the game's
    /// own: the top pack's file for each id replaces it.
    pub fn load_with(data: &Path, overlay: &horizon_world::loot::PackOverlay) -> Tree {
        let mut tree = Tree::default();
        let Ok(namespaces) = std::fs::read_dir(data) else {
            return tree;
        };
        // One JSON per id, the packs' over the game's own. Through `json_folder`: from
        // the prepared data file, and read once while a load holds the folder.
        let mut json: BTreeMap<String, Value> = BTreeMap::new();
        for ns in namespaces.flatten() {
            let Ok(folder) = horizon_world::json_folder::read(&ns.path().join("advancement"))
            else {
                continue;
            };
            let ns = ns.file_name().to_string_lossy().into_owned();
            for file in &folder.files {
                if let Ok(v) = serde_json::from_slice::<Value>(file.bytes().unwrap_or_default()) {
                    json.insert(format!("{ns}:{}", file.name), v);
                }
            }
        }
        for (id, files) in overlay.kind("advancement") {
            match serde_json::from_slice::<Value>(horizon_world::loot::PackOverlay::top(files)) {
                Ok(v) => {
                    json.insert(id.to_owned(), v);
                }
                Err(e) => log::warn!("Horizon: pack advancement {id} not loaded: {e}"),
            }
        }
        for (id, v) in json {
            if let Some(a) = parse(&id, &v) {
                let index = tree.list.len();
                for (ci, c) in a.criteria.iter().enumerate() {
                    tree.by_trigger
                        .entry(c.trigger.clone())
                        .or_default()
                        .push((index, ci));
                }
                tree.by_id.insert(id, index);
                tree.list.push(a);
            }
        }
        tree.index_recipes();
        tree.index_looking_at();
        tree.index_nbt();
        tree.index_player_facts();
        // `ServerAdvancementManager.validate`: validate each file once the
        // codec accepted it, logging what the predicate validator finds. Only a
        // criterion naming a reference needs the predicate files read.
        if tree.list.iter().flat_map(|a| &a.criteria).any(|c| {
            let json = c.conditions.json();
            json.contains("\"minecraft:reference\"") || json.contains("\"reference\"")
        }) {
            tree.predicates = load_predicates(data, overlay);
        }
        for (id, report) in tree.validate_report() {
            if let Some(text) = report.report() {
                log::warn!("Found validation problems in advancement {id}: \n{text}");
            }
        }
        tree
    }
    /// `ServerAdvancementManager.validate` over every advancement, in tree
    /// order, plus the parent checks `AdvancementTree.tryInsert`/`addAll`
    /// reports when a parent is missing or forms a cycle. Only advancements
    /// with problems are returned, each with its id.
    pub fn validate_report(&self) -> Vec<(String, ValidationReport)> {
        let mut out = Vec::new();
        for a in &self.list {
            let mut report = a.validate_report_with_predicates(Some(&self.predicates));
            // `Advancement.CODEC` rejects these before the report-time pass;
            // repeating them catches a hand-built tree and keeps the report
            // self-contained.
            if let Err(e) = a.validate() {
                report.push("", e);
            }
            if let Some(parent) = &a.parent {
                match self.by_id.get(parent) {
                    None => report.push("", format!("Parent advancement {parent} not found")),
                    Some(&parent_index) => {
                        let mut seen: BTreeSet<&str> = BTreeSet::new();
                        seen.insert(a.id.as_str());
                        let mut cur = Some(parent_index);
                        while let Some(i) = cur {
                            let link = &self.list[i];
                            if !seen.insert(link.id.as_str()) {
                                report.push("", format!("Advancement parent cycle through {parent}"));
                                break;
                            }
                            cur = match &link.parent {
                                Some(p) => match self.by_id.get(p) {
                                    Some(&pi) => Some(pi),
                                    None => {
                                        report.push(
                                            "",
                                            format!("Parent advancement {p} not found"),
                                        );
                                        break;
                                    }
                                },
                                None => None,
                            };
                        }
                    }
                }
            }
            if !report.is_empty() {
                out.push((a.id.clone(), report));
            }
        }
        out
    }
    /// Index the `recipe_unlocked` criteria by recipe: a grant that unlocks
    /// twenty recipes tested every one of the ~1,300 recipe advancements'
    /// criteria for each (several ms in one tick).
    pub fn index_recipes(&mut self) {
        self.by_recipe.clear();
        self.recipes_any.clear();
        for &(ai, ci) in self
            .by_trigger
            .get("minecraft:recipe_unlocked")
            .into_iter()
            .flatten()
        {
            // `read`: the index alone keeps none of the criteria read.
            let conditions = self.list[ai].criteria[ci].conditions.read();
            match conditions["recipe"]
                .as_str()
                .or_else(|| conditions["recipes"].as_str())
            {
                Some(r) => self
                    .by_recipe
                    .entry(full(r).into_owned())
                    .or_default()
                    .push((ai, ci)),
                None => self.recipes_any.push((ai, ci)),
            }
        }
    }
    /// Index the triggers whose criteria name `looking_at`, or a
    /// `minecraft:reference` to a predicate file that might: the text is
    /// searched, nothing is read.
    pub fn index_looking_at(&mut self) {
        let reference = ["\"minecraft:reference\"", "\"reference\""];
        self.looking_at_triggers = (self.list.iter().flat_map(|a| &a.criteria))
            .filter(|c| {
                let json = c.conditions.json();
                json.contains("\"looking_at\"") || reference.iter().any(|r| json.contains(r))
            })
            .map(|c| c.trigger.clone())
            .collect();
    }
    /// Whether a criterion of `trigger` may test what the player looks at.
    pub fn may_look(&self, trigger: &str) -> bool {
        self.looking_at_triggers.contains(trigger)
    }
    /// Index the triggers whose criteria name `nbt`, or a
    /// `minecraft:reference` to a predicate file that might: the text is
    /// searched, nothing is read.
    pub fn index_nbt(&mut self) {
        let keys = [
            "\"nbt\"",
            "\"minecraft:nbt\"",
            "\"minecraft:reference\"",
            "\"reference\"",
        ];
        self.nbt_triggers = (self.list.iter().flat_map(|a| &a.criteria))
            .filter(|c| {
                let json = c.conditions.json();
                keys.iter().any(|k| json.contains(k))
            })
            .map(|c| c.trigger.clone())
            .collect();
    }
    /// Whether a criterion of `trigger` may test an entity's `nbt`.
    pub fn may_test_nbt(&self, trigger: &str) -> bool {
        self.nbt_triggers.contains(trigger)
    }
    /// Whether any criterion may test an entity's `nbt`.
    pub fn tests_nbt(&self) -> bool {
        !self.nbt_triggers.is_empty()
    }
    /// Index what each trigger's criteria may ask of the player's level,
    /// statistics, advancements and recipes: a player predicate naming the
    /// field, or a `minecraft:reference` to a predicate file that might (all
    /// four). The text is searched, nothing is read.
    pub fn index_player_facts(&mut self) {
        let reference = ["\"minecraft:reference\"", "\"reference\""];
        let mut out: HashMap<String, FactsAsked> = HashMap::new();
        for c in self.list.iter().flat_map(|a| &a.criteria) {
            let json = c.conditions.json();
            let asked = if reference.iter().any(|r| json.contains(r)) {
                FactsAsked::ALL
            } else if json.contains("type_specific/player") {
                FactsAsked {
                    level: json.contains("\"level\""),
                    stats: json.contains("\"stats\""),
                    advancements: json.contains("\"advancements\""),
                    recipes: json.contains("\"recipes\""),
                }
            } else {
                continue;
            };
            if asked == FactsAsked::default() {
                continue;
            }
            let e = out.entry(c.trigger.clone()).or_default();
            *e = e.or(asked);
        }
        self.player_fact_triggers = out;
    }
    /// What a criterion of `trigger` may ask of the player's level,
    /// statistics, advancements and recipes.
    pub fn player_facts_asked(&self, trigger: &str) -> FactsAsked {
        self.player_fact_triggers
            .get(trigger)
            .copied()
            .unwrap_or_default()
    }
    /// The `recipe_unlocked` criteria that could pass for `recipe`, in tree
    /// order (the others name another recipe).
    pub fn recipe_criteria(&self, recipe: &str) -> Vec<(usize, usize)> {
        let mut out = self.recipes_any.clone();
        out.extend(self.by_recipe.get(recipe).into_iter().flatten());
        out.sort_unstable();
        out
    }
    pub fn get(&self, id: &str) -> Option<&Advancement> {
        self.by_id.get(id).map(|&i| &self.list[i])
    }
    /// The order vanilla's `AdvancementTree.nodes` (a Java `HashMap` keyed
    /// by `ResourceLocation`) iterates in, which `grant @s everything` grants
    /// rewards in: Java HashMap bucket order, insertion order within a
    /// bucket. Experience rewards accumulate in f32 in this order.
    pub fn java_order(&self) -> Vec<usize> {
        let ids: Vec<&str> = self.list.iter().map(|a| a.id.as_str()).collect();
        java_hash_map_order(&ids)
    }
}

/// The iteration order of a default `java.util.HashMap` keyed by
/// `ResourceLocation`'s hash (`31 * namespace.hashCode() +
/// path.hashCode()`, spread `h ^ (h >>> 16)`), the keys inserted in `ids`
/// order: buckets 0..capacity-1 (doubling from 16 at load 0.75: 2048 for
/// 1,490 advancements), insertion order within a bucket.
fn java_hash_map_order(ids: &[&str]) -> Vec<usize> {
    let mut capacity = 16usize;
    while ids.len() as f64 > capacity as f64 * 0.75 {
        capacity *= 2;
    }
    java_hash_map_order_at(ids, capacity)
}

/// `java_hash_map_order` with the table size given explicitly: the first
/// the map grows to, or a caller's fixed size (vanilla's 2048).
fn java_hash_map_order_at(ids: &[&str], capacity: usize) -> Vec<usize> {
    let bucket = |id: &str| -> usize {
        let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let h = crate::fastutil_order::java_hash(namespace)
            .wrapping_mul(31)
            .wrapping_add(crate::fastutil_order::java_hash(path));
        let h = h as u32;
        ((h ^ (h >> 16)) as usize) & (capacity - 1)
    };
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); capacity];
    for (i, id) in ids.iter().enumerate() {
        buckets[bucket(id)].push(i);
    }
    buckets.into_iter().flatten().collect()
}

/// The datapack's `data/<ns>/predicate/**/*.json` files, overlaid by the
/// top pack's file for each id. Read only when an advancement's criterion
/// uses a `reference` condition.
fn load_predicates(
    data: &Path,
    overlay: &horizon_world::loot::PackOverlay,
) -> BTreeMap<String, Value> {
    let mut json: BTreeMap<String, Value> = BTreeMap::new();
    if let Ok(namespaces) = std::fs::read_dir(data) {
        for ns in namespaces.flatten() {
            let Ok(folder) = horizon_world::json_folder::read(&ns.path().join("predicate")) else {
                continue;
            };
            let ns = ns.file_name().to_string_lossy().into_owned();
            for file in &folder.files {
                if let Ok(v) = serde_json::from_slice::<Value>(file.bytes().unwrap_or_default()) {
                    json.insert(format!("{ns}:{}", file.name), v);
                }
            }
        }
    }
    for (id, files) in overlay.kind("predicate") {
        if let Ok(v) = serde_json::from_slice::<Value>(horizon_world::loot::PackOverlay::top(files)) {
            json.insert(id.to_owned(), v);
        }
    }
    json
}

/// What `LootContextParamSets` provides a trigger's context-aware predicates.
/// `CriterionValidator` validates every trigger's predicates against
/// `ADVANCEMENT_ENTITY`, except the block-use triggers whose `location`
/// predicates use `ADVANCEMENT_LOCATION` or `BLOCK_USE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConditionContext {
    AdvancementEntity,
    AdvancementLocation,
    BlockUse,
}
impl ConditionContext {
    fn allowed(self) -> &'static [&'static str] {
        match self {
            Self::AdvancementEntity => &["minecraft:this_entity", "minecraft:origin"],
            Self::AdvancementLocation => &[
                "minecraft:this_entity",
                "minecraft:origin",
                "minecraft:tool",
                "minecraft:block_state",
            ],
            Self::BlockUse => &[
                "minecraft:this_entity",
                "minecraft:origin",
                "minecraft:block_state",
            ],
        }
    }
}

/// The 1.21.5 `LootItemConditions` registry ids plus `match_block` (which
/// Horizon's condition predicate also understands).
fn is_condition_type(ty: &str) -> bool {
    matches!(
        ty,
        "minecraft:inverted"
            | "minecraft:any_of"
            | "minecraft:all_of"
            | "minecraft:random_chance"
            | "minecraft:random_chance_with_enchanted_bonus"
            | "minecraft:entity_properties"
            | "minecraft:killed_by_player"
            | "minecraft:entity_scores"
            | "minecraft:block_state_property"
            | "minecraft:match_tool"
            | "minecraft:table_bonus"
            | "minecraft:survives_explosion"
            | "minecraft:damage_source_properties"
            | "minecraft:location_check"
            | "minecraft:weather_check"
            | "minecraft:reference"
            | "minecraft:time_check"
            | "minecraft:value_check"
            | "minecraft:enchantment_active_check"
            | "minecraft:match_block"
    )
}

/// The 1.21.5 `CriteriaTriggers` ids Horizon fires and the game's code names
/// (including the 26.x triggers it already fires).
fn is_known_trigger(trigger: &str) -> bool {
    matches!(
        trigger,
        "minecraft:impossible"
            | "minecraft:player_killed_entity"
            | "minecraft:entity_killed_player"
            | "minecraft:enter_block"
            | "minecraft:inventory_changed"
            | "minecraft:recipe_unlocked"
            | "minecraft:player_hurt_entity"
            | "minecraft:entity_hurt_player"
            | "minecraft:enchanted_item"
            | "minecraft:filled_bucket"
            | "minecraft:brewed_potion"
            | "minecraft:construct_beacon"
            | "minecraft:used_ender_eye"
            | "minecraft:summoned_entity"
            | "minecraft:bred_animals"
            | "minecraft:location"
            | "minecraft:slept_in_bed"
            | "minecraft:cured_zombie_villager"
            | "minecraft:villager_trade"
            | "minecraft:item_durability_changed"
            | "minecraft:levitation"
            | "minecraft:changed_dimension"
            | "minecraft:tick"
            | "minecraft:tame_animal"
            | "minecraft:placed_block"
            | "minecraft:consume_item"
            | "minecraft:effects_changed"
            | "minecraft:used_totem"
            | "minecraft:nether_travel"
            | "minecraft:fishing_rod_hooked"
            | "minecraft:channeled_lightning"
            | "minecraft:shot_crossbow"
            | "minecraft:killed_by_arrow"
            | "minecraft:hero_of_the_village"
            | "minecraft:voluntary_exile"
            | "minecraft:raid_omen"
            | "minecraft:slide_down_block"
            | "minecraft:bee_nest_destroyed"
            | "minecraft:target_hit"
            | "minecraft:item_used_on_block"
            | "minecraft:default_block_use"
            | "minecraft:any_block_use"
            | "minecraft:player_generates_container_loot"
            | "minecraft:thrown_item_picked_up_by_entity"
            | "minecraft:thrown_item_picked_up_by_player"
            | "minecraft:player_interacted_with_entity"
            | "minecraft:player_sheared_equipment"
            | "minecraft:started_riding"
            | "minecraft:lightning_strike"
            | "minecraft:using_item"
            | "minecraft:fall_from_height"
            | "minecraft:ride_entity_in_lava"
            | "minecraft:kill_mob_near_sculk_catalyst"
            | "minecraft:allay_drop_item_on_block"
            | "minecraft:avoid_vibration"
            | "minecraft:recipe_crafted"
            | "minecraft:crafter_recipe_crafted"
            | "minecraft:fall_after_explosion"
            | "minecraft:spear_mobs"
    )
}

fn entity_target_param(target: Option<&str>) -> &'static str {
    match target {
        Some("attacker") => "minecraft:attacking_entity",
        Some("direct_attacker") => "minecraft:direct_attacking_entity",
        Some("attacking_player") => "minecraft:last_damage_player",
        _ => "minecraft:this_entity",
    }
}

fn number_provider_params(v: &Value) -> Vec<&'static str> {
    let Some(o) = v.as_object() else {
        return Vec::new();
    };
    let Some(ty) = o.get("type").and_then(Value::as_str) else {
        // A plain number is a constant provider.
        return Vec::new();
    };
    match &*full(ty) {
        "minecraft:score" => match o.get("target") {
            Some(Value::String(target)) => vec![entity_target_param(Some(target))],
            Some(Value::Object(target))
                if target
                    .get("type")
                    .and_then(Value::as_str)
                    .is_none_or(|k| full(k) == "minecraft:context") =>
            {
                vec![entity_target_param(target.get("target").and_then(Value::as_str))]
            }
            _ => Vec::new(),
        },
        "minecraft:enchantment_level" => vec!["minecraft:enchantment_level"],
        "minecraft:uniform" | "minecraft:binomial" => {
            let mut out = Vec::new();
            for key in ["min", "max", "n", "p"] {
                if let Some(inner) = o.get(key) {
                    out.extend(number_provider_params(inner));
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

fn int_range_params(v: &Value) -> Vec<&'static str> {
    let Some(o) = v.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in ["min", "max"] {
        if let Some(inner) = o.get(key) {
            out.extend(number_provider_params(inner));
        }
    }
    out
}

/// `LootItemCondition.getReferencedContextParams` for a condition JSON.
fn condition_params(ty: &str, o: &serde_json::Map<String, Value>) -> Vec<&'static str> {
    match ty {
        "minecraft:entity_properties" => vec![
            "minecraft:origin",
            entity_target_param(o.get("entity").and_then(Value::as_str)),
        ],
        "minecraft:location_check" => vec!["minecraft:origin"],
        "minecraft:match_tool" => vec!["minecraft:tool"],
        "minecraft:block_state_property" => vec!["minecraft:block_state"],
        "minecraft:damage_source_properties" => {
            vec!["minecraft:origin", "minecraft:damage_source"]
        }
        "minecraft:killed_by_player" => vec!["minecraft:last_damage_player"],
        "minecraft:entity_scores" => {
            vec![entity_target_param(o.get("entity").and_then(Value::as_str))]
        }
        "minecraft:random_chance_with_enchanted_bonus" => vec!["minecraft:attacking_entity"],
        "minecraft:survives_explosion" => vec!["minecraft:explosion_radius"],
        "minecraft:table_bonus" => vec!["minecraft:tool"],
        "minecraft:enchantment_active_check" => vec!["minecraft:enchantment_active"],
        "minecraft:inverted" => o
            .get("term")
            .map(condition_refs_in)
            .unwrap_or_default(),
        "minecraft:value_check" => {
            let mut out = Vec::new();
            if let Some(provider) = o.get("value") {
                out.extend(number_provider_params(provider));
            }
            if let Some(range) = o.get("range") {
                out.extend(int_range_params(range));
            }
            out
        }
        "minecraft:time_check" => o
            .get("value")
            .map(int_range_params)
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn condition_refs_in(v: &Value) -> Vec<&'static str> {
    let Some(o) = v.as_object() else {
        return Vec::new();
    };
    let Some(ty) = o
        .get("condition")
        .or_else(|| o.get("type"))
        .and_then(Value::as_str)
    else {
        return Vec::new();
    };
    let ty = full(ty);
    condition_params(ty.as_ref(), o)
}

fn validate_reference(
    o: &serde_json::Map<String, Value>,
    ctx: ConditionContext,
    report: &mut ValidationReport,
    path: &str,
    predicates: Option<&BTreeMap<String, Value>>,
    visited: &BTreeSet<String>,
) {
    let Some(name) = o.get("name").and_then(Value::as_str) else {
        return;
    };
    let id = full(name).into_owned();
    let Some(predicates) = predicates else {
        report.push(
            path,
            format!("Uses reference to {id}, but references are not allowed"),
        );
        return;
    };
    if visited.contains(&id) {
        report.push(
            path,
            format!("Condition {id} is recursively called"),
        );
        return;
    }
    let Some(predicate) = predicates.get(&id) else {
        report.push(
            path,
            format!("Unknown condition table called {id}"),
        );
        return;
    };
    let mut nested = visited.clone();
    nested.insert(id.clone());
    let child = format!("{path}.{{{id}}}");
    match predicate {
        Value::Array(list) => {
            for (i, statement) in list.iter().enumerate() {
                validate_condition(
                    statement,
                    ctx,
                    report,
                    &format!("{child}.term[{i}]"),
                    Some(predicates),
                    &nested,
                );
            }
        }
        _ => validate_condition(predicate, ctx, report, &child, Some(predicates), &nested),
    }
}

fn validate_condition(
    v: &Value,
    ctx: ConditionContext,
    report: &mut ValidationReport,
    path: &str,
    predicates: Option<&BTreeMap<String, Value>>,
    visited: &BTreeSet<String>,
) {
    let Some(o) = v.as_object() else {
        return;
    };
    let Some(raw_ty) = o
        .get("condition")
        .or_else(|| o.get("type"))
        .and_then(Value::as_str)
    else {
        return;
    };
    let ty_cow = full(raw_ty);
    let ty = ty_cow.as_ref();
    if !is_condition_type(ty) {
        if ty.starts_with("minecraft:") {
            report.push(path, format!("Unknown condition type {ty}"));
        }
        return;
    }
    let mut missing: Vec<&'static str> = condition_params(ty, o)
        .into_iter()
        .filter(|param| !ctx.allowed().contains(param))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    if !missing.is_empty() {
        let names = missing
            .iter()
            .map(|param| format!("<parameter {param}>"))
            .collect::<Vec<_>>()
            .join(", ");
        report.push(
            path,
            format!("Parameters [{names}] are not provided in this context"),
        );
    }
    match ty {
        // `InvertedLootItemCondition.validate` validates its term in the same
        // context and path, without a child.
        "minecraft:inverted" => {
            if let Some(term) = o.get("term") {
                validate_condition(term, ctx, report, path, predicates, visited);
            }
        }
        // `CompositeLootItemCondition.validate`: each term under `.term[i]`.
        "minecraft:all_of" | "minecraft:any_of" => {
            if let Some(terms) = o.get("terms").and_then(Value::as_array) {
                for (i, term) in terms.iter().enumerate() {
                    validate_condition(
                        term,
                        ctx,
                        report,
                        &format!("{path}.term[{i}]"),
                        predicates,
                        visited,
                    );
                }
            }
        }
        "minecraft:reference" => validate_reference(o, ctx, report, path, predicates, visited),
        _ => {}
    }
}

/// `ContextAwarePredicate.validate` / `EntityPredicate.ADVANCEMENT_CODEC`:
/// a list of conditions, or a single inline entity predicate (which is
/// wrapped as an `entity_properties` condition for THIS, whose parameters
/// every advancement context provides).
fn validate_predicate(
    v: &Value,
    ctx: ConditionContext,
    report: &mut ValidationReport,
    path: &str,
    predicates: Option<&BTreeMap<String, Value>>,
) {
    match v {
        Value::Array(list) => {
            for (i, statement) in list.iter().enumerate() {
                validate_condition(
                    statement,
                    ctx,
                    report,
                    &format!("{path}[{i}]"),
                    predicates,
                    &BTreeSet::new(),
                );
            }
        }
        Value::Object(o) => {
            let condition = o.contains_key("condition")
                || o.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|ty| is_condition_type(full(ty).as_ref()));
            if condition {
                validate_condition(v, ctx, report, path, predicates, &BTreeSet::new());
            }
        }
        _ => {}
    }
}

fn validate_criterion(
    c: &Criterion,
    conditions: &Value,
    report: &mut ValidationReport,
    predicates: Option<&BTreeMap<String, Value>>,
) {
    let trigger_cow = full(&c.trigger);
    let trigger = trigger_cow.as_ref();
    // `ImpossibleTrigger.TriggerInstance.validate` is empty.
    if trigger == "minecraft:impossible" {
        return;
    }
    if !is_known_trigger(trigger) {
        report.push(c.name.clone(), format!("Unknown trigger {trigger}"));
    }
    // `SimpleCriterionTrigger.SimpleInstance.validate`:
    // `validator.validateEntity(this.player(), ".player")`.
    if let Some(player) = conditions.get("player") {
        validate_predicate(
            player,
            ConditionContext::AdvancementEntity,
            report,
            &format!("{}.player", c.name),
            predicates,
        );
    }
    let mut entity_fields: &[&str] = &[];
    let mut list_fields: &[&str] = &[];
    let mut location: Option<(&str, ConditionContext)> = None;
    match trigger {
        "minecraft:any_block_use"
        | "minecraft:item_used_on_block"
        | "minecraft:placed_block"
        | "minecraft:allay_drop_item_on_block" => {
            location = Some(("location", ConditionContext::AdvancementLocation));
        }
        "minecraft:default_block_use" => {
            location = Some(("location", ConditionContext::BlockUse));
        }
        "minecraft:bred_animals" => entity_fields = &["parent", "partner", "child"],
        "minecraft:cured_zombie_villager" => entity_fields = &["zombie", "villager"],
        "minecraft:effects_changed" => entity_fields = &["source"],
        "minecraft:fall_after_explosion" => entity_fields = &["cause"],
        "minecraft:fishing_rod_hooked" => entity_fields = &["entity"],
        "minecraft:player_killed_entity"
        | "minecraft:entity_killed_player"
        | "minecraft:kill_mob_near_sculk_catalyst"
        | "minecraft:thrown_item_picked_up_by_entity"
        | "minecraft:thrown_item_picked_up_by_player"
        | "minecraft:player_hurt_entity"
        | "minecraft:player_interacted_with_entity"
        | "minecraft:summoned_entity"
        | "minecraft:tame_animal" => entity_fields = &["entity"],
        "minecraft:lightning_strike" => entity_fields = &["lightning", "bystander"],
        "minecraft:target_hit" => entity_fields = &["projectile"],
        "minecraft:villager_trade" => entity_fields = &["villager"],
        "minecraft:channeled_lightning" | "minecraft:killed_by_arrow" => {
            list_fields = &["victims"];
        }
        _ => {}
    }
    for field in entity_fields {
        if let Some(value) = conditions.get(*field) {
            validate_predicate(
                value,
                ConditionContext::AdvancementEntity,
                report,
                &format!("{}.{field}", c.name),
                predicates,
            );
        }
    }
    if let Some((field, ctx)) = location
        && let Some(value) = conditions.get(field)
    {
        validate_predicate(
            value,
            ctx,
            report,
            &format!("{}.{field}", c.name),
            predicates,
        );
    }
    for field in list_fields {
        if let Some(list) = conditions.get(*field).and_then(Value::as_array) {
            for (i, value) in list.iter().enumerate() {
                validate_predicate(
                    value,
                    ConditionContext::AdvancementEntity,
                    report,
                    &format!("{}.{field}[{i}]", c.name),
                    predicates,
                );
            }
        }
    }
}

/// The `inventory_changed` criteria by the items they need. A criterion whose
/// item predicates include one limited to some items (an id, a `#tag`, a
/// list) can only pass with one of those in the inventory, so an inventory
/// change tests only the criteria of the items it holds, plus those that
/// need no particular item. The same answers as testing them all: the ~1,300
/// recipe advancements each have one, and testing every one of them cost a
/// player 1–4 ms on every tick its inventory changed.
#[derive(Default)]
pub struct InventoryIndex {
    by_item: HashMap<String, Vec<(usize, usize)>>,
    any: Vec<(usize, usize)>,
}
impl InventoryIndex {
    /// `tag` gives a `#tag`'s item ids (none for a tag that doesn't exist,
    /// which matches nothing).
    pub fn build<'t>(tree: &Tree, tag: impl Fn(&str) -> Vec<&'t str>) -> Self {
        fn ids<'t>(v: &Value, tag: &impl Fn(&str) -> Vec<&'t str>, out: &mut Vec<String>) {
            match v {
                Value::String(s) => match s.strip_prefix('#') {
                    Some(t) => out.extend(tag(&full(t)).into_iter().map(str::to_owned)),
                    None => out.push(full(s).into_owned()),
                },
                Value::Array(a) => a.iter().for_each(|x| ids(x, tag, out)),
                _ => {}
            }
        }
        let mut index = Self::default();
        let Some(list) = tree.by_trigger.get("minecraft:inventory_changed") else {
            return index;
        };
        for &(ai, ci) in list {
            let conditions = tree.list[ai].criteria[ci].conditions.read();
            let items = &conditions["items"];
            // `id_matches`: only a string or a list limits the items.
            let limited = items.as_array().and_then(|a| {
                a.iter()
                    .map(|p| &p["items"])
                    .find(|v| v.is_string() || v.is_array())
            });
            match limited {
                Some(v) => {
                    let mut out = Vec::new();
                    ids(v, &tag, &mut out);
                    out.sort();
                    out.dedup();
                    for id in out {
                        index.by_item.entry(id).or_default().push((ai, ci));
                    }
                }
                None => index.any.push((ai, ci)),
            }
        }
        index
    }
    /// The criteria an inventory holding these item ids could pass, in
    /// tree order.
    pub fn candidates<'a>(&self, held: impl IntoIterator<Item = &'a str>) -> Vec<(usize, usize)> {
        let mut out = self.any.clone();
        for id in held {
            if let Some(list) = self.by_item.get(id) {
                out.extend_from_slice(list);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}
fn parse(id: &str, v: &Value) -> Option<Advancement> {
    let criteria: Vec<Criterion> = v["criteria"]
        .as_object()?
        .iter()
        .map(|(name, c)| Criterion {
            name: name.clone(),
            trigger: c["trigger"]
                .as_str()
                .map_or(String::new(), |t| full(t).into_owned()),
            conditions: {
                let mut conditions = c["conditions"].clone();
                horizon_world::loot::normalize_1215(&mut conditions);
                LazyJson::new(&conditions)
            },
        })
        .collect();
    let requirements = match v["requirements"].as_array() {
        Some(r) => r
            .iter()
            .map(|group| {
                group
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect()
            })
            .collect(),
        // AdvancementRequirements.allOf: every criterion.
        None => criteria.iter().map(|c| vec![c.name.clone()]).collect(),
    };
    let d = &v["display"];
    let display = d.is_object().then(|| Display {
        icon: d["icon"]["id"]
            .as_str()
            .unwrap_or("minecraft:air")
            .to_owned(),
        title: d["title"].clone(),
        description: d["description"].clone(),
        frame: frame(&d["frame"]),
        background: d["background"].as_str().map(str::to_owned),
        show_toast: d["show_toast"].as_bool().unwrap_or(true),
        announce: d["announce_to_chat"].as_bool().unwrap_or(true),
        hidden: d["hidden"].as_bool().unwrap_or(false),
    });
    let r = &v["rewards"];
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let advancement = Advancement {
        id: id.to_owned(),
        parent: v["parent"].as_str().map(str::to_owned),
        display,
        criteria,
        requirements,
        rewards: Rewards {
            recipes: strings(&r["recipes"]),
            experience: r["experience"].as_i64().unwrap_or(0) as i32,
            loot: strings(&r["loot"]),
            function: r["function"].as_str().map(|id| full(id).into_owned()),
        },
    };
    match advancement.validate() {
        Ok(()) => Some(advancement),
        Err(e) => {
            log::warn!("Horizon: advancement {id} not loaded: {e}");
            None
        }
    }
}

/// `AdvancementRequirements.validate`: the requirement groups must name
/// exactly the advancement's criteria. An empty group is an error only when
/// there are no criteria at all, as in vanilla.
pub fn validate_requirements(
    requirements: &[Vec<String>],
    criteria: &[&str],
) -> Result<(), String> {
    let criteria: BTreeSet<&str> = criteria.iter().copied().collect();
    let mut named: BTreeSet<&str> = BTreeSet::new();
    for group in requirements {
        if group.is_empty() && criteria.is_empty() {
            return Err("Requirement entry cannot be empty".into());
        }
        for name in group {
            named.insert(name.as_str());
        }
    }
    if named != criteria {
        let missing: Vec<&str> = criteria.difference(&named).copied().collect();
        let unknown: Vec<&str> = named.difference(&criteria).copied().collect();
        return Err(format!(
            "Advancement completion requirements did not exactly match specified criteria. Missing: {missing:?}. Unknown: {unknown:?}"
        ));
    }
    Ok(())
}

/// `CriterionProgress`'s date as saved, "yyyy-MM-dd HH:mm:ss Z", in UTC.
pub fn date_text(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86400);
    let rem = unix_secs.rem_euclid(86400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} +0000",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// A saved date back to milliseconds since the epoch (the network form of
/// `CriterionProgress`), the zone offset applied.
pub fn date_millis(text: &str) -> Option<i64> {
    let (date, rest) = text.trim().split_once(' ')?;
    let (time, zone) = rest.split_once(' ').unwrap_or((rest, "+0000"));
    let mut d = date.split('-').map(|v| v.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|v| v.parse::<i64>().ok());
    let (h, min, sec) = (t.next()??, t.next()??, t.next()??);
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let zone = zone.trim_start_matches(['+', '-']);
    let offset =
        zone.get(0..2)?.parse::<i64>().ok()? * 3600 + zone.get(2..4)?.parse::<i64>().ok()? * 60;
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86400 + h * 3600 + min * 60 + sec - sign * offset) * 1000)
}

/// The player's progress: advancement -> criterion -> obtained date.
#[derive(Default, Clone)]
pub struct Progress {
    pub criteria: BTreeMap<String, BTreeMap<String, String>>,
}
impl Progress {
    pub fn has(&self, adv: &str, criterion: &str) -> bool {
        self.criteria
            .get(adv)
            .is_some_and(|m| m.contains_key(criterion))
    }
    /// `AdvancementProgress.isDone`.
    pub fn done(&self, a: &Advancement) -> bool {
        !a.requirements.is_empty()
            && a.requirements
                .iter()
                .all(|group| group.iter().any(|c| self.has(&a.id, c)))
    }
    /// Completed requirement groups and their count (the screen's tooltip).
    pub fn counts(&self, a: &Advancement) -> (usize, usize) {
        let done = a
            .requirements
            .iter()
            .filter(|g| g.iter().any(|c| self.has(&a.id, c)))
            .count();
        (done, a.requirements.len())
    }
    pub fn grant(&mut self, adv: &str, criterion: &str, date: &str) -> bool {
        let m = self.criteria.entry(adv.to_owned()).or_default();
        if m.contains_key(criterion) {
            return false;
        }
        m.insert(criterion.to_owned(), date.to_owned());
        true
    }
    pub fn revoke(&mut self, adv: &str, criterion: &str) -> bool {
        self.criteria
            .get_mut(adv)
            .is_some_and(|m| m.remove(criterion).is_some())
    }
    pub fn from_json(v: &Value) -> Progress {
        let mut p = Progress::default();
        if let Some(o) = v.as_object() {
            for (adv, entry) in o {
                if adv == "DataVersion" {
                    continue;
                }
                if let Some(c) = entry["criteria"].as_object() {
                    let m = p.criteria.entry(adv.clone()).or_default();
                    for (k, d) in c {
                        m.insert(k.clone(), d.as_str().unwrap_or("").to_owned());
                    }
                }
            }
        }
        p
    }
    pub fn to_json(&self, tree: &Tree, data_version: i32) -> Value {
        let mut o = serde_json::Map::new();
        for (adv, m) in &self.criteria {
            if m.is_empty() {
                continue;
            }
            let done = tree.get(adv).is_some_and(|a| self.done(a));
            o.insert(
                adv.clone(),
                serde_json::json!({ "criteria": m, "done": done }),
            );
        }
        o.insert("DataVersion".into(), data_version.into());
        Value::Object(o)
    }
}

/// What predicates may ask about the world.
pub trait World {
    fn dimension(&self) -> &str;
    /// Effective rain/thunder booleans, including the level's dimension rules.
    fn weather(&self) -> (bool, bool);
    fn biome(&self, pos: [i32; 3]) -> String;
    fn structures(&self, pos: [i32; 3]) -> Vec<String>;
    /// Block name and properties.
    fn block(&self, pos: [i32; 3]) -> (String, BTreeMap<String, String>);
    fn fluid(&self, pos: [i32; 3]) -> Option<String>;
    fn can_see_sky(&self, pos: [i32; 3]) -> bool;
    fn light(&self, pos: [i32; 3]) -> i32;
    fn smokey(&self, pos: [i32; 3]) -> bool;
    fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool;
    /// The item registry for prototype defaults (`jukebox_playable`,
    /// `attribute_modifiers`, empty `bundle_contents`/`container`, ...).
    fn items(&self) -> Option<&Items> {
        None
    }
    /// The block entity's `saveWithFullMetadata` at `pos`, `None` without one.
    fn block_entity_nbt(&self, _pos: [i32; 3]) -> Option<horizon_world::nbt::Tag> {
        None
    }
}
/// One `ItemAttributeModifiers.Entry` as item predicates see it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttributeModifierView {
    pub attribute: String,
    pub id: String,
    pub amount: f64,
    pub operation: String,
    pub slot: String,
}
/// An item stack as predicates see it.
#[derive(Clone, Debug, Default)]
pub struct ItemView {
    pub id: String,
    pub count: u32,
    pub damage: u32,
    pub enchantments: Vec<(String, u32)>,
    pub potion: Option<String>,
    pub custom_name: bool,
    /// `minecraft:jukebox_playable`: present (direct or inline), and the
    /// song's key when it is a direct holder.
    pub jukebox_playable: bool,
    pub jukebox_song: Option<String>,
    /// `minecraft:attribute_modifiers`: None when the component is absent.
    pub attribute_modifiers: Option<Vec<AttributeModifierView>>,
    /// `minecraft:bundle_contents`: None when the component is absent.
    pub bundle_contents: Option<Vec<ItemView>>,
    /// `minecraft:container`'s non-empty items: None when the component is absent.
    pub container: Option<Vec<ItemView>>,
    /// `minecraft:fireworks`: flight duration and explosions.
    pub fireworks: Option<(u8, Vec<FireworkExplosion>)>,
    /// `minecraft:firework_explosion`.
    pub firework_explosion: Option<FireworkExplosion>,
    /// `minecraft:writable_book_content`'s raw pages: None when absent.
    pub writable_pages: Option<Vec<String>>,
    /// `minecraft:written_book_content`.
    pub written: Option<WrittenBook>,
}
/// An entity as predicates see it.
#[derive(Clone, Debug, Default)]
pub struct EntityView {
    pub kind: String,
    pub position: [f64; 3],
    pub on_fire: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub flying: bool,
    pub baby: bool,
    pub on_ground: bool,
    /// mainhand, offhand, head, chest, legs, feet, body.
    pub equipment: [Option<ItemView>; 7],
    pub vehicle: Option<Box<EntityView>>,
    /// `Entity.getPassengers`, for `PassengerPredicate`.
    pub passengers: Vec<EntityView>,
    /// Player: what it looks at within 100 blocks (`PlayerPredicate.lookingAt`).
    pub looking_at: Option<Box<EntityView>>,
    pub effects: Vec<(String, i32, i32)>,
    /// Player: game mode name.
    pub gamemode: Option<String>,
    /// Player: the sneak input is held (`Input.shift`, what `input.sneak`
    /// asks; not the sneaking pose).
    pub input_sneak: bool,
    /// Player: its level, statistics, advancements and recipes, as far as
    /// they were filled.
    pub player_facts: PlayerFacts,
    /// Lightning: entities it struck.
    pub struck: Vec<EntityView>,
    /// Lightning: blocks it set on fire (`LightningBolt.blocksSetOnFire`).
    pub blocks_set_on_fire: i32,
    pub fishing_open_water: Option<bool>,
    pub variant: Option<String>,
    /// The data components the entity reports (`Entity.get`): id and value.
    pub components: Vec<(String, String)>,
    /// The entity as saved (`NbtPredicate.getEntityTagToCompare`), for
    /// `minecraft:nbt`; built only when a criterion may ask (`Tree::tests_nbt`).
    pub nbt: Option<horizon_world::nbt::Tag>,
    /// `Entity.getKnownMovement` in blocks per tick (`MovementPredicate`).
    pub velocity: [f64; 3],
    /// `Entity.fallDistance`.
    pub fall_distance: f64,
    /// `Entity.getTeam`'s name (`EntityPredicate.team`).
    pub team: Option<String>,
    /// `Entity.mainSupportingBlockPos`, for `getBlockPosBelowThatAffectsMyMovement`.
    pub supporting: Option<[i32; 3]>,
    /// `Mob.getTarget` (`EntityPredicate.targetedEntity`).
    pub target: Option<Box<EntityView>>,
    /// `Entity.getSlot` stacks by slot id (`SlotsPredicate`); absent slots are
    /// empty stacks, as `SlotAccess.NULL.get()` is `ItemStack.EMPTY`.
    pub slot_items: BTreeMap<i32, ItemView>,
}
/// What `PlayerPredicate` reads of a player beyond its entity. Each part is
/// filled only when a criterion may ask for it (`Tree::player_facts_asked`);
/// a predicate that asks for a part left `None` fails.
#[derive(Clone, Default)]
pub struct PlayerFacts {
    /// `Player.experienceLevel`.
    pub level: Option<i32>,
    /// `ServerStatsCounter`: stat type -> stat id -> value, both namespaced.
    pub stats: Option<BTreeMap<String, BTreeMap<String, i32>>>,
    /// `PlayerAdvancements`: the loaded advancements and the player's
    /// progress in them.
    pub advancements: Option<(Arc<Tree>, Progress)>,
    /// `ServerRecipeBook`: the known recipe ids.
    pub recipes: Option<BTreeSet<String>>,
}
impl std::fmt::Debug for PlayerFacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerFacts")
            .field("level", &self.level)
            .field("stats", &self.stats)
            .field(
                "advancements",
                &self.advancements.as_ref().map(|(_, p)| p.criteria.len()),
            )
            .field("recipes", &self.recipes.as_ref().map(BTreeSet::len))
            .finish()
    }
}
fn range_f(v: &Value, x: f64) -> bool {
    match v {
        Value::Null => true,
        Value::Number(n) => n.as_f64().is_some_and(|n| (n - x).abs() < 1e-9),
        Value::Object(o) => {
            o.get("min").and_then(Value::as_f64).is_none_or(|m| x >= m)
                && o.get("max").and_then(Value::as_f64).is_none_or(|m| x <= m)
        }
        _ => false,
    }
}
pub fn range_i(v: &Value, x: i64) -> bool {
    range_f(v, x as f64)
}
/// `MinMaxBounds.Doubles.matchesSqr`: the bounds are squared and compared with x².
fn range_sqr(v: &Value, x_sq: f64) -> bool {
    match v {
        Value::Null => true,
        Value::Number(n) => n.as_f64().is_some_and(|n| (n * n - x_sq).abs() < 1e-9),
        Value::Object(o) => {
            let bound = |k: &str| o.get(k).and_then(Value::as_f64).map(|n| n * n);
            bound("min").is_none_or(|m| x_sq >= m) && bound("max").is_none_or(|m| x_sq <= m)
        }
        _ => false,
    }
}
/// `MovementPredicate.matches`: the velocity (already scaled by 20) in the x,
/// y and z bounds, the squared speed bounds, and the fall distance.
pub fn movement_matches(v: &Value, x: f64, y: f64, z: f64, fall_distance: f64) -> bool {
    range_f(&v["x"], x)
        && range_f(&v["y"], y)
        && range_f(&v["z"], z)
        && range_sqr(&v["speed"], x * x + y * y + z * z)
        && range_sqr(&v["horizontal_speed"], x * x + z * z)
        && range_f(&v["vertical_speed"], y.abs())
        && range_f(&v["fall_distance"], fall_distance)
}
/// The recipe a `recipe_crafted` or `crafter_recipe_crafted` criterion names:
/// 1.21.5's `recipe_id`, else 26.x's `recipes`. A criterion naming none
/// is the Null the matchers read as "any recipe", as vanilla's optional field.
pub fn recipe_condition(c: &Value) -> &Value {
    if c.get("recipe_id").is_some() {
        &c["recipe_id"]
    } else {
        &c["recipes"]
    }
}
/// `Identifier.parse`: an id written without a namespace is a `minecraft:` one.
pub fn full(id: &str) -> std::borrow::Cow<'_, str> {
    if id.contains(':') {
        id.into()
    } else {
        format!("minecraft:{id}").into()
    }
}
/// The entry of a map keyed by registry ids (`Identifier.parse` on the key),
/// such as an item predicate's `components` or `predicates`.
fn keyed<'a>(map: &'a Value, id: &str) -> Option<&'a Value> {
    map.as_object()?
        .iter()
        .find(|(k, _)| full(k) == id)
        .map(|(_, v)| v)
}
/// A registry id, `#tag`, or list matched against one id.
pub fn id_matches(v: &Value, registry: &str, id: &str, w: &dyn World) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => match s.strip_prefix('#') {
            Some(tag) => w.in_tag(registry, &full(tag), id),
            None => full(s) == id,
        },
        Value::Array(a) => a.iter().any(|x| id_matches(x, registry, id, w)),
        _ => false,
    }
}
/// `PotionsPredicate`: the potion in a `HolderSet`, plus a `CollectionPredicate`
/// over the potion's effects (`contains`, `count`, `size`).
pub fn potions(v: &Value, potion: Option<&str>, w: &dyn World) -> bool {
    if v.is_null() {
        return true;
    }
    if !v["potions"].is_null() && !potion.is_some_and(|p| id_matches(&v["potions"], "potion", p, w))
    {
        return false;
    }
    let c = &v["effects"];
    if c.is_null() {
        return true;
    }
    let effects: Vec<(String, i32, i32)> = potion
        .and_then(crate::brewing::potion)
        .map(|d| {
            d.effects
                .iter()
                .map(|(id, dur, amp)| (format!("minecraft:{id}"), *amp, *dur))
                .collect()
        })
        .unwrap_or_default();
    // `MobEffectsPredicate.test`: the one listed effect, amplifier and duration.
    let test = |pred: &Value, e: &(String, i32, i32)| {
        pred.as_object().is_some_and(|m| {
            m.iter()
                .find(|(k, _)| full(k) == e.0)
                .is_some_and(|(_, want)| {
                    range_i(&want["amplifier"], i64::from(e.1))
                        && range_i(&want["duration"], i64::from(e.2))
                        && want["ambient"].as_bool().is_none_or(|b| !b)
                        && want["visible"].as_bool().is_none_or(|b| b)
                })
        })
    };
    c["contains"]
        .as_array()
        .is_none_or(|l| l.iter().all(|p| effects.iter().any(|e| test(p, e))))
        && c["count"].as_array().is_none_or(|l| {
            l.iter().all(|entry| {
                let n = effects.iter().filter(|e| test(&entry["test"], e)).count();
                range_i(&entry["count"], n as i64)
            })
        })
        && range_i(&c["size"], effects.len() as i64)
}
/// `ItemPredicate`.
pub fn item(v: &Value, it: &ItemView, w: &dyn World) -> bool {
    if v.is_null() {
        return true;
    }
    if !id_matches(&v["items"], "item", &it.id, w) {
        return false;
    }
    if !range_i(&v["count"], i64::from(it.count)) {
        return false;
    }
    // Data components: exact matches on the few the data uses.
    let comps = &v["components"];
    if let Some(p) = keyed(comps, "minecraft:potion_contents").and_then(Value::as_str)
        && !it.potion.as_deref().is_some_and(|h| full(h) == full(p))
    {
        return false;
    }
    if let Some(d) = keyed(comps, "minecraft:damage").and_then(Value::as_u64)
        && u64::from(it.damage) != d
    {
        return false;
    }
    let preds = &v["predicates"];
    if let Some(list) = keyed(preds, "minecraft:enchantments").and_then(Value::as_array) {
        for e in list {
            let ok = it.enchantments.iter().any(|(id, lvl)| {
                id_matches(&e["enchantments"], "enchantment", id, w)
                    && range_i(&e["levels"], i64::from(*lvl))
            });
            if !ok {
                return false;
            }
        }
    }
    if let Some(d) = keyed(preds, "minecraft:damage").and_then(Value::as_object) {
        let damage = Value::Object(d.clone());
        if !range_i(&damage["damage"], i64::from(it.damage)) {
            return false;
        }
    }
    if let Some(p) = keyed(preds, "minecraft:attribute_modifiers")
        && !attribute_modifiers_predicate(p, it, w)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:bundle_contents")
        && !bundle_contents_predicate(p, it, w)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:container")
        && !container_predicate(p, it, w)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:firework_explosion")
        && !firework_explosion_predicate(p, it)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:fireworks")
        && !fireworks_predicate(p, it)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:jukebox_playable")
        && !jukebox_playable_predicate(p, it, w)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:writable_book_content")
        && !writable_book_predicate(p, it)
    {
        return false;
    }
    if let Some(p) = keyed(preds, "minecraft:written_book_content")
        && !written_book_predicate(p, it)
    {
        return false;
    }
    true
}
/// `CollectionPredicate.test` over `elems`: `contains` (each listed
/// predicate matched by some element), `count` (each `{test, count}` entry's
/// matching count in bounds) and `size` (element count in bounds).
pub fn collection_matches<T>(c: &Value, elems: &[T], test: impl Fn(&Value, &T) -> bool) -> bool {
    if c.is_null() {
        return true;
    }
    c["contains"]
        .as_array()
        .is_none_or(|l| l.iter().all(|p| elems.iter().any(|e| test(p, e))))
        && c["count"].as_array().is_none_or(|l| {
            l.iter().all(|entry| {
                let n = elems.iter().filter(|e| test(&entry["test"], e)).count();
                range_i(&entry["count"], n as i64)
            })
        })
        && range_i(&c["size"], elems.len() as i64)
}
/// `AttributeModifiersPredicate.EntryPredicate.test`: one modifier entry's
/// attribute, id, amount range, operation and slot group.
fn attribute_modifier_matches(p: &Value, m: &AttributeModifierView, w: &dyn World) -> bool {
    id_matches(&p["attribute"], "attribute", &m.attribute, w)
        && p["id"].as_str().is_none_or(|id| full(id) == full(&m.id))
        && range_f(&p["amount"], m.amount)
        && p["operation"].as_str().is_none_or(|op| op == m.operation)
        && p["slot"].as_str().is_none_or(|slot| slot == m.slot)
}
/// `AttributeModifiersPredicate.matches`: the component must be present;
/// its optional `modifiers` collection predicate tests the entries.
fn attribute_modifiers_predicate(p: &Value, it: &ItemView, w: &dyn World) -> bool {
    let Some(entries) = &it.attribute_modifiers else {
        return false;
    };
    if p["modifiers"].is_null() {
        return true;
    }
    collection_matches(&p["modifiers"], entries, |ep, m| {
        attribute_modifier_matches(ep, m, w)
    })
}
/// `BundlePredicate.matches`: `minecraft:bundle_contents` over the items in
/// the bundle (`BundleContents.items()`).
fn bundle_contents_predicate(p: &Value, it: &ItemView, w: &dyn World) -> bool {
    let Some(items) = &it.bundle_contents else {
        return false;
    };
    if p["items"].is_null() {
        return true;
    }
    collection_matches(&p["items"], items, |ip, view| item(ip, view, w))
}
/// `ContainerPredicate.matches`: `minecraft:container` over
/// `ItemContainerContents.nonEmptyItems()`.
fn container_predicate(p: &Value, it: &ItemView, w: &dyn World) -> bool {
    let Some(items) = &it.container else {
        return false;
    };
    if p["items"].is_null() {
        return true;
    }
    collection_matches(&p["items"], items, |ip, view| item(ip, view, w))
}
/// `FireworkExplosionPredicate.FireworkPredicate.test`: shape, twinkle and
/// trail, each optional.
fn firework_predicate_matches(p: &Value, e: &FireworkExplosion) -> bool {
    p["shape"]
        .as_str()
        .is_none_or(|shape| shape == e.shape.name())
        && p["has_twinkle"]
            .as_bool()
            .is_none_or(|twinkle| twinkle == e.twinkle)
        && p["has_trail"]
            .as_bool()
            .is_none_or(|trail| trail == e.trail)
}
/// `FireworkExplosionPredicate.matches`: the `minecraft:firework_explosion`
/// component must be present and pass its predicate.
fn firework_explosion_predicate(p: &Value, it: &ItemView) -> bool {
    it.firework_explosion
        .as_ref()
        .is_some_and(|e| firework_predicate_matches(p, e))
}
/// `FireworksPredicate.matches`: the `minecraft:fireworks` component's
/// optional `explosions` collection predicate and `flight_duration` bounds.
fn fireworks_predicate(p: &Value, it: &ItemView) -> bool {
    let Some((flight, explosions)) = &it.fireworks else {
        return false;
    };
    if !p["explosions"].is_null()
        && !collection_matches(&p["explosions"], explosions, |ep, e| {
            firework_predicate_matches(ep, e)
        })
    {
        return false;
    }
    range_i(&p["flight_duration"], i64::from(*flight))
}
/// `JukeboxPlayablePredicate.matches`: the component must be present; its
/// optional `song` holder set must contain the playable song's key.
fn jukebox_playable_predicate(p: &Value, it: &ItemView, w: &dyn World) -> bool {
    if !it.jukebox_playable {
        return false;
    }
    if p["song"].is_null() {
        return true;
    }
    it.jukebox_song
        .as_deref()
        .is_some_and(|song| id_matches(&p["song"], "jukebox_song", song, w))
}
/// `WritableBookPredicate.matches`: the `minecraft:writable_book_content`
/// component's raw pages against an optional `pages` collection predicate.
fn writable_book_predicate(p: &Value, it: &ItemView) -> bool {
    let Some(pages) = &it.writable_pages else {
        return false;
    };
    if p["pages"].is_null() {
        return true;
    }
    collection_matches(&p["pages"], pages, |pp, page| {
        pp.as_str() == Some(page.as_str())
    })
}
/// `WrittenBookPredicate.matches`: author, raw title, generation bounds,
/// resolved flag and the optional `pages` collection predicate of raw page
/// components.
fn written_book_predicate(p: &Value, it: &ItemView) -> bool {
    let Some(book) = &it.written else {
        return false;
    };
    if let Some(author) = p["author"].as_str()
        && author != book.author
    {
        return false;
    }
    if let Some(title) = p["title"].as_str()
        && title != book.title
    {
        return false;
    }
    if !range_i(&p["generation"], i64::from(book.generation)) {
        return false;
    }
    if let Some(resolved) = p["resolved"].as_bool()
        && resolved != book.resolved
    {
        return false;
    }
    if !p["pages"].is_null() {
        let tags: Vec<horizon_world::nbt::Tag> = (0..book.pages.len())
            .map(|i| {
                if book.page_tags.len() == book.pages.len() {
                    book.page_tags[i].clone()
                } else {
                    horizon_world::nbt::Tag::String(book.pages[i].as_str().into())
                }
            })
            .collect();
        if !collection_matches(&p["pages"], &tags, |pp, tag| {
            WrittenBook::component_tag(pp) == *tag
        }) {
            return false;
        }
    }
    true
}
fn nbt_string(t: &horizon_world::nbt::Tag) -> Option<String> {
    match t {
        horizon_world::nbt::Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
fn nbt_f64(t: &horizon_world::nbt::Tag) -> Option<f64> {
    use horizon_world::nbt::Tag;
    match t {
        Tag::Byte(v) => Some(f64::from(*v)),
        Tag::Short(v) => Some(f64::from(*v)),
        Tag::Int(v) => Some(f64::from(*v)),
        Tag::Long(v) => Some(*v as f64),
        Tag::Float(bits) => Some(f64::from(f32::from_bits(*bits))),
        Tag::Double(bits) => Some(f64::from_bits(*bits)),
        _ => None,
    }
}
/// The `minecraft:attribute_modifiers` list of a stack's component patch.
fn attribute_modifiers_from_tag(tag: &horizon_world::nbt::Tag) -> Vec<AttributeModifierView> {
    let horizon_world::nbt::Tag::List(entries) = tag else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            Some(AttributeModifierView {
                attribute: entry.get("type").and_then(nbt_string)?,
                id: entry.get("id").and_then(nbt_string)?,
                amount: entry.get("amount").and_then(nbt_f64)?,
                operation: entry
                    .get("operation")
                    .and_then(nbt_string)
                    .unwrap_or_else(|| "add_value".into()),
                slot: entry
                    .get("slot")
                    .and_then(nbt_string)
                    .unwrap_or_else(|| "any".into()),
            })
        })
        .collect()
}
/// An item stack as item predicates see it, including the prototype
/// defaults `items` gives (`entity.get` reads the patched component map). A
/// `!component` patch removes the component.
pub fn item_view(s: &ItemStack, items: Option<&Items>) -> ItemView {
    let info: Option<&ItemInfo> = items.and_then(|items| items.get(&s.item));
    let data = s.data();
    let removed = |id: &str| data.is_some_and(|d| d.other(&format!("!{id}")).is_some());
    let own = |id: &str| data.and_then(|d| d.other(id));
    let has_default = |id: &str| info.is_some_and(|i| i.components.iter().any(|c| c == id));
    let attribute_modifiers = if removed("minecraft:attribute_modifiers") {
        None
    } else if let Some(tag) = own("minecraft:attribute_modifiers") {
        Some(attribute_modifiers_from_tag(tag))
    } else if has_default("minecraft:attribute_modifiers") {
        Some(
            info.map(|i| {
                i.modifiers
                    .iter()
                    .map(
                        |(attribute, id, amount, operation, slot)| AttributeModifierView {
                            attribute: attribute.clone(),
                            id: id.clone(),
                            amount: *amount,
                            operation: operation.clone(),
                            slot: slot.clone(),
                        },
                    )
                    .collect()
            })
            .unwrap_or_default(),
        )
    } else {
        None
    };
    let (jukebox_playable, jukebox_song) = if removed("minecraft:jukebox_playable") {
        (false, None)
    } else if let Some(tag) = own("minecraft:jukebox_playable") {
        match tag {
            horizon_world::nbt::Tag::String(song) => (true, Some(song.to_string_lossy())),
            _ => (true, None),
        }
    } else if has_default("minecraft:jukebox_playable") {
        (true, info.and_then(|i| i.jukebox_song.clone()))
    } else if let Some(song) = info.and_then(|i| i.jukebox_song.clone()) {
        (true, Some(song))
    } else {
        (false, None)
    };
    let inside = data.map_or(&[][..], |d| &d.bundle_contents[..]);
    let bundle_contents = if removed("minecraft:bundle_contents") {
        None
    } else if !inside.is_empty() || has_default("minecraft:bundle_contents") {
        Some(inside.iter().map(|s| item_view(s, items)).collect())
    } else {
        None
    };
    let slots = data.map_or(&[][..], |d| &d.container[..]);
    let container = if removed("minecraft:container") {
        None
    } else if !slots.is_empty() || has_default("minecraft:container") {
        Some(slots.iter().map(|(_, s)| item_view(s, items)).collect())
    } else {
        None
    };
    let fireworks = if removed("minecraft:fireworks") {
        None
    } else if let Some(f) = data.and_then(|d| d.fireworks.clone()) {
        Some(f)
    } else if has_default("minecraft:fireworks") {
        Some((1, Vec::new()))
    } else {
        None
    };
    let firework_explosion = if removed("minecraft:firework_explosion") {
        None
    } else {
        data.and_then(|d| d.firework_explosion.clone())
    };
    let pages = data.map_or(&[][..], |d| &d.writable_pages[..]);
    let writable_pages = if removed("minecraft:writable_book_content") {
        None
    } else if !pages.is_empty() || has_default("minecraft:writable_book_content") {
        Some(pages.to_vec())
    } else {
        None
    };
    let written = if removed("minecraft:written_book_content") {
        None
    } else {
        data.and_then(|d| d.written.clone())
    };
    ItemView {
        id: s.item.to_string(),
        count: s.count,
        damage: s.damage,
        enchantments: s
            .enchantments()
            .iter()
            .map(|(id, l)| (id.to_string(), *l))
            .collect(),
        potion: s.potion().map(str::to_owned),
        custom_name: s.custom_name().is_some(),
        jukebox_playable,
        jukebox_song,
        attribute_modifiers,
        bundle_contents,
        container,
        fireworks,
        firework_explosion,
        writable_pages,
        written,
    }
}
/// `LockCode.canUnlock`: a spectator opens any container; otherwise the
/// player's main hand must match the lock's `ItemPredicate`. An empty hand
/// holds nothing to match (`getMainHandItem` is `ItemStack.EMPTY`), while
/// `LockCode.NO_LOCK`'s empty predicate takes any stack.
pub fn can_unlock(
    lock: &Value,
    spectator: bool,
    main_hand: Option<&ItemView>,
    w: &dyn World,
) -> bool {
    let empty = ItemView::default();
    spectator || item(lock, main_hand.unwrap_or(&empty), w)
}
/// `BlockPredicate`.
pub fn block(v: &Value, pos: [i32; 3], w: &dyn World) -> bool {
    if v.is_null() {
        return true;
    }
    let (name, props) = w.block(pos);
    if !id_matches(&v["blocks"], "block", &name, w) {
        return false;
    }
    if let Some(state) = v["state"].as_object() {
        for (k, want) in state {
            let have = props.get(k).cloned().unwrap_or_default();
            let ok = match want {
                Value::String(s) => have == *s,
                Value::Bool(b) => have == b.to_string(),
                Value::Number(n) => have == n.to_string(),
                Value::Object(_) => have.parse::<f64>().is_ok_and(|h| range_f(want, h)),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
    }
    // `matchesBlockEntity`: the block entity's data holds the pattern
    // (`NbtPredicate.matches`, `NbtUtils.compareNbt`); no block entity fails.
    if !v["nbt"].is_null() {
        let pattern = match &v["nbt"] {
            Value::String(s) => horizon_world::nbt::parse_snbt(s).ok().map(|(t, _)| t),
            Value::Object(_) => Some(crate::scoreboard::json_to_tag(&v["nbt"])),
            _ => None,
        }
        .filter(|t| matches!(t, horizon_world::nbt::Tag::Compound(_)));
        if !pattern.is_some_and(|pattern| {
            crate::nbt_path::compare_nbt(&pattern, w.block_entity_nbt(pos).as_ref())
        }) {
            return false;
        }
    }
    true
}
/// `LocationPredicate`.
pub fn location(v: &Value, p: [f64; 3], w: &dyn World) -> bool {
    if v.is_null() {
        return true;
    }
    let pos = [
        p[0].floor() as i32,
        p[1].floor() as i32,
        p[2].floor() as i32,
    ];
    let posv = &v["position"];
    if !range_f(&posv["x"], p[0]) || !range_f(&posv["y"], p[1]) || !range_f(&posv["z"], p[2]) {
        return false;
    }
    if let Some(d) = v["dimension"].as_str()
        && full(d) != w.dimension()
    {
        return false;
    }
    if !v["biomes"].is_null() && !id_matches(&v["biomes"], "worldgen/biome", &w.biome(pos), w) {
        return false;
    }
    if !v["structures"].is_null() {
        let here = w.structures(pos);
        if !here
            .iter()
            .any(|s| id_matches(&v["structures"], "worldgen/structure", s, w))
        {
            return false;
        }
    }
    if let Some(b) = v["can_see_sky"].as_bool()
        && b != w.can_see_sky(pos)
    {
        return false;
    }
    if let Some(b) = v["smokey"].as_bool()
        && b != w.smokey(pos)
    {
        return false;
    }
    if !v["light"].is_null() && !range_i(&v["light"]["light"], i64::from(w.light(pos))) {
        return false;
    }
    if !v["block"].is_null() && !block(&v["block"], pos, w) {
        return false;
    }
    if !v["fluid"].is_null() {
        let Some(f) = w.fluid(pos) else {
            return false;
        };
        if !id_matches(&v["fluid"]["fluids"], "fluid", &f, w) {
            return false;
        }
    }
    true
}
/// The slot ids of one `SlotRange` name (`SlotRanges` in 1.21.5).
fn slot_ids(name: &str) -> Option<Vec<i32>> {
    if name == "contents" {
        return Some(vec![0]);
    }
    let parse_range = |prefix: &str, base: i32, count: i32| -> Option<Option<Vec<i32>>> {
        let rest = name.strip_prefix(prefix)?;
        if rest == "*" {
            return Some(Some((base..base + count).collect()));
        }
        let i: i32 = rest.parse().ok()?;
        (0 <= i && i < count).then(|| Some(vec![base + i]))
    };
    for (prefix, base, count) in [
        ("container.", 0, 54),
        ("hotbar.", 0, 9),
        ("inventory.", 9, 27),
        ("enderchest.", 200, 27),
        ("villager.", 300, 8),
        ("horse.", 500, 15),
        ("player.crafting.", 500, 4),
    ] {
        if let Some(found) = parse_range(prefix, base, count) {
            return found;
        }
    }
    Some(match name {
        "weapon" | "weapon.mainhand" => vec![98],
        "weapon.offhand" => vec![99],
        "weapon.*" => vec![98, 99],
        "armor.head" => vec![103],
        "armor.chest" => vec![102],
        "armor.legs" => vec![101],
        "armor.feet" => vec![100],
        "armor.body" => vec![105],
        "armor.*" => vec![103, 102, 101, 100, 105],
        "saddle" => vec![106],
        "horse.chest" | "player.cursor" => vec![499],
        _ => return None,
    })
}
/// `SlotsPredicate.matchSlots`: any of the slot ids holds a stack matching `pred`.
pub fn match_slots(e: &EntityView, pred: &Value, slots: &[i32], w: &dyn World) -> bool {
    slots.iter().any(|id| {
        let stack = e.slot_items.get(id).cloned().unwrap_or_default();
        item(pred, &stack, w)
    })
}
/// `SlotsPredicate.matches`: every listed slot range has a slot whose stack
/// matches the range's item predicate.
pub fn slots_match(v: &Value, e: &EntityView, w: &dyn World) -> bool {
    v.as_object().is_some_and(|m| {
        m.iter().all(|(range, pred)| {
            let Some(ids) = slot_ids(range) else {
                return false;
            };
            match_slots(e, pred, &ids, w)
        })
    })
}
/// `Entity.getBlockPosBelowThatAffectsMyMovement` = `Entity.getOnPos(0.500001F)`.
fn movement_affected_block(e: &EntityView, w: &dyn World) -> [i32; 3] {
    let offset = f64::from(horizon_world::movement_support::MOVEMENT_SUPPORT_OFFSET);
    let y = (e.position[1] - offset).floor() as i32;
    if let Some(s) = e.supporting {
        let (name, _) = w.block(s);
        // Over 0.5 only walls and fence gates keep the supporting block's
        // column (the fence test is `offset <= 0.5` in `Entity.getOnPos`).
        if name.ends_with("_wall") || name.ends_with("_fence_gate") {
            return s;
        }
        return [s[0], y, s[2]];
    }
    [
        e.position[0].floor() as i32,
        y,
        e.position[2].floor() as i32,
    ]
}
/// `DataComponentExactPredicate.test` on an entity: every expected
/// component equals what the entity reports (absent ones never match).
fn components(expected: &Value, have: &[(String, String)]) -> bool {
    expected.as_object().is_some_and(|o| {
        o.iter().all(|(id, want)| {
            let id = full(id);
            want.as_str().is_some_and(|want| {
                have.iter()
                    .any(|(k, v)| full(k) == id && full(v) == full(want))
            })
        })
    })
}
/// `DistancePredicate.matches` between two points.
pub fn distance(v: &Value, a: [f64; 3], b: [f64; 3]) -> bool {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    range_f(&v["x"], d[0].abs())
        && range_f(&v["y"], d[1].abs())
        && range_f(&v["z"], d[2].abs())
        && range_f(&v["horizontal"], (d[0] * d[0] + d[2] * d[2]).sqrt())
        && range_f(
            &v["absolute"],
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(),
        )
}
/// `EntityPredicate` (26.x keyed sub-predicates).
pub fn entity(v: &Value, e: &EntityView, w: &dyn World, origin: [f64; 3]) -> bool {
    if v.is_null() {
        return true;
    }
    let Some(o) = v.as_object() else {
        return false;
    };
    for (key, p) in o {
        // `EntityPredicate.CODEC`: the keys are sub-predicate type ids.
        let ok = match &*full(key) {
            "minecraft:entity_type" => id_matches(p, "entity_type", &e.kind, w),
            "minecraft:location" => location(p, e.position, w),
            "minecraft:stepping_on" => {
                location(p, [e.position[0], e.position[1] - 0.5, e.position[2]], w)
            }
            "minecraft:distance" => distance(p, e.position, origin),
            // `MovementPredicate.matches`: `getKnownMovement().scale(20)` and
            // the fall distance.
            "minecraft:movement" => {
                let v = e.velocity;
                movement_matches(p, v[0] * 20.0, v[1] * 20.0, v[2] * 20.0, e.fall_distance)
            }
            // `MovementAffectedByPredicate.matches` (1.21.5's
            // `movement_affected_by` field): the block below the entity that
            // affects its movement, at that block's centre.
            "minecraft:movement_affected_by" => {
                let b = movement_affected_block(e, w);
                location(
                    p,
                    [
                        f64::from(b[0]) + 0.5,
                        f64::from(b[1]),
                        f64::from(b[2]) + 0.5,
                    ],
                    w,
                )
            }
            // `TeamPredicate.matches` / 1.21.5 `EntityPredicate.team`.
            "minecraft:team" => p
                .as_str()
                .is_some_and(|want| e.team.as_deref() == Some(want)),
            // `TargetedEntityPredicate.matches` / 1.21.5
            // `EntityPredicate.targeted_entity`: a mob's target.
            "minecraft:targeted_entity" => {
                e.target.as_ref().is_some_and(|t| entity(p, t, w, origin))
            }
            // `SlotsPredicate.matches` / 1.21.5 `EntityPredicate.slots`.
            "minecraft:slots" => slots_match(p, e, w),
            "minecraft:flags" => {
                let f = |k: &str, have: bool| p[k].as_bool().is_none_or(|want| want == have);
                f("is_on_fire", e.on_fire)
                    && f("is_sneaking", e.sneaking)
                    && f("is_sprinting", e.sprinting)
                    && f("is_swimming", e.swimming)
                    && f("is_flying", e.flying)
                    && f("is_baby", e.baby)
                    && f("is_on_ground", e.on_ground)
            }
            "minecraft:equipment" => {
                let slots = [
                    "mainhand", "offhand", "head", "chest", "legs", "feet", "body",
                ];
                slots.iter().enumerate().all(|(i, s)| {
                    p[*s].is_null()
                        || e.equipment[i]
                            .as_ref()
                            .is_some_and(|it| item(&p[*s], it, w))
                })
            }
            "minecraft:vehicle" => e
                .vehicle
                .as_ref()
                .is_some_and(|veh| entity(p, veh, w, origin)),
            // PassengerPredicate.matches: any passenger matches the nested predicate.
            "minecraft:passenger" => e
                .passengers
                .iter()
                .any(|passenger| entity(p, passenger, w, origin)),
            "minecraft:effects" => p.as_object().is_some_and(|m| {
                m.iter().all(|(id, want)| {
                    e.effects.iter().any(|(eid, amp, dur)| {
                        *eid == full(id)
                            && range_i(&want["amplifier"], i64::from(*amp))
                            && range_i(&want["duration"], i64::from(*dur))
                    })
                })
            }),
            // `EntityNbtPredicate.matches`: the entity's compound holds the
            // pattern (`NbtUtils.compareNbt`); no compound known fails.
            "minecraft:nbt" => p.as_str().is_some_and(|s| {
                horizon_world::nbt::parse_snbt(s).is_ok_and(|(pattern, _)| {
                    crate::nbt_path::compare_nbt(&pattern, e.nbt.as_ref())
                })
            }),
            "minecraft:type_specific/player" => {
                // `PlayerPredicate.matches`: `instanceof ServerPlayer` first,
                // then the game mode, what it looks at and its `input`.
                e.kind == "minecraft:player"
                    && p["gamemode"].as_array().is_none_or(|modes| {
                        e.gamemode
                            .as_deref()
                            .is_some_and(|g| modes.iter().any(|m| m.as_str() == Some(g)))
                    })
                    && (p["looking_at"].is_null()
                        || e.looking_at
                            .as_ref()
                            .is_some_and(|t| entity(&p["looking_at"], t, w, origin)))
                    && (p["input"].is_null() || input(&p["input"], e))
                    && player_facts(p, &e.player_facts)
            }
            "minecraft:type_specific/lightning" => {
                range_i(&p["blocks_set_on_fire"], i64::from(e.blocks_set_on_fire))
                    && (p["entity_struck"].is_null()
                        || e.struck
                            .iter()
                            .any(|s| entity(&p["entity_struck"], s, w, origin)))
            }
            "minecraft:type_specific/fishing_hook" => p["in_open_water"]
                .as_bool()
                .is_none_or(|want| e.fishing_open_water == Some(want)),
            "minecraft:components" => components(p, &e.components),
            "minecraft:predicates" => true,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}
/// The rest of `PlayerPredicate.matches` (expected from it): the experience
/// level in the `level` bounds; each `stats` entry's value (0 when never
/// counted) in its bounds; each listed recipe known or not as asked; each
/// listed advancement loaded, and done or not, or each named criterion of it
/// granted or not. A field asked of facts that weren't filled fails.
fn player_facts(p: &Value, f: &PlayerFacts) -> bool {
    let level = &p["level"];
    if !level.is_null() && !f.level.is_some_and(|l| range_i(level, i64::from(l))) {
        return false;
    }
    let stats = &p["stats"];
    if !stats.is_null() {
        let Some(list) = stats.as_array() else {
            return false;
        };
        // `StatMatcher.matches`: the counter's value for the type's stat.
        let ok = list.is_empty()
            || f.stats.as_ref().is_some_and(|counts| {
                list.iter().all(|m| {
                    let (Some(ty), Some(stat)) = (m["type"].as_str(), m["stat"].as_str()) else {
                        return false;
                    };
                    let value = counts
                        .get(&*full(ty))
                        .and_then(|of| of.get(&*full(stat)))
                        .copied()
                        .unwrap_or(0);
                    range_i(&m["value"], i64::from(value))
                })
            });
        if !ok {
            return false;
        }
    }
    let recipes = &p["recipes"];
    if !recipes.is_null() {
        let Some(map) = recipes.as_object() else {
            return false;
        };
        let ok = map.is_empty()
            || f.recipes.as_ref().is_some_and(|known| {
                map.iter().all(|(id, want)| {
                    want.as_bool()
                        .is_some_and(|want| known.contains(&*full(id)) == want)
                })
            });
        if !ok {
            return false;
        }
    }
    let advancements = &p["advancements"];
    if !advancements.is_null() {
        let Some(map) = advancements.as_object() else {
            return false;
        };
        let ok = map.is_empty()
            || f.advancements.as_ref().is_some_and(|(tree, progress)| {
                map.iter().all(|(id, want)| {
                    // An advancement that isn't loaded matches nothing.
                    let Some(a) = tree.get(&full(id)) else {
                        return false;
                    };
                    match want {
                        // `AdvancementDonePredicate`.
                        Value::Bool(want) => progress.done(a) == *want,
                        // `AdvancementCriterionsPredicate`: a criterion the
                        // advancement doesn't have matches nothing.
                        Value::Object(criteria) => criteria.iter().all(|(name, want)| {
                            want.as_bool().is_some_and(|want| {
                                a.criteria.iter().any(|c| c.name == *name)
                                    && progress.has(&a.id, name) == want
                            })
                        }),
                        _ => false,
                    }
                })
            });
        if !ok {
            return false;
        }
    }
    true
}
/// `InputPredicate.matches`: the player's held inputs. The sneak input is
/// what the game holds; the other inputs have no source here yet and count
/// as unconstrained.
fn input(p: &Value, e: &EntityView) -> bool {
    p["sneak"]
        .as_bool()
        .is_none_or(|want| want == e.input_sneak)
}
/// `KilledByArrowTrigger.TriggerInstance.matches`: the weapon, each listed
/// victim condition matched by a distinct victim, and the count of entity types.
pub fn killed_by_arrow(
    c: &Value,
    me: &EntityView,
    victims: &[EntityView],
    weapon: Option<&ItemView>,
    w: &dyn World,
) -> bool {
    fn ctx<'a>(e: &'a EntityView, me: &EntityView) -> Entities<'a> {
        Entities {
            this: Some(e),
            origin: me.position,
            tool: None,
            block_pos: None,
        }
    }
    if !conditions(&c["player"], &ctx(me, me), w) {
        return false;
    }
    if !c["fired_from_weapon"].is_null()
        && !weapon.is_some_and(|it| item(&c["fired_from_weapon"], it, w))
    {
        return false;
    }
    let mut left: Vec<&EntityView> = victims.iter().collect();
    for want in c["victims"].as_array().into_iter().flatten() {
        let Some(i) = left.iter().position(|e| conditions(want, &ctx(e, me), w)) else {
            return false;
        };
        left.remove(i);
    }
    let kinds: BTreeSet<&str> = victims.iter().map(|e| e.kind.as_str()).collect();
    range_i(&c["unique_entity_types"], kinds.len() as i64)
}
/// `KilledTrigger.TriggerInstance.matches`: the player, the other entity
/// (the one killed, or the killer for `entity_killed_player`) and the
/// killing blow (none: any `killing_blow` fails).
pub fn killed(
    c: &Value,
    me: &EntityView,
    target: &EntityView,
    blow: Option<&DamageView>,
    w: &dyn World,
) -> bool {
    let pctx = Entities {
        this: Some(me),
        origin: me.position,
        tool: None,
        block_pos: None,
    };
    let ectx = Entities {
        this: Some(target),
        ..pctx
    };
    let blow_ok = c["killing_blow"].is_null()
        || blow.is_some_and(|d| damage_source(&c["killing_blow"], d, w, me.position));
    conditions(&c["player"], &pctx, w) && conditions(&c["entity"], &ectx, w) && blow_ok
}
/// A blow recorded by its damage type and causing entity, as `killing_blow`
/// sees it: the projectile those types name is the direct entity, at `at`;
/// otherwise the causing entity dealt it itself (`DamageSource.isDirect`).
pub fn recorded_blow(kind: String, source: Option<EntityView>, at: [f64; 3]) -> DamageView {
    let projectile = match kind.as_str() {
        "minecraft:arrow" => Some("minecraft:arrow"),
        "minecraft:fireball" | "minecraft:small_fireball" => Some("minecraft:fireball"),
        "minecraft:wither_skull" => Some("minecraft:wither_skull"),
        "minecraft:fireworks" => Some("minecraft:firework_rocket"),
        _ => None,
    };
    DamageView {
        kind,
        is_direct: projectile.is_none(),
        direct: match projectile {
            Some(kind) => Some(EntityView {
                kind: kind.into(),
                position: at,
                ..Default::default()
            }),
            None => source.clone(),
        },
        source,
        ..Default::default()
    }
}
/// A damage event as `DamagePredicate` sees it.
#[derive(Clone, Debug, Default)]
pub struct DamageView {
    /// The damage type id (`minecraft:arrow`).
    pub kind: String,
    /// `DamageSource.getDirectEntity` and `getEntity`.
    pub direct: Option<EntityView>,
    pub source: Option<EntityView>,
    /// `DamageSource.isDirect`: the direct entity is the causing one.
    pub is_direct: bool,
    /// The damage before and after the shield took its share.
    pub original: f32,
    pub actual: f32,
    pub blocked: bool,
}
/// `DamagePredicate`, with its `DamageSourcePredicate` as `type`.
pub fn damage(v: &Value, d: &DamageView, w: &dyn World, origin: [f64; 3]) -> bool {
    if v.is_null() {
        return true;
    }
    let by = |key: &str, e: &Option<EntityView>| {
        v[key].is_null() || e.as_ref().is_some_and(|e| entity(&v[key], e, w, origin))
    };
    if !range_f(&v["dealt"], f64::from(d.original))
        || !range_f(&v["taken"], f64::from(d.actual))
        || !by("source_entity", &d.source)
        || v["blocked"].as_bool().is_some_and(|b| b != d.blocked)
    {
        return false;
    }
    damage_source(&v["type"], d, w, origin)
}
/// `DamageSourcePredicate`: the damage type's tags and the entities behind it.
pub fn damage_source(ty: &Value, d: &DamageView, w: &dyn World, origin: [f64; 3]) -> bool {
    if ty.is_null() {
        return true;
    }
    let tags_ok = ty["tags"].as_array().into_iter().flatten().all(|t| {
        // `TagPredicate`: a `HolderSet`, like `id_matches`.
        id_matches(&t["id"], "damage_type", &d.kind, w) == t["expected"].as_bool().unwrap_or(true)
    });
    let direct_ok = ty["direct_entity"].is_null()
        || d.direct
            .as_ref()
            .is_some_and(|e| entity(&ty["direct_entity"], e, w, origin));
    let source_ok = ty["source_entity"].is_null()
        || d.source
            .as_ref()
            .is_some_and(|e| entity(&ty["source_entity"], e, w, origin));
    tags_ok && direct_ok && source_ok && ty["is_direct"].as_bool().is_none_or(|b| b == d.is_direct)
}
/// The entities a loot-style condition list may refer to.
pub struct Entities<'a> {
    pub this: Option<&'a EntityView>,
    pub origin: [f64; 3],
    pub tool: Option<&'a ItemView>,
    pub block_pos: Option<[i32; 3]>,
}
/// Conditions shared by item/entity interactions and thrown-item pickups.
pub fn item_entity(
    v: &Value,
    player: &EntityView,
    target: &EntityView,
    stack: &ItemView,
    w: &dyn World,
) -> bool {
    let pctx = Entities {
        this: Some(player),
        origin: player.position,
        tool: None,
        block_pos: None,
    };
    let ectx = Entities {
        this: Some(target),
        ..pctx
    };
    conditions(&v["player"], &pctx, w)
        && conditions(&v["entity"], &ectx, w)
        && item(&v["item"], stack, w)
}

/// `RecipeCraftedTrigger.TriggerInstance.matches`: each ingredient predicate
/// takes a different one of the stacks used, in order.
pub fn recipe_ingredients(v: &Value, used: &[ItemView], w: &dyn World) -> bool {
    let Some(preds) = v.as_array() else {
        return true;
    };
    let mut remaining: Vec<&ItemView> = used.iter().collect();
    preds.iter().all(|p| {
        let Some(i) = remaining.iter().position(|it| item(p, it, w)) else {
            return false;
        };
        remaining.remove(i);
        true
    })
}

thread_local! {
    /// The random source `random_chance` reads while a command evaluates a
    /// predicate: the game's level RNG, installed by [`with_random`].
    static LOOT_RANDOM: RefCell<Option<LegacyRandom>> = const { RefCell::new(None) };
    /// Advancement criteria predicates have no game RNG in hand; vanilla's
    /// `LootContext.Builder` creates a fresh source for them.
    static TRIGGER_RANDOM: RefCell<Option<LegacyRandom>> = const { RefCell::new(None) };
}
/// Runs `f` with `rng` as the source of `random_chance` draws, returning
/// `f`'s value and the advanced generator (`LootContext.getRandom`).
pub fn with_random<R>(rng: LegacyRandom, f: impl FnOnce() -> R) -> (R, LegacyRandom) {
    let previous = LOOT_RANDOM.with(|slot| slot.borrow_mut().replace(rng));
    let out = f();
    let used = LOOT_RANDOM.with(|slot| slot.borrow_mut().take());
    LOOT_RANDOM.with(|slot| *slot.borrow_mut() = previous);
    (out, used.unwrap_or_else(LegacyRandom::unseeded))
}
/// `LootContext.getRandom().nextFloat()`.
fn random_float() -> f32 {
    LOOT_RANDOM.with(|slot| {
        if let Some(rng) = slot.borrow_mut().as_mut() {
            return rng.next_float();
        }
        TRIGGER_RANDOM.with(|slot| {
            let mut slot = slot.borrow_mut();
            slot.get_or_insert_with(LegacyRandom::unseeded).next_float()
        })
    })
}

/// A `ContextAwarePredicate`: a list of loot conditions (or one condition).
/// Raw 1.21.5 JSON (`condition`, flat entity predicate fields) is normalized
/// before evaluation; criteria conditions were normalized when parsed, so
/// they skip the copy.
pub fn conditions(v: &Value, ctx: &Entities, w: &dyn World) -> bool {
    if has_condition_key(v) {
        let normalized = normalized_1215(v);
        conditions_normalized(&normalized, ctx, w)
    } else {
        conditions_normalized(v, ctx, w)
    }
}
fn conditions_normalized(v: &Value, ctx: &Entities, w: &dyn World) -> bool {
    match v {
        Value::Null => true,
        Value::Array(list) => list.iter().all(|c| conditions_normalized(c, ctx, w)),
        Value::Object(o) if o.contains_key("condition") || o.contains_key("type") => {
            let ty = o
                .get("condition")
                .or_else(|| o.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match &*full(ty) {
                "minecraft:entity_properties" => ctx
                    .this
                    .is_some_and(|e| entity(&v["predicate"], e, w, ctx.origin)),
                "minecraft:location_check" => {
                    let base = ctx.block_pos.map_or(ctx.origin, |b| {
                        [
                            f64::from(b[0]) + 0.5,
                            f64::from(b[1]) + 0.5,
                            f64::from(b[2]) + 0.5,
                        ]
                    });
                    let off = [
                        v["offsetX"].as_f64().unwrap_or(0.0),
                        v["offsetY"].as_f64().unwrap_or(0.0),
                        v["offsetZ"].as_f64().unwrap_or(0.0),
                    ];
                    location(
                        &v["predicate"],
                        [base[0] + off[0], base[1] + off[1], base[2] + off[2]],
                        w,
                    )
                }
                "minecraft:match_block" => ctx.block_pos.is_some_and(|b| block(v, b, w)),
                "minecraft:block_state_property" => ctx.block_pos.is_some_and(|b| {
                    let mut pred = serde_json::Map::new();
                    pred.insert("blocks".into(), v["block"].clone());
                    if !v["properties"].is_null() {
                        pred.insert("state".into(), v["properties"].clone());
                    }
                    block(&Value::Object(pred), b, w)
                }),
                "minecraft:match_tool" => ctx.tool.is_some_and(|t| item(&v["predicate"], t, w)),
                "minecraft:weather_check" => {
                    // WeatherCheck.test: absent fields impose no constraint.
                    let (rain, thunder) = w.weather();
                    v["raining"].as_bool().is_none_or(|r| r == rain)
                        && v["thundering"].as_bool().is_none_or(|t| t == thunder)
                }
                // `LootItemRandomChanceCondition.test`: `nextFloat() < chance`.
                "minecraft:random_chance" => {
                    let chance = v["chance"].as_f64().unwrap_or(0.0) as f32;
                    random_float() < chance
                }
                "minecraft:inverted" => !conditions_normalized(&v["term"], ctx, w),
                "minecraft:all_of" => v["terms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .all(|t| conditions_normalized(t, ctx, w)),
                "minecraft:any_of" => v["terms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|t| conditions_normalized(t, ctx, w)),
                _ => false,
            }
        }
        // An inline entity predicate (old-style): normalize its flat 1.21.5
        // fields like an `entity_properties` condition's `predicate`.
        Value::Object(_) => {
            let wrapped = serde_json::json!({
                "condition": "minecraft:entity_properties",
                "predicate": v,
            });
            let normalized = normalized_1215(&wrapped);
            ctx.this
                .is_some_and(|e| entity(&normalized["predicate"], e, w, ctx.origin))
        }
        _ => false,
    }
}

/// One node of `TreeNodePosition`, the Walker layout of a display tree.
struct Place {
    adv: usize,
    parent: Option<usize>,
    previous: Option<usize>,
    child_index: i32,
    children: Vec<usize>,
    ancestor: usize,
    thread: Option<usize>,
    x: i32,
    y: f32,
    modifier: f32,
    change: f32,
    shift: f32,
}
struct Layout<'a> {
    tree: &'a Tree,
    kids: &'a [Vec<usize>],
    nodes: Vec<Place>,
}
impl Layout<'_> {
    fn build(
        &mut self,
        adv: usize,
        parent: Option<usize>,
        previous: Option<usize>,
        child_index: i32,
        depth: i32,
    ) -> usize {
        let me = self.nodes.len();
        self.nodes.push(Place {
            adv,
            parent,
            previous,
            child_index,
            children: Vec::new(),
            ancestor: me,
            thread: None,
            x: depth,
            y: -1.0,
            modifier: 0.0,
            change: 0.0,
            shift: 0.0,
        });
        let mut prev = None;
        for &c in &self.kids[adv] {
            prev = self.add_child(me, c, prev);
        }
        me
    }
    fn add_child(&mut self, me: usize, adv: usize, mut prev: Option<usize>) -> Option<usize> {
        if self.tree.list[adv].display.is_some() {
            let index = self.nodes[me].children.len() as i32 + 1;
            let depth = self.nodes[me].x + 1;
            let c = self.build(adv, Some(me), prev, index, depth);
            self.nodes[me].children.push(c);
            Some(c)
        } else {
            for &g in &self.kids[adv] {
                prev = self.add_child(me, g, prev);
            }
            prev
        }
    }
    fn first_walk(&mut self, v: usize) {
        let children = self.nodes[v].children.clone();
        let previous = self.nodes[v].previous;
        if children.is_empty() {
            self.nodes[v].y = previous.map_or(0.0, |p| self.nodes[p].y + 1.0);
            return;
        }
        let mut default_ancestor: Option<usize> = None;
        for &c in &children {
            self.first_walk(c);
            default_ancestor = Some(self.apportion(c, default_ancestor.unwrap_or(c)));
        }
        self.execute_shifts(v);
        let mid = (self.nodes[children[0]].y + self.nodes[children[children.len() - 1]].y) / 2.0;
        if let Some(p) = previous {
            self.nodes[v].y = self.nodes[p].y + 1.0;
            self.nodes[v].modifier = self.nodes[v].y - mid;
        } else {
            self.nodes[v].y = mid;
        }
    }
    fn second_walk(&mut self, v: usize, mod_sum: f32, depth: i32, mut min: f32) -> f32 {
        self.nodes[v].y += mod_sum;
        self.nodes[v].x = depth;
        min = min.min(self.nodes[v].y);
        let m = self.nodes[v].modifier;
        for c in self.nodes[v].children.clone() {
            min = self.second_walk(c, mod_sum + m, depth + 1, min);
        }
        min
    }
    fn third_walk(&mut self, v: usize, offset: f32) {
        self.nodes[v].y += offset;
        for c in self.nodes[v].children.clone() {
            self.third_walk(c, offset);
        }
    }
    fn execute_shifts(&mut self, v: usize) {
        let (mut shift, mut change) = (0.0, 0.0);
        for c in self.nodes[v].children.clone().into_iter().rev() {
            let n = &mut self.nodes[c];
            n.y += shift;
            n.modifier += shift;
            change += n.change;
            shift += n.shift + change;
        }
    }
    fn previous_or_thread(&self, v: usize) -> Option<usize> {
        self.nodes[v]
            .thread
            .or_else(|| self.nodes[v].children.first().copied())
    }
    fn next_or_thread(&self, v: usize) -> Option<usize> {
        self.nodes[v]
            .thread
            .or_else(|| self.nodes[v].children.last().copied())
    }
    fn apportion(&mut self, v: usize, mut default_ancestor: usize) -> usize {
        let Some(previous) = self.nodes[v].previous else {
            return default_ancestor;
        };
        let parent = self.nodes[v].parent.unwrap_or(v);
        let (mut vir, mut vor, mut vil) = (v, v, previous);
        let mut vol = self.nodes[parent].children[0];
        let mut sir = self.nodes[v].modifier;
        let mut sor = sir;
        let mut sil = self.nodes[vil].modifier;
        let mut sol = self.nodes[vol].modifier;
        while let (Some(l), Some(r)) = (self.next_or_thread(vil), self.previous_or_thread(vir)) {
            vil = l;
            vir = r;
            vol = self.previous_or_thread(vol).unwrap_or(vol);
            vor = self.next_or_thread(vor).unwrap_or(vor);
            self.nodes[vor].ancestor = v;
            let shift = self.nodes[vil].y + sil - (self.nodes[vir].y + sir) + 1.0;
            if shift > 0.0 {
                let a = self.ancestor_of(vil, v, default_ancestor);
                self.move_subtree(a, v, shift);
                sir += shift;
                sor += shift;
            }
            sil += self.nodes[vil].modifier;
            sir += self.nodes[vir].modifier;
            sol += self.nodes[vol].modifier;
            sor += self.nodes[vor].modifier;
        }
        if let Some(l) = self.next_or_thread(vil)
            && self.next_or_thread(vor).is_none()
        {
            self.nodes[vor].thread = Some(l);
            self.nodes[vor].modifier += sil - sor;
        } else {
            if let Some(r) = self.previous_or_thread(vir)
                && self.previous_or_thread(vol).is_none()
            {
                self.nodes[vol].thread = Some(r);
                self.nodes[vol].modifier += sir - sol;
            }
            default_ancestor = v;
        }
        default_ancestor
    }
    fn move_subtree(&mut self, me: usize, right: usize, shift: f32) {
        let subtrees = (self.nodes[right].child_index - self.nodes[me].child_index) as f32;
        if subtrees != 0.0 {
            self.nodes[right].change -= shift / subtrees;
            self.nodes[me].change += shift / subtrees;
        }
        let r = &mut self.nodes[right];
        r.shift += shift;
        r.y += shift;
        r.modifier += shift;
    }
    fn ancestor_of(&self, me: usize, other: usize, default_ancestor: usize) -> usize {
        let a = self.nodes[me].ancestor;
        let siblings = self.nodes[other]
            .parent
            .map(|p| &self.nodes[p].children[..])
            .unwrap_or(&[]);
        if siblings.contains(&a) {
            a
        } else {
            default_ancestor
        }
    }
}
impl Tree {
    /// Each advancement's children in `AdvancementTree.addAll` order: the
    /// sorted list, a parent listed after its child inserting it a pass later.
    pub fn children(&self) -> Vec<Vec<usize>> {
        let mut kids = vec![Vec::new(); self.list.len()];
        let mut inserted = vec![false; self.list.len()];
        let mut pending: Vec<usize> = (0..self.list.len()).collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|&i| {
                let parent = match &self.list[i].parent {
                    None => None,
                    Some(p) => match self.by_id.get(p) {
                        Some(&p) if inserted[p] => Some(p),
                        _ => return true,
                    },
                };
                if let Some(p) = parent {
                    kids[p].push(i);
                }
                inserted[i] = true;
                false
            });
            if pending.len() == before {
                break;
            }
        }
        kids
    }
    /// `AdvancementVisibilityEvaluator`: done advancements, their
    /// ancestors, and unhidden ones within two levels of a done one.
    pub fn visible(&self, kids: &[Vec<usize>], done: impl Fn(usize) -> bool) -> Vec<bool> {
        #[derive(Clone, Copy, PartialEq)]
        enum Rule {
            Show,
            Hide,
            Same,
        }
        fn walk(
            tree: &Tree,
            kids: &[Vec<usize>],
            done: &dyn Fn(usize) -> bool,
            i: usize,
            stack: &mut Vec<Rule>,
            out: &mut [bool],
        ) -> bool {
            let me = done(i);
            let rule = match &tree.list[i].display {
                None => Rule::Hide,
                Some(_) if me => Rule::Show,
                Some(d) if d.hidden => Rule::Hide,
                Some(_) => Rule::Same,
            };
            let mut any = me;
            stack.push(rule);
            for &c in &kids[i] {
                any |= walk(tree, kids, done, c, stack, out);
            }
            let near = stack
                .iter()
                .rev()
                .take(3)
                .find(|r| **r != Rule::Same)
                .is_some_and(|r| *r == Rule::Show);
            stack.pop();
            out[i] = any || near;
            any
        }
        let mut out = vec![false; self.list.len()];
        for (i, a) in self.list.iter().enumerate() {
            if a.parent.is_none() {
                let mut stack = vec![Rule::Same; 3];
                walk(self, kids, &done, i, &mut stack, &mut out);
            }
        }
        out
    }
    /// `AdvancementTree.repositionNodes`: (column, row) of every displayed
    /// advancement under a displayed root.
    pub fn layout(&self) -> Vec<Option<(i32, f32)>> {
        let kids = self.children();
        let mut out = vec![None; self.list.len()];
        for (i, a) in self.list.iter().enumerate() {
            if a.parent.is_some() || a.display.is_none() {
                continue;
            }
            let mut l = Layout {
                tree: self,
                kids: &kids,
                nodes: Vec::new(),
            };
            let root = l.build(i, None, None, 1, 0);
            l.first_walk(root);
            let y = l.nodes[root].y;
            let min = l.second_walk(root, 0.0, 0, y);
            if min < 0.0 {
                l.third_walk(root, -min);
            }
            for n in &l.nodes {
                out[n.adv] = Some((n.x, n.y));
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn advancement_validation_requires_criteria_and_matching_requirements() {
        let adv = |v: serde_json::Value| parse("test:a", &v);
        assert!(adv(json!({"criteria": {}})).is_none());
        assert!(
            adv(json!({
                "criteria": {"a": {"trigger": "minecraft:tick"}},
                "requirements": [["a"], ["b"]]
            }))
            .is_none()
        );
        let ok = adv(json!({
            "criteria": {"a": {"trigger": "minecraft:tick"}, "b": {"trigger": "minecraft:tick"}},
            "requirements": [["a"], ["a", "b"]]
        }))
        .unwrap();
        assert_eq!(
            ok.requirements,
            [vec!["a".to_owned()], vec!["a".to_owned(), "b".to_owned()]]
        );
        let a = Advancement {
            id: "test:a".into(),
            parent: None,
            display: None,
            criteria: vec![Criterion {
                name: "a".into(),
                trigger: "minecraft:tick".into(),
                conditions: LazyJson::new(&json!({})),
            }],
            requirements: vec![vec!["a".into()]],
            rewards: Rewards::default(),
        };
        assert_eq!(a.validate(), Ok(()));
        assert_eq!(
            validate_requirements(&[Vec::new()], &[]),
            Err("Requirement entry cannot be empty".into())
        );
        let mut bad = a.clone();
        bad.requirements = vec![vec!["b".into()]];
        let err = bad.validate().unwrap_err();
        assert!(err.contains("did not exactly match"), "{err}");
        assert!(err.contains("Missing: [\"a\"]"), "{err}");
        assert!(err.contains("Unknown: [\"b\"]"), "{err}");
        let empty = Advancement {
            criteria: Vec::new(),
            requirements: Vec::new(),
            ..a
        };
        assert_eq!(
            empty.validate(),
            Err("Advancement criteria cannot be empty".into())
        );
    }

    /// `Advancement.validate(ProblemReporter, HolderGetter.Provider)` and
    /// `CriterionValidator`: each trigger instance validates its context-aware
    /// predicates against the context its context set provides, and references
    /// resolve against the predicate files. Problems are collected, never
    /// rejecting the advancement.
    #[test]
    fn report_time_validation_collects_trigger_context_problems() {
        let adv = |criteria: Value| {
            parse("pack:test", &json!({"criteria": criteria})).expect("an advancement")
        };
        // An item_used_on_block location has TOOL and BLOCK_STATE.
        let valid = adv(json!({
            "c": {"trigger": "minecraft:item_used_on_block", "conditions": {"location": [
                {"condition": "minecraft:location_check", "predicate": {}},
                {"condition": "minecraft:match_tool", "predicate": {"items": "minecraft:stick"}},
                {"condition": "minecraft:block_state_property", "block": "minecraft:stone"}
            ]}}
        }));
        let report = valid.validate_report();
        assert!(report.is_empty(), "{:?}", report.entries);

        // In a player condition only THIS_ENTITY and ORIGIN are provided.
        let tool = adv(json!({
            "c": {"trigger": "minecraft:tick", "conditions": {"player": [
                {"condition": "minecraft:match_tool", "predicate": {}}
            ]}}
        }));
        assert!(
            tool.validate_report().entries.iter().any(|(path, msg)| {
                path == "c.player[0]"
                    && msg
                        == "Parameters [<parameter minecraft:tool>] are not provided in this context"
            }),
            "{:?}",
            tool.validate_report().entries
        );

        // Another entity_properties target asks for an unavailable parameter.
        let attacker = adv(json!({
            "c": {"trigger": "minecraft:tick", "conditions": {"player": [
                {"condition": "minecraft:entity_properties", "entity": "attacker", "predicate": {}}
            ]}}
        }));
        assert!(attacker
            .validate_report()
            .entries
            .iter()
            .any(|(path, msg)| path == "c.player[0]" && msg.contains("minecraft:attacking_entity")));

        // Composite terms keep their vanilla child path.
        let nested = adv(json!({
            "c": {"trigger": "minecraft:tick", "conditions": {"player": [
                {"condition": "minecraft:all_of", "terms": [
                    {"condition": "minecraft:location_check"},
                    {"condition": "minecraft:match_tool"}
                ]}
            ]}}
        }));
        assert!(nested
            .validate_report()
            .entries
            .iter()
            .any(|(path, msg)| path == "c.player[0].term[1]"
                && msg.contains("minecraft:tool")));

        // default_block_use has BLOCK_STATE but not TOOL.
        let block_use = adv(json!({
            "c": {"trigger": "minecraft:default_block_use", "conditions": {"location": [
                {"condition": "minecraft:match_tool"}
            ]}}
        }));
        assert!(block_use
            .validate_report()
            .entries
            .iter()
            .any(|(path, msg)| path == "c.location[0]" && msg.contains("minecraft:tool")));

        // Each victims entry is a ContextAwarePredicate under .victims[i].
        let victims = adv(json!({
            "c": {"trigger": "minecraft:killed_by_arrow", "conditions": {"victims": [
                [{"condition": "minecraft:entity_properties", "entity": "direct_attacker", "predicate": {}}]
            ]}}
        }));
        assert!(victims
            .validate_report()
            .entries
            .iter()
            .any(|(path, msg)| path == "c.victims[0][0]"
                && msg.contains("minecraft:direct_attacking_entity")));

        // References resolve through the predicate files; unknown ids and loops
        // are reported, while a valid predicate passes.
        let reference = adv(json!({
            "c": {"trigger": "minecraft:tick", "conditions": {"player": [
                {"condition": "minecraft:reference", "name": "pack:ok"}
            ]}}
        }));
        let mut predicates = BTreeMap::new();
        predicates.insert(
            "pack:ok".to_owned(),
            json!([{"condition": "minecraft:entity_properties", "entity": "this", "predicate": {}}]),
        );
        assert!(
            reference
                .validate_report_with_predicates(Some(&predicates))
                .is_empty()
        );
        assert!(
            reference
                .validate_report()
                .entries
                .iter()
                .any(|(_, msg)| msg.contains("references are not allowed"))
        );
        let unknown = adv(json!({
            "c": {"trigger": "minecraft:tick", "conditions": {"player": [
                {"condition": "minecraft:reference", "name": "pack:missing"}
            ]}}
        }));
        assert!(
            unknown
                .validate_report_with_predicates(Some(&predicates))
                .entries
                .iter()
                .any(|(_, msg)| msg == "Unknown condition table called pack:missing")
        );
        predicates.insert(
            "pack:loop".to_owned(),
            json!({"condition": "minecraft:reference", "name": "pack:loop"}),
        );
        let looped = adv(json!({
            "c": {"trigger": "minecraft:tick", "conditions": {"player": [
                {"condition": "minecraft:reference", "name": "pack:loop"}
            ]}}
        }));
        assert!(
            looped
                .validate_report_with_predicates(Some(&predicates))
                .entries
                .iter()
                .any(|(_, msg)| msg == "Condition pack:loop is recursively called")
        );

        // An unknown trigger is reported too.
        let unknown_trigger = adv(json!({"c": {"trigger": "pack:no_trigger"}}));
        assert!(
            unknown_trigger
                .validate_report()
                .entries
                .iter()
                .any(|(path, msg)| path == "c" && msg == "Unknown trigger pack:no_trigger")
        );
    }

    /// The tree report carries each advancement's predicate problems and the
    /// missing parent or parent cycle `AdvancementTree.addAll` fails to insert.
    #[test]
    fn tree_report_finds_missing_parents_and_parent_cycles() {
        let tick = json!({"c": {"trigger": "minecraft:tick"}});
        let tree = tree_of(&[
            ("pack:root", json!({"criteria": tick.clone()})),
            (
                "pack:child",
                json!({"parent": "pack:root", "criteria": tick.clone()}),
            ),
        ]);
        assert!(tree.validate_report().is_empty());

        let tree = tree_of(&[(
            "pack:orphan",
            json!({"parent": "pack:missing", "criteria": tick.clone()}),
        )]);
        let report = tree.validate_report();
        assert!(report.iter().any(|(id, r)| {
            id == "pack:orphan"
                && r.entries
                    .iter()
                    .any(|(_, msg)| msg == "Parent advancement pack:missing not found")
        }));

        let tree = tree_of(&[
            (
                "pack:x",
                json!({"parent": "pack:y", "criteria": tick.clone()}),
            ),
            ("pack:y", json!({"parent": "pack:x", "criteria": tick})),
        ]);
        assert!(tree.validate_report().iter().any(|(_, r)| {
            r.entries
                .iter()
                .any(|(_, msg)| msg.contains("Advancement parent cycle"))
        }));
    }

    #[test]
    fn advancement_reward_function_is_optional_and_namespaced() {
        for (raw, expected) in [
            ("parity:reward", "parity:reward"),
            ("reward", "minecraft:reward"),
        ] {
            let input = serde_json::json!({
                "criteria": {"never": {"trigger": "minecraft:impossible"}},
                "rewards": {"function": raw, "experience": 7, "recipes": ["minecraft:bread"]}
            });
            let advancement = parse("parity:test", &input).unwrap();
            assert_eq!(advancement.rewards.function.as_deref(), Some(expected));
            assert_eq!(advancement.rewards.experience, 7);
            assert_eq!(advancement.rewards.recipes, ["minecraft:bread"]);
        }
        let without = parse(
            "parity:empty",
            &serde_json::json!({
                "criteria": {"never": {"trigger": "minecraft:impossible"}}
            }),
        )
        .unwrap();
        assert!(without.rewards.function.is_none());
    }

    /// The criteria an inventory change and a recipe unlock test, on vanilla's tree:
    /// 1.21.5's recipe triggers name `recipe_id` (recipe_crafted) and `recipe`
    /// (recipe_unlocked); read as 26.x's `recipes` they named nothing, and a
    /// criterion with no recipe matches every craft: any craft granted the
    /// trim advancements.
    #[test]
    fn vanilla_recipe_criteria_each_name_their_recipe() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client/1.21.5/data");
        if !root.join("minecraft/advancement").exists() {
            return;
        }
        let tree = Tree::load(&root);
        let mut crafted = 0;
        for (trigger, key) in [
            ("minecraft:recipe_crafted", "recipe_id"),
            ("minecraft:recipe_unlocked", "recipe"),
        ] {
            for &(ai, ci) in tree.by_trigger.get(trigger).into_iter().flatten() {
                let conditions = tree.list[ai].criteria[ci].conditions.read();
                assert!(
                    conditions[key].is_string(),
                    "{} {}: {conditions}",
                    tree.list[ai].id,
                    tree.list[ai].criteria[ci].name
                );
                if trigger == "minecraft:recipe_crafted" {
                    crafted += 1;
                    assert!(!recipe_condition(&conditions).is_null());
                    // Crafting a stick is none of the trims, nor the other crafts.
                    let w = Flat;
                    assert!(!id_matches(
                        recipe_condition(&conditions),
                        "recipe",
                        "minecraft:stick",
                        &w
                    ));
                }
            }
        }
        assert!(crafted >= 27);
        // The unlock index finds a chest boat's criterion by its recipe.
        let mut tree = tree;
        tree.index_recipes();
        assert!(
            !tree
                .recipe_criteria("minecraft:jungle_chest_boat")
                .is_empty()
        );
        assert!(tree.recipes_any.is_empty());
    }

    /// `cargo test -p horizon-client --lib -- --ignored --nocapture index_on_vanilla_tree`
    /// with HORIZON_RESOURCES set to the prepared resources.
    #[test]
    #[ignore = "needs the prepared resources"]
    fn index_on_vanilla_tree() {
        let Some(root) = std::env::var_os("HORIZON_RESOURCES").map(std::path::PathBuf::from) else {
            return;
        };
        let data = root.join("data");
        let t = std::time::Instant::now();
        let tree = Tree::load(&data);
        let load = t.elapsed();
        let tags = data.join("minecraft/tags/item");
        let tag_items: HashMap<String, Vec<String>> = std::fs::read_dir(&tags)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let v: Value =
                    serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
                let name = format!("minecraft:{}", e.path().file_stem()?.to_string_lossy());
                let values = v["values"]
                    .as_array()?
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_owned));
                Some((name, values.collect()))
            })
            .collect();
        let t = std::time::Instant::now();
        let index = InventoryIndex::build(&tree, |tag| {
            tag_items
                .get(tag)
                .map(|v| v.iter().map(String::as_str).collect())
                .unwrap_or_default()
        });
        let build = t.elapsed();
        let all = tree
            .by_trigger
            .get("minecraft:inventory_changed")
            .map_or(0, Vec::len);
        let held = [
            "minecraft:iron_ingot",
            "minecraft:oak_log",
            "minecraft:cobblestone",
            "minecraft:diamond_pickaxe",
            "minecraft:bread",
            "minecraft:torch",
            "minecraft:oak_planks",
            "minecraft:stick",
            "minecraft:coal",
        ];
        let t = std::time::Instant::now();
        let mut candidates = 0;
        for _ in 0..1000 {
            candidates = index.candidates(held).len();
        }
        let per_change = t.elapsed() / 1000;
        let recipes = tree
            .by_trigger
            .get("minecraft:recipe_unlocked")
            .map_or(0, Vec::len);
        let per_recipe = tree.recipe_criteria("minecraft:iron_pickaxe").len();
        eprintln!(
            "tree {load:?}; inventory_changed: {all} criteria, index built in {build:?}, \
             a 9-stack inventory tests {candidates} (looked up in {per_change:?}); \
             recipe_unlocked: {recipes} criteria, iron_pickaxe tests {per_recipe}"
        );
        assert!(candidates < all / 10);
    }
    struct Flat;
    impl World for Flat {
        fn dimension(&self) -> &str {
            "minecraft:overworld"
        }
        fn weather(&self) -> (bool, bool) {
            (false, false)
        }
        fn biome(&self, _: [i32; 3]) -> String {
            "minecraft:plains".into()
        }
        fn structures(&self, _: [i32; 3]) -> Vec<String> {
            vec!["minecraft:village_plains".into()]
        }
        fn block(&self, _: [i32; 3]) -> (String, BTreeMap<String, String>) {
            ("minecraft:stone".into(), BTreeMap::new())
        }
        fn fluid(&self, _: [i32; 3]) -> Option<String> {
            None
        }
        fn can_see_sky(&self, _: [i32; 3]) -> bool {
            true
        }
        fn light(&self, _: [i32; 3]) -> i32 {
            15
        }
        fn smokey(&self, _: [i32; 3]) -> bool {
            false
        }
        fn in_tag(&self, _: &str, tag: &str, id: &str) -> bool {
            (tag == "minecraft:stone_tool_materials" && id == "minecraft:cobblestone")
                || (tag == "minecraft:sulfur_cube_archetype/explosive" && id == "minecraft:tnt")
                || (tag == "minecraft:is_projectile"
                    && matches!(id, "minecraft:fireball" | "minecraft:arrow"))
        }
    }
    /// `BlockPredicate.matchesBlockEntity`: an `nbt` test needs a block
    /// entity whose `saveWithFullMetadata` contains the pattern
    /// (`NbtPredicate.matches`), so it never matches a plain block.
    #[test]
    fn a_block_predicates_nbt_needs_the_block_entitys_data() {
        let w = Flat;
        let stone = serde_json::json!({"blocks": "minecraft:stone", "nbt": "{}"});
        assert!(!block(&stone, [0, 0, 0], &w), "stone has no block entity");
        assert!(block(
            &serde_json::json!({"blocks": "minecraft:stone"}),
            [0, 0, 0],
            &w
        ));
        /// An unpowered beacon: its saved data has `Levels:0`.
        struct Beacon;
        impl World for Beacon {
            fn dimension(&self) -> &str {
                Flat.dimension()
            }
            fn weather(&self) -> (bool, bool) {
                Flat.weather()
            }
            fn biome(&self, p: [i32; 3]) -> String {
                Flat.biome(p)
            }
            fn structures(&self, p: [i32; 3]) -> Vec<String> {
                Flat.structures(p)
            }
            fn block(&self, _: [i32; 3]) -> (String, BTreeMap<String, String>) {
                ("minecraft:beacon".into(), BTreeMap::new())
            }
            fn fluid(&self, _: [i32; 3]) -> Option<String> {
                None
            }
            fn can_see_sky(&self, _: [i32; 3]) -> bool {
                true
            }
            fn light(&self, _: [i32; 3]) -> i32 {
                15
            }
            fn smokey(&self, _: [i32; 3]) -> bool {
                false
            }
            fn in_tag(&self, _: &str, _: &str, _: &str) -> bool {
                false
            }
            fn block_entity_nbt(&self, _: [i32; 3]) -> Option<horizon_world::nbt::Tag> {
                horizon_world::nbt::parse_snbt(r#"{id:"minecraft:beacon",x:0,y:0,z:0,Levels:0}"#)
                    .ok()
                    .map(|(t, _)| t)
            }
        }
        let beacon = |nbt: &str| serde_json::json!({"blocks": "minecraft:beacon", "nbt": nbt});
        assert!(block(&beacon("{Levels:0}"), [0, 0, 0], &Beacon));
        assert!(block(&beacon("{}"), [0, 0, 0], &Beacon));
        assert!(!block(&beacon("{Levels:4}"), [0, 0, 0], &Beacon));
        assert!(
            !block(&beacon("{Levels:0b}"), [0, 0, 0], &Beacon),
            "an int, not a byte"
        );
        // NbtPredicate's lenient codec also takes the compound as a JSON object.
        assert!(block(
            &serde_json::json!({"blocks": "minecraft:beacon", "nbt": {"Levels": 0}}),
            [0, 0, 0],
            &Beacon
        ));
        assert!(!block(
            &serde_json::json!({"blocks": "minecraft:beacon", "nbt": {"Levels": 4}}),
            [0, 0, 0],
            &Beacon
        ));
    }
    #[test]
    fn weather_conditions_leave_absent_fields_unconstrained_and_compose() {
        let ctx = Entities {
            this: None,
            origin: [0.0; 3],
            tool: None,
            block_pos: None,
        };
        for (mut predicate, expected) in [
            (serde_json::json!({}), true),
            (serde_json::json!({"raining": false}), true),
            (serde_json::json!({"raining": true}), false),
            (serde_json::json!({"thundering": false}), true),
            (serde_json::json!({"thundering": true}), false),
            (
                serde_json::json!({"raining": false, "thundering": false}),
                true,
            ),
            (
                serde_json::json!({"raining": false, "thundering": true}),
                false,
            ),
        ] {
            predicate["type"] = "minecraft:weather_check".into();
            assert_eq!(conditions(&predicate, &ctx, &Flat), expected, "{predicate}");
        }
        let dry = serde_json::json!({"type": "minecraft:weather_check", "raining": false});
        let wet = serde_json::json!({"type": "minecraft:inverted", "term": dry});
        assert!(!conditions(&wet, &ctx, &Flat));
        assert!(conditions(
            &serde_json::json!({"type": "minecraft:all_of", "terms": [dry]}),
            &ctx,
            &Flat
        ));
        assert!(!conditions(
            &serde_json::json!({"type": "minecraft:any_of", "terms": [wet]}),
            &ctx,
            &Flat
        ));
    }

    /// A `recipe_crafted` criterion names `minecraft:x`; the craft hands
    /// the recipe book and the trigger the same whole id (`award_crafted`
    /// qualifies). The bare name the crafting copy uses never matched —
    /// the second half of #7186.
    #[test]
    fn a_recipe_crafted_criterion_matches_the_whole_id_only() {
        let w = Flat;
        let criterion = serde_json::json!({"recipes": "minecraft:folder_recipe"});
        assert!(
            !id_matches(&criterion["recipes"], "recipe", "folder_recipe", &w),
            "the crafting copy's bare name never matched the criterion"
        );
        assert!(
            id_matches(
                &criterion["recipes"],
                "recipe",
                &crate::crafting::qualified("folder_recipe"),
                &w
            ),
            "the whole id award_crafted passes matches"
        );
    }

    /// `LockCode.canUnlock` for a chest with
    /// `lock:{items:"minecraft:gold_ingot"}`: a gold ingot opens it, an empty
    /// hand or another item does not, and a spectator always does.
    #[test]
    fn a_lock_takes_its_item_and_any_spectator() {
        let lock = serde_json::json!({"items": "minecraft:gold_ingot"});
        let gold = ItemView {
            id: "minecraft:gold_ingot".into(),
            count: 1,
            ..Default::default()
        };
        let stick = ItemView {
            id: "minecraft:stick".into(),
            count: 1,
            ..Default::default()
        };
        assert!(can_unlock(&lock, false, Some(&gold), &Flat));
        assert!(!can_unlock(&lock, false, Some(&stick), &Flat));
        assert!(!can_unlock(&lock, false, None, &Flat));
        assert!(can_unlock(&lock, true, None, &Flat));
        assert!(can_unlock(&lock, true, Some(&stick), &Flat));
        // `LockCode.NO_LOCK` is the empty predicate: it takes any stack, and
        // `unlocksWith(EMPTY)` too.
        let none = serde_json::json!({});
        assert!(can_unlock(&none, false, None, &Flat));
    }
    /// `ItemPredicate`'s `components` and `predicates` are keyed by registry
    /// ids, so a key without a namespace is a `minecraft:` one. An unread key
    /// used to be skipped, which let every stack pass.
    #[test]
    fn item_predicate_reads_bare_component_keys() {
        let potion = ItemView {
            id: "minecraft:potion".into(),
            count: 1,
            potion: Some("minecraft:swiftness".into()),
            ..Default::default()
        };
        let sword = ItemView {
            id: "minecraft:iron_sword".into(),
            count: 1,
            damage: 3,
            enchantments: vec![("minecraft:sharpness".into(), 2)],
            ..Default::default()
        };
        let cases = [
            (
                serde_json::json!({"components": {"potion_contents": "minecraft:swiftness"}}),
                serde_json::json!({"components": {"potion_contents": "minecraft:healing"}}),
                &potion,
            ),
            (
                serde_json::json!({"components": {"damage": 3}}),
                serde_json::json!({"components": {"damage": 4}}),
                &sword,
            ),
            (
                serde_json::json!({"predicates": {"enchantments": [
                    {"enchantments": "sharpness", "levels": 2}
                ]}}),
                serde_json::json!({"predicates": {"enchantments": [
                    {"enchantments": "sharpness", "levels": {"min": 3}}
                ]}}),
                &sword,
            ),
            (
                serde_json::json!({"predicates": {"damage": {"damage": {"max": 3}}}}),
                serde_json::json!({"predicates": {"damage": {"damage": {"min": 4}}}}),
                &sword,
            ),
        ];
        for (yes, no, stack) in cases {
            assert!(item(&yes, stack, &Flat), "{yes} should match");
            assert!(!item(&no, stack, &Flat), "{no} should not match");
        }
        // The potion is a registry id too.
        let bare = serde_json::json!({"components": {"minecraft:potion_contents": "swiftness"}});
        assert!(item(&bare, &potion, &Flat));
    }
    /// `AttributeModifiersPredicate.matches` and `EntryPredicate.test`:
    /// attribute, id, amount, operation and slot group, with the component
    /// required to be present.
    #[test]
    fn item_predicate_tests_attribute_modifier_entries() {
        let sword = ItemView {
            id: "minecraft:diamond_sword".into(),
            count: 1,
            attribute_modifiers: Some(vec![
                AttributeModifierView {
                    attribute: "minecraft:attack_damage".into(),
                    id: "minecraft:base_attack_damage".into(),
                    amount: 6.0,
                    operation: "add_value".into(),
                    slot: "mainhand".into(),
                },
                AttributeModifierView {
                    attribute: "minecraft:attack_speed".into(),
                    id: "minecraft:base_attack_speed".into(),
                    amount: -2.4,
                    operation: "add_value".into(),
                    slot: "mainhand".into(),
                },
            ]),
            ..Default::default()
        };
        let yes = json!({"predicates": {"attribute_modifiers": {
            "modifiers": {
                "contains": [{
                    "attribute": "minecraft:attack_damage",
                    "amount": {"min": 6.0, "max": 6.0},
                    "operation": "add_value",
                    "slot": "mainhand"
                }],
                "count": [
                    {"test": {"id": "minecraft:base_attack_speed"}, "count": 1}
                ],
                "size": 2
            }
        }}});
        assert!(item(&yes, &sword, &Flat));
        for no in [
            json!({"predicates": {"attribute_modifiers": {"modifiers":
                {"contains": [{"attribute": "minecraft:armor"}]}}}}),
            json!({"predicates": {"attribute_modifiers": {"modifiers":
                {"contains": [{"amount": {"min": 7.0}}]}}}}),
            json!({"predicates": {"attribute_modifiers": {"modifiers":
                {"contains": [{"operation": "add_multiplied_total"}]}}}}),
            json!({"predicates": {"attribute_modifiers": {"modifiers":
                {"contains": [{"slot": "offhand"}]}}}}),
            json!({"predicates": {"attribute_modifiers": {"modifiers": {"size": 1}}}}),
        ] {
            assert!(!item(&no, &sword, &Flat), "{no} should not match");
        }
        assert!(item(
            &json!({"predicates": {"attribute_modifiers": {}}}),
            &sword,
            &Flat
        ));
        let absent = ItemView {
            id: "minecraft:stick".into(),
            count: 1,
            ..Default::default()
        };
        assert!(!item(
            &json!({"predicates": {"attribute_modifiers": {}}}),
            &absent,
            &Flat
        ));
        // Stack patches override the prototype's modifiers, and `!` removes them.
        let mut stack = ItemStack::new("minecraft:stick", 1);
        stack.data_mut().set_other(
            "minecraft:attribute_modifiers",
            Some(horizon_world::nbt::Tag::List(vec![
                horizon_world::nbt::Tag::compound([
                    (
                        "type",
                        horizon_world::nbt::Tag::String("minecraft:reach".into()),
                    ),
                    (
                        "id",
                        horizon_world::nbt::Tag::String("minecraft:test".into()),
                    ),
                    ("amount", horizon_world::nbt::Tag::Double(4.5f64.to_bits())),
                ]),
            ])),
        );
        let view = item_view(&stack, None);
        let mods = view
            .attribute_modifiers
            .as_ref()
            .expect("explicit modifiers");
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].attribute, "minecraft:reach");
        assert_eq!(mods[0].operation, "add_value");
        assert_eq!(mods[0].slot, "any");
        assert_eq!(mods[0].amount, 4.5);
        let mut removed = ItemStack::new("minecraft:stick", 1);
        removed.data_mut().set_other(
            "!minecraft:attribute_modifiers",
            Some(horizon_world::nbt::Tag::Byte(1)),
        );
        assert!(item_view(&removed, None).attribute_modifiers.is_none());
    }
    /// `BundlePredicate.matches` and `ContainerPredicate.matches`: the
    /// component must be present, and its items are tested with
    /// `CollectionPredicate` over `ItemPredicate`s.
    #[test]
    fn item_predicate_tests_bundle_and_container_contents() {
        let diamond = ItemView {
            id: "minecraft:diamond".into(),
            count: 2,
            ..Default::default()
        };
        let bundle = ItemView {
            id: "minecraft:bundle".into(),
            count: 1,
            bundle_contents: Some(vec![diamond]),
            ..Default::default()
        };
        let yes = json!({"predicates": {"bundle_contents": {"items": {
            "contains": [{"items": "minecraft:diamond", "count": {"min": 2}}],
            "size": 1
        }}}});
        assert!(item(&yes, &bundle, &Flat));
        assert!(!item(
            &json!({"predicates": {"bundle_contents": {"items":
                {"contains": [{"items": "minecraft:iron_ingot"}]}}}}),
            &bundle,
            &Flat
        ));
        assert!(item(
            &json!({"predicates": {"bundle_contents": {}}}),
            &bundle,
            &Flat
        ));
        let empty = ItemView {
            id: "minecraft:bundle".into(),
            count: 1,
            bundle_contents: Some(vec![]),
            ..Default::default()
        };
        assert!(item(
            &json!({"predicates": {"bundle_contents": {"items": {"size": 0}}}}),
            &empty,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"bundle_contents": {}}}),
            &ItemView {
                id: "minecraft:stone".into(),
                count: 1,
                ..Default::default()
            },
            &Flat
        ));
        let boxed = ItemView {
            id: "minecraft:shulker_box".into(),
            count: 1,
            container: Some(vec![
                ItemView {
                    id: "minecraft:diamond".into(),
                    count: 1,
                    ..Default::default()
                },
                ItemView {
                    id: "minecraft:stone".into(),
                    count: 1,
                    ..Default::default()
                },
            ]),
            ..Default::default()
        };
        let yes = json!({"predicates": {"container": {"items": {
            "contains": [{"items": "minecraft:diamond"}],
            "count": [{"test": {"items": "minecraft:stone"}, "count": {"min": 1}}],
            "size": 2
        }}}});
        assert!(item(&yes, &boxed, &Flat));
        assert!(!item(
            &json!({"predicates": {"container": {"items":
                {"contains": [{"items": "minecraft:emerald"}]}}}}),
            &boxed,
            &Flat
        ));
        assert!(item(
            &json!({"predicates": {"container": {}}}),
            &boxed,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"container": {}}}),
            &ItemView {
                id: "minecraft:chest".into(),
                count: 1,
                container: None,
                ..Default::default()
            },
            &Flat
        ));
        // Component views of a stack's container and bundle.
        let mut stack = ItemStack::new("minecraft:bundle", 1);
        stack.data_mut().bundle_contents = vec![ItemStack::new("minecraft:diamond", 2)];
        stack.data_mut().container = vec![(1, ItemStack::new("minecraft:stone", 1))];
        let view = item_view(&stack, None);
        assert_eq!(view.bundle_contents.as_ref().map(Vec::len), Some(1));
        assert_eq!(view.bundle_contents.as_ref().unwrap()[0].count, 2);
        assert_eq!(view.container.as_ref().map(Vec::len), Some(1));
        assert_eq!(view.container.as_ref().unwrap()[0].id, "minecraft:stone");
    }
    /// `FireworkExplosionPredicate.matches`, `FireworkExplosionPredicate.FireworkPredicate.test`
    /// and `FireworksPredicate.matches`.
    #[test]
    fn item_predicate_tests_fireworks_and_explosions() {
        let explosion = FireworkExplosion {
            shape: horizon_items::firework::FireworkShape::Star,
            colors: vec![1],
            fade: vec![],
            trail: true,
            twinkle: false,
        };
        let star = ItemView {
            id: "minecraft:firework_star".into(),
            count: 1,
            firework_explosion: Some(explosion.clone()),
            ..Default::default()
        };
        assert!(item(
            &json!({"predicates": {"firework_explosion":
                {"shape": "star", "has_trail": true, "has_twinkle": false}}}),
            &star,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"firework_explosion": {"has_twinkle": true}}}),
            &star,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"firework_explosion": {}}}),
            &ItemView {
                id: "minecraft:paper".into(),
                count: 1,
                ..Default::default()
            },
            &Flat
        ));
        let rocket = ItemView {
            id: "minecraft:firework_rocket".into(),
            count: 1,
            fireworks: Some((2, vec![explosion.clone()])),
            ..Default::default()
        };
        assert!(item(
            &json!({"predicates": {"fireworks": {
                "flight_duration": {"min": 2},
                "explosions": {"contains": [{"shape": "star", "has_trail": true}]}
            }}}),
            &rocket,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"fireworks": {"flight_duration": {"max": 1}}}}),
            &rocket,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"fireworks": {"explosions": {"size": 2}}}}),
            &rocket,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"fireworks": {}}}),
            &ItemView {
                id: "minecraft:paper".into(),
                count: 1,
                ..Default::default()
            },
            &Flat
        ));
        let mut stack = ItemStack::new("minecraft:firework_rocket", 1);
        stack.data_mut().fireworks = Some((2, vec![explosion.clone()]));
        stack.data_mut().firework_explosion = Some(explosion);
        let view = item_view(&stack, None);
        assert_eq!(view.fireworks.as_ref().map(|(f, _)| *f), Some(2));
        assert!(view.firework_explosion.is_some());
    }
    /// `WritableBookPredicate.matches` and `WrittenBookPredicate.matches`.
    #[test]
    fn item_predicate_tests_books() {
        let writable = ItemView {
            id: "minecraft:writable_book".into(),
            count: 1,
            writable_pages: Some(vec!["first".into(), "second".into()]),
            ..Default::default()
        };
        assert!(item(
            &json!({"predicates": {"writable_book_content": {"pages":
                {"contains": ["second"], "size": 2}}}}),
            &writable,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"writable_book_content": {"pages":
                {"contains": ["third"]}}}}),
            &writable,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"writable_book_content": {}}}),
            &ItemView {
                id: "minecraft:book".into(),
                count: 1,
                ..Default::default()
            },
            &Flat
        ));
        let book = ItemView {
            id: "minecraft:written_book".into(),
            count: 1,
            written: Some(WrittenBook {
                title: "Title".into(),
                author: "Author".into(),
                generation: 1,
                pages: vec!["page".into()],
                page_tags: vec![horizon_world::nbt::Tag::String("page".into())],
                resolved: true,
            }),
            ..Default::default()
        };
        let yes = json!({"predicates": {"written_book_content": {
            "author": "Author",
            "title": "Title",
            "generation": {"min": 1, "max": 1},
            "resolved": true,
            "pages": {"contains": ["page"]}
        }}});
        assert!(item(&yes, &book, &Flat));
        assert!(item(
            &json!({"predicates": {"written_book_content": {"pages":
                {"contains": [{"text": "page"}]}}}}),
            &book,
            &Flat
        ));
        for no in [
            json!({"predicates": {"written_book_content": {"author": "Other"}}}),
            json!({"predicates": {"written_book_content": {"title": "Other"}}}),
            json!({"predicates": {"written_book_content": {"generation": 0}}}),
            json!({"predicates": {"written_book_content": {"resolved": false}}}),
            json!({"predicates": {"written_book_content": {"pages":
                {"contains": ["other"]}}}}),
        ] {
            assert!(!item(&no, &book, &Flat), "{no} should not match");
        }
        assert!(!item(
            &json!({"predicates": {"written_book_content": {}}}),
            &ItemView {
                id: "minecraft:book".into(),
                count: 1,
                ..Default::default()
            },
            &Flat
        ));
        let mut stack = ItemStack::new("minecraft:writable_book", 1);
        stack.data_mut().writable_pages = vec!["hello".into()];
        stack.data_mut().written = Some(WrittenBook {
            title: "T".into(),
            author: "A".into(),
            pages: vec!["p".into()],
            ..Default::default()
        });
        let view = item_view(&stack, None);
        assert_eq!(
            view.writable_pages.as_deref(),
            Some(&["hello".to_owned()][..])
        );
        assert_eq!(view.written.as_ref().map(|b| b.title.as_str()), Some("T"));
    }
    /// `JukeboxPlayablePredicate.matches`: component presence, an empty
    /// predicate, and the song holder set.
    #[test]
    fn item_predicate_tests_jukebox_playable() {
        let cat = ItemView {
            id: "minecraft:music_disc_cat".into(),
            count: 1,
            jukebox_playable: true,
            jukebox_song: Some("minecraft:cat".into()),
            ..Default::default()
        };
        assert!(item(
            &json!({"predicates": {"jukebox_playable": {}}}),
            &cat,
            &Flat
        ));
        assert!(item(
            &json!({"predicates": {"jukebox_playable": {"song": "minecraft:cat"}}}),
            &cat,
            &Flat
        ));
        assert!(item(
            &json!({"predicates": {"jukebox_playable":
                {"song": ["minecraft:13", "minecraft:cat"]}}}),
            &cat,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"jukebox_playable": {"song": "minecraft:13"}}}),
            &cat,
            &Flat
        ));
        // An inline song has a component but no key to compare with the set.
        let inline = ItemView {
            jukebox_song: None,
            ..cat.clone()
        };
        assert!(item(
            &json!({"predicates": {"jukebox_playable": {}}}),
            &inline,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"jukebox_playable": {"song": "minecraft:cat"}}}),
            &inline,
            &Flat
        ));
        assert!(!item(
            &json!({"predicates": {"jukebox_playable": {}}}),
            &ItemView {
                id: "minecraft:stick".into(),
                count: 1,
                ..Default::default()
            },
            &Flat
        ));
        let mut stack = ItemStack::new("minecraft:music_disc_cat", 1);
        stack.data_mut().set_other(
            "minecraft:jukebox_playable",
            Some(horizon_world::nbt::Tag::String("minecraft:13".into())),
        );
        let view = item_view(&stack, None);
        assert!(view.jukebox_playable);
        assert_eq!(view.jukebox_song.as_deref(), Some("minecraft:13"));
        let mut removed = ItemStack::new("minecraft:music_disc_cat", 1);
        removed.data_mut().set_other(
            "!minecraft:jukebox_playable",
            Some(horizon_world::nbt::Tag::Byte(1)),
        );
        assert!(!item_view(&removed, None).jukebox_playable);
    }
    /// `PassengerPredicate.matches`: ride_a_boat_with_a_goat's vehicle holds a goat.
    #[test]
    fn passenger_predicate_needs_a_matching_passenger() {
        let want = serde_json::json!({
            "minecraft:entity_type": "minecraft:oak_boat",
            "minecraft:passenger": {"minecraft:entity_type": "minecraft:goat"}
        });
        let entity = |kind: &str| EntityView {
            kind: kind.into(),
            ..Default::default()
        };
        let mut boat = entity("minecraft:oak_boat");
        assert!(!super::entity(&want, &boat, &Flat, [0.0; 3]));
        boat.passengers = vec![entity("minecraft:player")];
        assert!(!super::entity(&want, &boat, &Flat, [0.0; 3]));
        boat.passengers.push(entity("minecraft:goat"));
        assert!(super::entity(&want, &boat, &Flat, [0.0; 3]));
    }
    /// `MovementPredicate.matches`: scaled velocity bounds, squared speed
    /// bounds and the fall distance (1.21.5's `movement` entity predicate).
    #[test]
    fn movement_predicate_tests_scaled_velocity_and_fall_distance() {
        let w = Flat;
        let e = EntityView {
            kind: "minecraft:pig".into(),
            velocity: [0.1, 0.2, 0.0],
            fall_distance: 1.5,
            ..Default::default()
        };
        let check = |pred: Value, expected: bool| {
            assert_eq!(
                super::entity(&json!({"movement": pred}), &e, &w, [0.0; 3]),
                expected,
                "{pred}"
            );
        };
        check(
            json!({"x": {"min": 2.0, "max": 2.0}, "y": 4.0, "z": 0.0,
                "speed": {"min": 4.0, "max": 5.0},
                "horizontal_speed": {"min": 2.0, "max": 2.0},
                "vertical_speed": 4.0, "fall_distance": {"min": 1.5, "max": 1.5}}),
            true,
        );
        // The speed bounds are squared: 20 (x² + y² + z²) is in 4²..5² but not in 5²..6².
        check(json!({"speed": {"min": 5.0}}), false);
        check(json!({"speed": {"max": 5.0}}), true);
        check(json!({"speed": {"max": 4.0}}), false);
        check(json!({"horizontal_speed": {"min": 3.0}}), false);
        check(json!({"horizontal_speed": {"max": 2.0}}), true);
        check(json!({"x": {"min": 2.1}}), false);
        check(json!({"vertical_speed": {"max": 3.9}}), false);
        check(json!({"fall_distance": {"min": 1.6}}), false);
        check(json!({"fall_distance": {"max": 1.5}}), true);
    }
    /// 1.21.5's `movement_affected_by` field (`getBlockPosBelowThatAffectsMyMovement`
    /// = `getOnPos(0.500001F)`) tests the location of that block's centre.
    #[test]
    fn movement_affected_by_tests_the_support_column() {
        let w = Flat;
        let e = EntityView {
            position: [2.3, 64.7, 5.8],
            ..Default::default()
        };
        let ok = json!({"movement_affected_by": {"position": {"x": 2.5, "y": 64.0, "z": 5.5}}});
        let no = json!({"movement_affected_by": {"position": {"x": 2.5, "y": 64.0, "z": 6.5}}});
        assert!(super::entity(&ok, &e, &w, [0.0; 3]));
        assert!(!super::entity(&no, &e, &w, [0.0; 3]));
        // A supporting block's column is used; a wall keeps its own y even
        // when the offset would move down past it.
        struct Wall;
        impl World for Wall {
            fn dimension(&self) -> &str {
                Flat.dimension()
            }
            fn weather(&self) -> (bool, bool) {
                Flat.weather()
            }
            fn biome(&self, p: [i32; 3]) -> String {
                Flat.biome(p)
            }
            fn structures(&self, p: [i32; 3]) -> Vec<String> {
                Flat.structures(p)
            }
            fn block(&self, p: [i32; 3]) -> (String, BTreeMap<String, String>) {
                if p == [3, 0, 2] {
                    ("minecraft:oak_wall".into(), BTreeMap::new())
                } else {
                    Flat.block(p)
                }
            }
            fn fluid(&self, p: [i32; 3]) -> Option<String> {
                Flat.fluid(p)
            }
            fn can_see_sky(&self, p: [i32; 3]) -> bool {
                Flat.can_see_sky(p)
            }
            fn light(&self, p: [i32; 3]) -> i32 {
                Flat.light(p)
            }
            fn smokey(&self, p: [i32; 3]) -> bool {
                Flat.smokey(p)
            }
            fn in_tag(&self, r: &str, t: &str, id: &str) -> bool {
                Flat.in_tag(r, t, id)
            }
        }
        let e = EntityView {
            position: [2.9, 2.0, 2.1],
            supporting: Some([3, 0, 2]),
            ..Default::default()
        };
        let wall = json!({"movement_affected_by": {"position": {"x": 3.5, "y": 0.0, "z": 2.5}}});
        let stone = json!({"movement_affected_by": {"position": {"x": 3.5, "y": 1.0, "z": 2.5}}});
        assert!(super::entity(&wall, &e, &Wall, [0.0; 3]));
        assert!(!super::entity(&stone, &e, &Wall, [0.0; 3]));
        assert!(super::entity(&stone, &e, &Flat, [0.0; 3]));
    }
    /// 1.21.5's `team` entity predicate compares `Entity.getTeam().getName()`.
    #[test]
    fn team_predicate_compares_the_team_name() {
        let w = Flat;
        let member = EntityView {
            team: Some("red".into()),
            ..Default::default()
        };
        let lone = EntityView::default();
        assert!(super::entity(
            &json!({"team": "red"}),
            &member,
            &w,
            [0.0; 3]
        ));
        assert!(!super::entity(
            &json!({"team": "blue"}),
            &member,
            &w,
            [0.0; 3]
        ));
        assert!(!super::entity(&json!({"team": "red"}), &lone, &w, [0.0; 3]));
    }
    /// `TargetedEntityPredicate.matches` / 1.21.5's `targeted_entity` field:
    /// the mob's target must match the nested predicate.
    #[test]
    fn targeted_entity_predicate_tests_a_mobs_target() {
        let w = Flat;
        let pig = EntityView {
            kind: "minecraft:pig".into(),
            ..Default::default()
        };
        let hunter = EntityView {
            kind: "minecraft:zombie".into(),
            target: Some(Box::new(pig)),
            ..Default::default()
        };
        let target = json!({"targeted_entity": {"minecraft:entity_type": "minecraft:pig"}});
        assert!(super::entity(&target, &hunter, &w, [0.0; 3]));
        let wrong = json!({"targeted_entity": {"minecraft:entity_type": "minecraft:cow"}});
        assert!(!super::entity(&wrong, &hunter, &w, [0.0; 3]));
        let none = EntityView {
            kind: "minecraft:zombie".into(),
            ..Default::default()
        };
        assert!(!super::entity(&target, &none, &w, [0.0; 3]));
    }
    /// `SlotsPredicate.matches`: every named slot range has a stack matching
    /// its item predicate, slot ids following `SlotRanges`.
    #[test]
    fn slots_predicate_tests_slot_ranges() {
        let w = Flat;
        let mut slot_items = BTreeMap::new();
        slot_items.insert(
            98,
            ItemView {
                id: "minecraft:diamond_sword".into(),
                count: 1,
                ..Default::default()
            },
        );
        slot_items.insert(
            103,
            ItemView {
                id: "minecraft:diamond_helmet".into(),
                count: 1,
                ..Default::default()
            },
        );
        slot_items.insert(
            10,
            ItemView {
                id: "minecraft:dirt".into(),
                count: 1,
                ..Default::default()
            },
        );
        let e = EntityView {
            slot_items,
            ..Default::default()
        };
        let check = |slots: Value, expected: bool| {
            assert_eq!(
                super::entity(&json!({"slots": slots}), &e, &w, [0.0; 3]),
                expected,
                "{slots}"
            );
        };
        check(
            json!({"weapon.mainhand": {"items": "minecraft:diamond_sword"}}),
            true,
        );
        check(
            json!({"weapon.offhand": {"items": "minecraft:diamond_sword"}}),
            false,
        );
        check(
            json!({"armor.*": {"items": "minecraft:diamond_helmet"}}),
            true,
        );
        check(
            json!({"armor.head": {"items": "minecraft:diamond_helmet"}}),
            true,
        );
        check(json!({"inventory.1": {"items": "minecraft:dirt"}}), true);
        check(json!({"inventory.0": {"items": "minecraft:dirt"}}), false);
        check(json!({"hotbar.0": {"items": "minecraft:dirt"}}), false);
        check(
            json!({"weapon.mainhand": {"items": "minecraft:diamond_sword"},
                "armor.head": {"items": "minecraft:diamond_helmet"}}),
            true,
        );
        // A missing slot reads as ItemStack.EMPTY, which an empty predicate matches.
        check(json!({"saddle": {}}), true);
        check(json!({"no.such.slot": {}}), false);
    }
    /// 1.21.5's flat entity predicate fields and `type_specific` normalize on
    /// load, including nested predicates (`passenger`, `looking_at`).
    #[test]
    fn a_1215_entity_predicate_normalizes_on_load() {
        let raw = json!({
            "criteria": {"c": {"trigger": "minecraft:tick", "conditions": {"player": [{
                "condition": "minecraft:entity_properties", "entity": "this",
                "predicate": {
                    "type": "minecraft:player",
                    "type_specific": {
                        "type": "minecraft:player",
                        "looking_at": {"type": "minecraft:ender_dragon"},
                        "advancements": {"pack:a": true}
                    },
                    "passenger": {"type": "minecraft:goat"}
                }
            }]}}}
        });
        let adv = parse("pack:test", &raw).unwrap();
        let pred = &adv.criteria[0].conditions["player"][0]["predicate"];
        assert_eq!(pred["minecraft:entity_type"], "minecraft:player");
        assert_eq!(
            pred["minecraft:type_specific/player"]["looking_at"]["minecraft:entity_type"],
            "minecraft:ender_dragon"
        );
        assert_eq!(
            pred["minecraft:passenger"]["minecraft:entity_type"],
            "minecraft:goat"
        );
    }
    /// `EntityNbtPredicate.matches`: the entity's saved compound holds the
    /// pattern (`NbtUtils.compareNbt(…, true)`); without one it fails.
    #[test]
    fn an_entity_predicates_nbt_tests_the_saved_compound() {
        let snbt = |s: &str| horizon_world::nbt::parse_snbt(s).unwrap().0;
        let view = |kind: &str, nbt: &str| EntityView {
            kind: kind.into(),
            nbt: Some(snbt(nbt)),
            ..Default::default()
        };
        let check = |v: serde_json::Value, e: &EntityView| super::entity(&v, e, &Flat, [0.0; 3]);
        let nbt = |s: &str| serde_json::json!({"minecraft:nbt": s});
        let axolotl = view("minecraft:axolotl", "{Variant:1,FromBucket:1b}");
        assert!(check(nbt("{Variant:1}"), &axolotl));
        assert!(check(nbt("{}"), &axolotl));
        assert!(!check(nbt("{Variant:0}"), &axolotl));
        assert!(
            !check(nbt("{FromBucket:1}"), &axolotl),
            "a byte, not an int"
        );
        let pig = serde_json::json!({"minecraft:entity_type": "minecraft:pig",
            "minecraft:nbt": "{Variant:1}"});
        assert!(
            !check(pig, &axolotl),
            "the other sub-predicates still apply"
        );
        let villager = view(
            "minecraft:villager",
            r#"{VillagerData:{level:2,profession:"minecraft:farmer",type:"minecraft:taiga"}}"#,
        );
        assert!(check(
            nbt(r#"{VillagerData:{profession:"minecraft:farmer"}}"#),
            &villager
        ));
        assert!(!check(
            nbt(r#"{VillagerData:{profession:"minecraft:librarian"}}"#),
            &villager
        ));
        let player = view(
            "minecraft:player",
            r#"{Inventory:[{Slot:0b,id:"minecraft:spyglass",count:1},{Slot:3b,id:"minecraft:stick",count:2}],SelectedItem:{id:"minecraft:spyglass",count:1}}"#,
        );
        assert!(check(
            nbt(r#"{Inventory:[{id:"minecraft:stick"}]}"#),
            &player
        ));
        assert!(!check(
            nbt(r#"{Inventory:[{id:"minecraft:stick",count:3}]}"#),
            &player
        ));
        assert!(
            !check(nbt("{Inventory:[]}"), &player),
            "an empty list wants an empty one"
        );
        assert!(check(
            nbt(r#"{SelectedItem:{id:"minecraft:spyglass"}}"#),
            &player
        ));
        let bare = EntityView {
            kind: "minecraft:axolotl".into(),
            ..Default::default()
        };
        assert!(!check(nbt("{}"), &bare), "no compound known");
        assert!(!check(nbt("{Variant:"), &axolotl), "unparsable");
        assert!(!check(serde_json::json!({"minecraft:nbt": 3}), &axolotl));
    }
    /// Return to Sender's `killing_blow`: only the ghast's own fireball, as a
    /// projectile, kills it for the advancement; a sword or an arrow does not.
    #[test]
    fn killing_blow_needs_the_fireball() {
        let blow = serde_json::json!({
            "direct_entity": {"minecraft:entity_type": "minecraft:fireball"},
            "tags": [{"expected": true, "id": "#minecraft:is_projectile"}]
        });
        let entity = |kind: &str| EntityView {
            kind: kind.into(),
            ..Default::default()
        };
        let player = entity("minecraft:player");
        let fireball = DamageView {
            kind: "minecraft:fireball".into(),
            direct: Some(entity("minecraft:fireball")),
            source: Some(player.clone()),
            ..Default::default()
        };
        assert!(damage_source(&blow, &fireball, &Flat, [0.0; 3]));
        let sword = DamageView {
            kind: "minecraft:player_attack".into(),
            direct: Some(player.clone()),
            source: Some(player.clone()),
            is_direct: true,
            ..Default::default()
        };
        assert!(!damage_source(&blow, &sword, &Flat, [0.0; 3]));
        let arrow = DamageView {
            kind: "minecraft:arrow".into(),
            direct: Some(entity("minecraft:arrow")),
            source: Some(player),
            ..Default::default()
        };
        assert!(!damage_source(&blow, &arrow, &Flat, [0.0; 3]));
        assert!(damage_source(&Value::Null, &sword, &Flat, [0.0; 3]));
    }
    fn mob(kind: &str) -> EntityView {
        EntityView {
            kind: kind.into(),
            ..Default::default()
        }
    }
    /// `entity_killed_player` by a mob's melee hit: the mob is the killer and
    /// the blow's causing and direct entity.
    #[test]
    fn entity_killed_player_by_a_mob_names_the_mob() {
        let c = serde_json::json!({
            "entity": {"minecraft:entity_type": "minecraft:polar_bear"},
            "killing_blow": {"source_entity": {"minecraft:entity_type": "minecraft:polar_bear"}}
        });
        let me = mob("minecraft:player");
        let bear = mob("minecraft:polar_bear");
        let blow = recorded_blow("minecraft:mob_attack".into(), Some(bear.clone()), [0.0; 3]);
        assert!(blow.is_direct);
        assert_eq!(
            blow.direct.as_ref().map(|e| e.kind.as_str()),
            Some("minecraft:polar_bear")
        );
        assert!(killed(&c, &me, &bear, Some(&blow), &Flat));
        let panda = mob("minecraft:panda");
        let blow = recorded_blow("minecraft:mob_attack".into(), Some(panda.clone()), [0.0; 3]);
        assert!(!killed(&c, &me, &panda, Some(&blow), &Flat));
    }
    /// `entity_killed_player` by a skeleton's arrow: the shooter is the
    /// killer and the blow's causing entity, the arrow its direct one.
    #[test]
    fn entity_killed_player_by_an_arrow_names_the_shooter() {
        let c = serde_json::json!({
            "entity": {"minecraft:entity_type": "minecraft:skeleton"},
            "killing_blow": {
                "direct_entity": {"minecraft:entity_type": "minecraft:arrow"},
                "source_entity": {"minecraft:entity_type": "minecraft:skeleton"},
                "is_direct": false
            }
        });
        let me = mob("minecraft:player");
        let skeleton = mob("minecraft:skeleton");
        let blow = recorded_blow(
            "minecraft:arrow".into(),
            Some(skeleton.clone()),
            [1.0, 2.0, 3.0],
        );
        assert!(!blow.is_direct);
        assert_eq!(
            blow.direct.as_ref().map(|e| e.position),
            Some([1.0, 2.0, 3.0])
        );
        assert!(killed(&c, &me, &skeleton, Some(&blow), &Flat));
        // Shot point-blank, not with an arrow: the direct entity is the skeleton.
        let melee = recorded_blow(
            "minecraft:mob_attack".into(),
            Some(skeleton.clone()),
            [0.0; 3],
        );
        assert!(!killed(&c, &me, &skeleton, Some(&melee), &Flat));
    }
    /// A blow with no causing entity fails a `source_entity` test, and with
    /// no blow at all any `killing_blow` fails.
    #[test]
    fn a_blow_with_no_killer_fails_its_entity_tests() {
        let c = serde_json::json!({
            "killing_blow": {"source_entity": {"minecraft:entity_type": "minecraft:zombie"}}
        });
        let me = mob("minecraft:player");
        let zombie = mob("minecraft:zombie");
        let fall = recorded_blow("minecraft:fall".into(), None, [0.0; 3]);
        assert!(fall.direct.is_none() && fall.source.is_none());
        assert!(!killed(&c, &me, &zombie, Some(&fall), &Flat));
        assert!(!killed(&c, &me, &zombie, None, &Flat));
        assert!(killed(&serde_json::json!({}), &me, &zombie, None, &Flat));
    }
    #[test]
    fn uh_oh_accepts_either_tnt_event_only_for_adult_sulfur_cubes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../.local/horizon-client/1.21.5/data/minecraft/advancement/husbandry/uh_oh.json",
        );
        if !path.exists() {
            return;
        }
        let json = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let advancement = parse("minecraft:husbandry/uh_oh", &json).unwrap();
        assert_eq!(advancement.criteria.len(), 2);
        let player = EntityView {
            kind: "minecraft:player".into(),
            ..Default::default()
        };
        let mut target = EntityView {
            kind: "minecraft:sulfur_cube".into(),
            ..Default::default()
        };
        let mut stack = ItemView {
            id: "minecraft:tnt".into(),
            count: 1,
            ..Default::default()
        };
        for criterion in &advancement.criteria {
            assert!(item_entity(
                &criterion.conditions,
                &player,
                &target,
                &stack,
                &Flat
            ));
            let mut progress = Progress::default();
            progress.grant(&advancement.id, &criterion.name, "test");
            assert!(
                progress.done(&advancement),
                "either criterion must award Uh Oh"
            );
            target.baby = true;
            assert!(!item_entity(
                &criterion.conditions,
                &player,
                &target,
                &stack,
                &Flat
            ));
            target.baby = false;
            target.kind = "minecraft:pig".into();
            assert!(!item_entity(
                &criterion.conditions,
                &player,
                &target,
                &stack,
                &Flat
            ));
            target.kind = "minecraft:sulfur_cube".into();
            stack.id = "minecraft:stone".into();
            assert!(!item_entity(
                &criterion.conditions,
                &player,
                &target,
                &stack,
                &Flat
            ));
            stack.id = "minecraft:tnt".into();
        }
    }
    /// Only the criteria the held items could pass are tested; those that
    /// need no particular item always are.
    #[test]
    fn inventory_index_keeps_the_criteria_the_items_could_pass() {
        let criteria = [
            serde_json::json!({"items": [{"items": "minecraft:diamond"}]}),
            serde_json::json!({"items": [{"items": "#minecraft:planks"}]}),
            serde_json::json!({"items": [{"count": {"min": 2}}]}),
            serde_json::json!({"items": [{"count": 1}, {"items": ["minecraft:stick", "minecraft:apple"]}]}),
            serde_json::json!({"slots": {"empty": 0}}),
            serde_json::json!({"items": [{"items": "#minecraft:no_such_tag"}]}),
        ];
        let mut tree = Tree::default();
        for (i, conditions) in criteria.into_iter().enumerate() {
            tree.list.push(Advancement {
                id: format!("test:{i}"),
                parent: None,
                display: None,
                criteria: vec![Criterion {
                    name: "c".into(),
                    trigger: "minecraft:inventory_changed".into(),
                    conditions: LazyJson::new(&conditions),
                }],
                requirements: vec![vec!["c".into()]],
                rewards: Rewards::default(),
            });
            tree.by_trigger
                .entry("minecraft:inventory_changed".into())
                .or_default()
                .push((i, 0));
        }
        let index = InventoryIndex::build(&tree, |tag| match tag {
            "minecraft:planks" => vec!["minecraft:oak_planks", "minecraft:birch_planks"],
            _ => Vec::new(),
        });
        let found = |held: &[&str]| -> Vec<usize> {
            index
                .candidates(held.iter().copied())
                .into_iter()
                .map(|(ai, _)| ai)
                .collect()
        };
        assert_eq!(found(&[]), [2, 4]);
        assert_eq!(found(&["minecraft:dirt"]), [2, 4]);
        assert_eq!(
            found(&["minecraft:oak_planks", "minecraft:diamond"]),
            [0, 1, 2, 4]
        );
        assert_eq!(found(&["minecraft:apple", "minecraft:apple"]), [2, 3, 4]);
    }
    /// A recipe unlocked tests only the criteria that name it.
    #[test]
    fn recipe_index_keeps_the_criteria_of_the_recipe() {
        let mut tree = Tree::default();
        for (i, conditions) in [
            serde_json::json!({"recipes": "minecraft:oak_planks"}),
            serde_json::json!({"recipes": "minecraft:stick"}),
            serde_json::json!({}),
            serde_json::json!({"recipes": "minecraft:oak_planks"}),
        ]
        .into_iter()
        .enumerate()
        {
            tree.list.push(Advancement {
                id: format!("test:{i}"),
                parent: None,
                display: None,
                criteria: vec![Criterion {
                    name: "c".into(),
                    trigger: "minecraft:recipe_unlocked".into(),
                    conditions: LazyJson::new(&conditions),
                }],
                requirements: vec![vec!["c".into()]],
                rewards: Rewards::default(),
            });
            tree.by_trigger
                .entry("minecraft:recipe_unlocked".into())
                .or_default()
                .push((i, 0));
        }
        tree.index_recipes();
        assert_eq!(
            tree.recipe_criteria("minecraft:oak_planks"),
            [(0, 0), (2, 0), (3, 0)]
        );
        assert_eq!(tree.recipe_criteria("minecraft:stick"), [(1, 0), (2, 0)]);
        assert_eq!(tree.recipe_criteria("minecraft:torch"), [(2, 0)]);
    }
    #[test]
    fn bucket_axolotl_block_advancements_require_the_placed_block() {
        let ctx = Entities {
            this: None,
            origin: [0.0; 3],
            tool: None,
            block_pos: Some([0; 3]),
        };
        let stone = serde_json::json!({"type":"minecraft:match_block","blocks":"minecraft:stone"});
        let wheat = serde_json::json!({"type":"minecraft:match_block","blocks":"minecraft:wheat"});
        assert!(conditions(&stone, &ctx, &Flat));
        assert!(!conditions(&wheat, &ctx, &Flat));
        let absent = Entities {
            block_pos: None,
            ..ctx
        };
        assert!(!conditions(&stone, &absent, &Flat));
    }
    /// Data pack ids, tags and registry keys written without a namespace are
    /// `minecraft:` ones (`Identifier.parse`), wherever a predicate reads one.
    #[test]
    fn bare_ids_and_tags_mean_minecraft() {
        let w = Flat;
        let player = EntityView {
            kind: "minecraft:player".into(),
            position: [0.5, 64.0, 0.5],
            effects: vec![("minecraft:speed".into(), 0, 100)],
            ..Default::default()
        };
        let stone = ItemView {
            id: "minecraft:cobblestone".into(),
            count: 1,
            ..Default::default()
        };
        let ctx = Entities {
            this: Some(&player),
            origin: player.position,
            tool: None,
            block_pos: None,
        };
        let arrow = DamageView {
            kind: "minecraft:arrow".into(),
            ..Default::default()
        };
        let o = [0.0; 3];
        let j = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let cases = [
            (
                "item id",
                id_matches(&j(r#""cobblestone""#), "item", &stone.id, &w),
            ),
            (
                "item tag",
                id_matches(&j(r##""#stone_tool_materials""##), "item", &stone.id, &w),
            ),
            (
                "item list",
                id_matches(&j(r#"["dirt", "cobblestone"]"#), "item", &stone.id, &w),
            ),
            (
                "item predicate",
                item(&j(r#"{"items": "cobblestone"}"#), &stone, &w),
            ),
            (
                "dimension",
                location(&j(r#"{"dimension": "overworld"}"#), player.position, &w),
            ),
            (
                "biome",
                location(&j(r#"{"biomes": "plains"}"#), player.position, &w),
            ),
            (
                "entity type",
                entity(&j(r#"{"minecraft:entity_type": "player"}"#), &player, &w, o),
            ),
            (
                "sub-predicate key",
                entity(&j(r#"{"entity_type": "minecraft:player"}"#), &player, &w, o),
            ),
            (
                "effect key",
                entity(
                    &j(r#"{"minecraft:effects": {"speed": {}}}"#),
                    &player,
                    &w,
                    o,
                ),
            ),
            (
                "damage tag",
                damage_source(
                    &j(r##"{"tags": [{"id": "#is_projectile", "expected": true}]}"##),
                    &arrow,
                    &w,
                    o,
                ),
            ),
            (
                "condition type",
                conditions(
                    &j(r#"{"type": "entity_properties", "entity": "this",
                        "predicate": {"minecraft:entity_type": "minecraft:player"}}"#),
                    &ctx,
                    &w,
                ),
            ),
            // `TagPredicate.id` is a holder set: one damage type is that type.
            (
                "damage type",
                damage_source(&j(r#"{"tags": [{"id": "arrow"}]}"#), &arrow, &w, o),
            ),
            // Near misses stay misses.
            (
                "other item",
                !id_matches(&j(r#"["dirt", "stone"]"#), "item", &stone.id, &w),
            ),
            (
                "other dimension",
                !location(&j(r#"{"dimension": "the_nether"}"#), player.position, &w),
            ),
            (
                "other effect",
                !entity(&j(r#"{"effects": {"slowness": {}}}"#), &player, &w, o),
            ),
            (
                "other damage type",
                !damage_source(&j(r#"{"tags": [{"id": "fireball"}]}"#), &arrow, &w, o),
            ),
            (
                "the type key is no sub-predicate",
                !entity(&j(r#"{"type": "player"}"#), &player, &w, o),
            ),
        ];
        let failed: Vec<&str> = cases.iter().filter(|c| !c.1).map(|c| c.0).collect();
        assert!(
            failed.is_empty(),
            "bare ids not read as minecraft: {failed:?}"
        );
    }
    /// A bare trigger, item or recipe id reaches the indexes as `minecraft:`.
    #[test]
    fn bare_ids_reach_the_trigger_and_item_indexes() {
        let a = parse(
            "test:a",
            &serde_json::json!({"criteria": {
                "items": {"trigger": "inventory_changed",
                    "conditions": {"items": [{"items": ["cobblestone", "#planks"]}]}},
                "recipe": {"trigger": "recipe_unlocked", "conditions": {"recipes": "stick"}}
            }}),
        )
        .unwrap();
        let mut tree = Tree::default();
        for (ci, c) in a.criteria.iter().enumerate() {
            tree.by_trigger
                .entry(c.trigger.clone())
                .or_default()
                .push((0, ci));
        }
        tree.list.push(a);
        tree.index_recipes();
        let index = InventoryIndex::build(&tree, |tag| match tag {
            "minecraft:planks" => vec!["minecraft:oak_planks"],
            _ => Vec::new(),
        });
        let mut failed = Vec::new();
        if !tree.by_trigger.contains_key("minecraft:inventory_changed") {
            failed.push("trigger");
        }
        if index.candidates(["minecraft:cobblestone"]).is_empty() {
            failed.push("item index id");
        }
        if index.candidates(["minecraft:oak_planks"]).is_empty() {
            failed.push("item index tag");
        }
        if tree.recipe_criteria("minecraft:stick").is_empty() {
            failed.push("recipe index");
        }
        assert!(
            failed.is_empty(),
            "bare ids not read as minecraft: {failed:?}"
        );
    }
    #[test]
    fn predicates_match_tags_ranges_and_locations() {
        let w = Flat;
        let stone = ItemView {
            id: "minecraft:cobblestone".into(),
            count: 3,
            ..Default::default()
        };
        assert!(item(
            &serde_json::json!({"items": "#minecraft:stone_tool_materials"}),
            &stone,
            &w
        ));
        assert!(!item(
            &serde_json::json!({"items": "minecraft:dirt"}),
            &stone,
            &w
        ));
        assert!(item(&serde_json::json!({"count": {"min": 2}}), &stone, &w));
        let player = EntityView {
            kind: "minecraft:player".into(),
            position: [0.5, 64.0, 0.5],
            ..Default::default()
        };
        let cond = serde_json::json!({
            "type": "minecraft:entity_properties",
            "entity": "this",
            "predicate": {"minecraft:location": {"structures": "minecraft:village_plains"}}
        });
        let ctx = Entities {
            this: Some(&player),
            origin: player.position,
            tool: None,
            block_pos: None,
        };
        assert!(conditions(&cond, &ctx, &w));
        let mut p = Progress::default();
        let a = parse(
            "minecraft:t",
            &serde_json::json!({"criteria": {"a": {"trigger": "minecraft:tick"}, "b": {"trigger": "minecraft:tick"}},
                "requirements": [["a", "b"]]}),
        )
        .unwrap();
        assert!(!p.done(&a));
        p.grant("minecraft:t", "b", "now");
        assert!(p.done(&a));
    }
    #[test]
    fn layout_spreads_children_like_tree_node_position() {
        let mut tree = Tree::default();
        let shown = Display {
            icon: String::new(),
            title: Value::Null,
            description: Value::Null,
            frame: Frame::Task,
            background: None,
            show_toast: true,
            announce: true,
            hidden: false,
        };
        // Sorted ids; "b" names a parent that sorts after it.
        for (id, parent) in [
            ("a", Some("r")),
            ("b", Some("e")),
            ("c", Some("a")),
            ("d", Some("a")),
            ("e", Some("r")),
            ("r", None),
        ] {
            tree.by_id.insert(id.into(), tree.list.len());
            tree.list.push(Advancement {
                id: id.into(),
                parent: parent.map(Into::into),
                display: Some(shown.clone()),
                criteria: Vec::new(),
                requirements: Vec::new(),
                rewards: Rewards::default(),
            });
        }
        let kids = tree.children();
        assert_eq!(kids[5], vec![0, 4]);
        let l = tree.layout();
        assert_eq!(l[5], Some((0, 1.25)));
        assert_eq!(l[0], Some((1, 0.5)));
        assert_eq!(l[2], Some((2, 0.0)));
        assert_eq!(l[3], Some((2, 1.0)));
        assert_eq!(l[4], Some((1, 2.0)));
        assert_eq!(l[1], Some((2, 2.0)));
    }
    /// A tree of the given advancements, indexed as `load_with` does.
    fn tree_of(list: &[(&str, Value)]) -> Tree {
        let mut tree = Tree::default();
        for (id, v) in list {
            let a = parse(id, v).expect("an advancement");
            for (ci, c) in a.criteria.iter().enumerate() {
                (tree.by_trigger.entry(c.trigger.clone()).or_default()).push((tree.list.len(), ci));
            }
            tree.by_id.insert((*id).into(), tree.list.len());
            tree.list.push(a);
        }
        tree.index_player_facts();
        tree
    }
    /// Whether the player `facts` match `{"type_specific/player": p}`.
    fn player_matches(p: Value, facts: &PlayerFacts) -> bool {
        let me = EntityView {
            kind: "minecraft:player".into(),
            player_facts: facts.clone(),
            ..EntityView::default()
        };
        entity(&json!({"type_specific/player": p}), &me, &Flat, [0.0; 3])
    }
    #[test]
    fn player_level_is_tested_in_its_bounds() {
        let five = PlayerFacts {
            level: Some(5),
            ..PlayerFacts::default()
        };
        for (level, expected) in [
            (json!({"min": 5}), true),
            (json!({"min": 6}), false),
            (json!({"max": 4}), false),
            (json!({"min": 1, "max": 5}), true),
            (json!(5), true),
            (json!(6), false),
        ] {
            assert_eq!(
                player_matches(json!({"level": level}), &five),
                expected,
                "{level}"
            );
        }
        // Not filled: a level asked fails, none asked passes.
        assert!(!player_matches(
            json!({"level": {"min": 0}}),
            &PlayerFacts::default()
        ));
        assert!(player_matches(json!({}), &PlayerFacts::default()));
    }
    #[test]
    fn player_stats_match_each_counter_by_type_and_id() {
        let mut counts: BTreeMap<String, BTreeMap<String, i32>> = BTreeMap::new();
        (counts.entry("minecraft:custom".into()).or_default())
            .insert("minecraft:walk_one_cm".into(), 1000);
        (counts.entry("minecraft:mined".into()).or_default()).insert("minecraft:stone".into(), 3);
        let facts = PlayerFacts {
            stats: Some(counts),
            ..PlayerFacts::default()
        };
        let stat =
            |ty: &str, id: &str, value: Value| json!({"type": ty, "stat": id, "value": value});
        for (stats, expected) in [
            (
                vec![stat(
                    "minecraft:custom",
                    "minecraft:walk_one_cm",
                    json!({"min": 1000}),
                )],
                true,
            ),
            (
                vec![stat(
                    "minecraft:custom",
                    "minecraft:walk_one_cm",
                    json!({"min": 1001}),
                )],
                false,
            ),
            (
                vec![stat(
                    "minecraft:custom",
                    "minecraft:walk_one_cm",
                    json!({"max": 999}),
                )],
                false,
            ),
            // Bare ids are `minecraft:` ones.
            (
                vec![stat("custom", "walk_one_cm", json!({"min": 1000}))],
                true,
            ),
            // The same id under another type is another counter: never counted, 0.
            (
                vec![stat(
                    "minecraft:mined",
                    "minecraft:walk_one_cm",
                    json!({"min": 1}),
                )],
                false,
            ),
            (
                vec![stat(
                    "minecraft:mined",
                    "minecraft:walk_one_cm",
                    json!({"max": 0}),
                )],
                true,
            ),
            (
                vec![stat("minecraft:killed", "minecraft:zombie", json!(0))],
                true,
            ),
            // Every entry must match.
            (
                vec![
                    stat("minecraft:mined", "minecraft:stone", json!({"min": 3})),
                    stat(
                        "minecraft:custom",
                        "minecraft:walk_one_cm",
                        json!({"min": 5000}),
                    ),
                ],
                false,
            ),
            (
                vec![
                    stat("minecraft:mined", "minecraft:stone", json!({"min": 3})),
                    stat(
                        "minecraft:custom",
                        "minecraft:walk_one_cm",
                        json!({"min": 500}),
                    ),
                ],
                true,
            ),
        ] {
            let p = json!({"stats": stats});
            assert_eq!(player_matches(p.clone(), &facts), expected, "{p}");
        }
        let walked = json!({"stats": [stat("custom", "walk_one_cm", json!({"min": 0}))]});
        assert!(!player_matches(walked, &PlayerFacts::default()));
    }
    #[test]
    fn player_recipes_are_known_or_not_as_asked() {
        let facts = PlayerFacts {
            recipes: Some(["minecraft:iron_pickaxe".to_owned()].into()),
            ..PlayerFacts::default()
        };
        for (recipes, expected) in [
            (json!({"minecraft:iron_pickaxe": true}), true),
            (json!({"iron_pickaxe": true}), true),
            (json!({"minecraft:iron_pickaxe": false}), false),
            (json!({"minecraft:diamond_pickaxe": false}), true),
            (json!({"minecraft:diamond_pickaxe": true}), false),
            (
                json!({"minecraft:iron_pickaxe": true, "minecraft:diamond_pickaxe": true}),
                false,
            ),
        ] {
            assert_eq!(
                player_matches(json!({"recipes": recipes}), &facts),
                expected,
                "{recipes}"
            );
        }
        let unknown = json!({"recipes": {"minecraft:diamond_pickaxe": false}});
        assert!(!player_matches(unknown, &PlayerFacts::default()));
    }
    #[test]
    fn player_advancements_are_done_or_have_their_criteria_as_asked() {
        let tick = json!({"trigger": "minecraft:tick"});
        let tree = Arc::new(tree_of(&[(
            "pack:a",
            json!({"criteria": {"x": tick, "y": tick}}),
        )]));
        let mut progress = Progress::default();
        progress.grant("pack:a", "x", "2026-11-04 12:00:00 +0000");
        let half = PlayerFacts {
            advancements: Some((tree.clone(), progress.clone())),
            ..PlayerFacts::default()
        };
        for (advancements, expected) in [
            (json!({"pack:a": true}), false),
            (json!({"pack:a": false}), true),
            (json!({"pack:a": {"x": true}}), true),
            (json!({"pack:a": {"x": false}}), false),
            (json!({"pack:a": {"y": true}}), false),
            (json!({"pack:a": {"y": false}}), true),
            (json!({"pack:a": {"x": true, "y": true}}), false),
            // A criterion the advancement doesn't have, or an advancement
            // that isn't loaded, matches nothing.
            (json!({"pack:a": {"z": false}}), false),
            (json!({"pack:missing": false}), false),
        ] {
            assert_eq!(
                player_matches(json!({"advancements": advancements}), &half),
                expected,
                "{advancements}"
            );
        }
        progress.grant("pack:a", "y", "2026-11-04 12:00:01 +0000");
        let done = PlayerFacts {
            advancements: Some((tree, progress)),
            ..PlayerFacts::default()
        };
        assert!(player_matches(
            json!({"advancements": {"pack:a": true}}),
            &done
        ));
        assert!(!player_matches(
            json!({"advancements": {"pack:a": false}}),
            &done
        ));
        let asked = json!({"advancements": {"pack:a": false}});
        assert!(!player_matches(asked, &PlayerFacts::default()));
    }
    #[test]
    fn player_facts_are_asked_by_the_triggers_that_name_them() {
        let player = |p: Value| {
            json!({"player": [{"condition": "minecraft:entity_properties", "entity": "this",
                "predicate": {"minecraft:type_specific/player": p}}]})
        };
        let tree = tree_of(&[
            (
                "pack:walk",
                json!({"criteria": {"c": {"trigger": "minecraft:tick",
                    "conditions": player(json!({"stats": [{"type": "minecraft:custom",
                        "stat": "minecraft:walk_one_cm", "value": {"min": 1}}]}))}}}),
            ),
            (
                "pack:milestone",
                json!({"criteria": {"c": {"trigger": "minecraft:location",
                    "conditions": player(json!({"advancements": {"pack:walk": true},
                        "level": {"min": 30}}))}}}),
            ),
            (
                "pack:ref",
                json!({"criteria": {"c": {"trigger": "minecraft:inventory_changed",
                    "conditions": {"player": [{"condition": "minecraft:reference",
                        "name": "pack:p"}]}}}}),
            ),
            (
                "pack:recipe",
                json!({"criteria": {"c": {"trigger": "minecraft:recipe_unlocked",
                    "conditions": {"recipe": "minecraft:iron_pickaxe"}},
                    "d": {"trigger": "minecraft:using_item",
                    "conditions": player(json!({"gamemode": ["survival"]}))}}}),
            ),
        ]);
        let none = FactsAsked::default();
        assert_eq!(
            tree.player_facts_asked("minecraft:tick"),
            FactsAsked {
                stats: true,
                ..none
            }
        );
        assert_eq!(
            tree.player_facts_asked("minecraft:location"),
            FactsAsked {
                advancements: true,
                level: true,
                ..none
            }
        );
        assert_eq!(
            tree.player_facts_asked("minecraft:inventory_changed"),
            FactsAsked::ALL
        );
        assert_eq!(tree.player_facts_asked("minecraft:recipe_unlocked"), none);
        assert_eq!(tree.player_facts_asked("minecraft:using_item"), none);
    }
    #[test]
    fn a_command_predicate_asks_only_the_player_facts_it_names() {
        let player = |p: Value| {
            json!({"condition": "minecraft:entity_properties", "entity": "this",
                "predicate": {"type_specific/player": p}})
        };
        let none = FactsAsked::default();
        for (v, expected) in [
            // Nothing of the player's records: nothing copied.
            (
                json!({"condition": "minecraft:entity_properties", "entity": "this",
                "predicate": {"flags": {"is_sneaking": true}}}),
                none,
            ),
            (player(json!({"gamemode": ["survival"]})), none),
            (
                json!({"condition": "minecraft:random_chance", "chance": 0.5}),
                none,
            ),
            // A field named elsewhere than in a player predicate.
            (
                json!({"function": "minecraft:enchant_with_levels", "levels": 30,
                "conditions": [{"condition": "minecraft:inverted",
                "term": {"condition": "minecraft:entity_properties", "entity": "this",
                "predicate": {"minecraft:effects": {"minecraft:speed": {}}}}}]}),
                none,
            ),
            (
                player(json!({"level": {"min": 3}})),
                FactsAsked {
                    level: true,
                    ..none
                },
            ),
            // Nested in a list, under `inverted`, in an item modifier.
            (
                json!([{"function": "minecraft:set_count", "count": 2, "conditions": [
                    {"condition": "minecraft:inverted", "term": player(json!({
                        "stats": [], "recipes": {"minecraft:bread": true}}))}]}]),
                FactsAsked {
                    stats: true,
                    recipes: true,
                    ..none
                },
            ),
            (
                json!({"condition": "minecraft:all_of", "terms": [player(json!(
                    {"advancements": {"minecraft:story/root": true}}))]}),
                FactsAsked {
                    advancements: true,
                    ..none
                },
            ),
            // A predicate file could ask anything.
            (
                json!({"condition": "reference", "name": "pack:p"}),
                FactsAsked::ALL,
            ),
            (
                json!([{"function": "minecraft:reference", "name": "pack:m"}]),
                FactsAsked::ALL,
            ),
        ] {
            assert_eq!(facts_asked_in(&v), expected, "{v}");
        }
    }
    #[test]
    fn raw_1215_predicates_normalize_at_use_and_random_chance_draws() {
        use horizon_core::random::{LegacyRandom, RandomSource};
        let w = Flat;
        let sheep = EntityView {
            kind: "minecraft:sheep".into(),
            ..Default::default()
        };
        let cow = EntityView {
            kind: "minecraft:cow".into(),
            ..Default::default()
        };
        fn ctx(e: &EntityView) -> Entities<'_> {
            Entities {
                this: Some(e),
                origin: [0.0; 3],
                tool: None,
                block_pos: None,
            }
        }
        let pred = json!({"condition": "minecraft:entity_properties", "entity": "this",
            "predicate": {"type": "minecraft:sheep"}});
        assert!(conditions(&pred, &ctx(&sheep), &w));
        assert!(!conditions(&pred, &ctx(&cow), &w));
        // Raw 1.21.5 `type_specific` player facts normalize too.
        let facts = json!([{"condition": "minecraft:entity_properties", "entity": "this",
            "predicate": {"type": "minecraft:player",
                "type_specific": {"type": "minecraft:player",
                    "advancements": {"pack:a": true}}}}]);
        assert_eq!(
            facts_asked_in(&facts),
            FactsAsked {
                advancements: true,
                ..Default::default()
            }
        );
        let inv = json!([{"condition": "minecraft:inverted", "term": {
            "condition": "minecraft:entity_properties", "entity": "this",
            "predicate": {"type": "minecraft:sheep"}}}]);
        assert!(!conditions(&inv, &ctx(&sheep), &w));
        assert!(conditions(&inv, &ctx(&cow), &w));
        assert!(conditions(
            &json!({"condition": "minecraft:random_chance", "chance": 1.0}),
            &ctx(&sheep),
            &w
        ));
        assert!(!conditions(
            &json!({"condition": "minecraft:random_chance", "chance": 0.0}),
            &ctx(&sheep),
            &w
        ));
        // A real chance draws from the generator `with_random` installs.
        let mut expected = LegacyRandom::new(42);
        let draw = expected.next_float();
        let (got, mut advanced) = with_random(LegacyRandom::new(42), || {
            conditions(
                &json!({"condition": "minecraft:random_chance", "chance": 0.5}),
                &ctx(&sheep),
                &w,
            )
        });
        assert_eq!(got, draw < 0.5);
        assert_eq!(advanced.next_int(), expected.next_int());
    }
    /// `grant @s everything` grants in the Java `HashMap` order of
    /// `AdvancementTree`: 1.21.5's 23 rewarding advancements accumulate in
    /// f32 in that order to level 43 with 37 points; sorted-id order gives 36.
    #[test]
    fn grant_everythings_rewards_accumulate_in_java_hash_map_order() {
        const REWARDS: &[(&str, i32)] = &[
            ("adventure/bullseye", 50),
            ("adventure/overoverkill", 50),
            ("adventure/sniper_duel", 50),
            ("adventure/arbalistic", 85),
            ("adventure/blowback", 40),
            ("adventure/kill_all_mobs", 100),
            ("adventure/hero_of_the_village", 100),
            ("adventure/two_birds_one_arrow", 65),
            ("adventure/trim_with_all_exclusive_armor_patterns", 150),
            ("adventure/adventuring_time", 500),
            ("nether/uneasy_alliance", 100),
            ("nether/return_to_sender", 50),
            ("nether/all_potions", 100),
            ("nether/all_effects", 1000),
            ("nether/fast_travel", 100),
            ("nether/netherite_armor", 100),
            ("nether/explore_nether", 500),
            ("husbandry/complete_catalogue", 50),
            ("husbandry/obtain_netherite_hoe", 100),
            ("husbandry/balanced_diet", 100),
            ("husbandry/bred_all_animals", 100),
            ("end/levitate", 50),
            ("husbandry/whole_pack", 50),
        ];
        let ids: Vec<&str> = REWARDS.iter().map(|(id, _)| *id).collect();
        let order = super::java_hash_map_order_at(&ids, 2048);
        assert_eq!(
            order.first().map(|&i| REWARDS[i].0),
            Some("adventure/trim_with_all_exclusive_armor_patterns")
        );
        assert_eq!(
            order.last().map(|&i| REWARDS[i].0),
            Some("husbandry/complete_catalogue")
        );
        let points = |order: &[usize]| {
            let mut xp = crate::entities::Experience::default();
            for &i in order {
                let _ = xp.give(REWARDS[i].1);
            }
            (xp.progress * crate::entities::Experience::needed(xp.level) as f32) as i32
        };
        assert_eq!(points(&order), 37);
        let mut sorted: Vec<usize> = (0..REWARDS.len()).collect();
        sorted.sort_by_key(|&i| REWARDS[i].0);
        assert_eq!(points(&sorted), 36, "the f32 accumulation is order-sensitive");
    }
    #[test]
    fn saved_dates_read_back_to_their_instant() {
        for secs in [0, 951_782_400, 1_792_216_800, 4_107_542_399] {
            assert_eq!(date_millis(&date_text(secs)), Some(secs * 1000));
        }
        assert_eq!(
            date_millis("2026-10-17 07:30:00 +0200"),
            date_millis("2026-10-17 05:30:00 +0000")
        );
        assert_eq!(date_millis("not a date"), None);
    }
}
