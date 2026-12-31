//! Potions and the brewing stand: the `Potions` / `MobEffects` registries (code
//! in vanilla, ported as tables), data-driven `minecraft:brewing` recipes from
//! `data/minecraft/recipe/brewing` (or 1.21.5's hardcoded `PotionBrewing` mixes
//! when that folder does not exist), potion colours and tooltips, and
//! `BrewingStandBlockEntity.serverTick`.
pub use crate::chunk::block_entity::BrewingStand;
use crate::{
    items::{ItemStack, Items},
    providers::Providers,
};
use horizon_world::loot::PackOverlay;
use serde_json::Value;
use std::{collections::HashSet, path::Path};

pub use horizon_client_core::potions::{
    BASE_POTION_COLOR, Category, EFFECTS, EffectDef, POTIONS, PotionDef, all_effects,
    description_id, effect, is_mod_effect, mod_effects, namespaced, potion, potion_color,
    register_mod_effects,
};
/// `MobEffectUtil.formatDuration` at 20 TPS.
pub fn format_duration(ticks: i32) -> String {
    format_tick_duration(ticks, 20.0)
}
/// `StringUtil.formatTickDuration`: mm:ss, or hh:mm:ss from an hour up, every
/// field two digits.
pub fn format_tick_duration(ticks: i32, tick_rate: f32) -> String {
    let secs = (ticks as f32 / tick_rate).floor() as i32;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
/// `item.minecraft.potion.effect.<name>` style translation key for a potion item.
pub fn potion_name_key(item: &str, potion: Option<&str>) -> String {
    let prefix = item.trim_start_matches("minecraft:");
    let suffix = potion.and_then(self::potion).map_or("empty", |p| p.name);
    format!("item.minecraft.{prefix}.effect.{suffix}")
}
/// `PotionContents.getAllEffects`: the potion's effects, then the stack's
/// `custom_effects` (id, duration, amplifier). Unknown effect ids are dropped.
pub fn contents_effects(stack: &ItemStack) -> Vec<(&'static str, i32, i32)> {
    let potion = stack.potion().and_then(self::potion);
    let custom = stack.custom_potion_effects();
    potion
        .map_or(&[][..], |d| d.effects)
        .iter()
        .copied()
        .chain(
            custom
                .iter()
                .filter_map(|(id, duration, amp)| Some((effect(id)?.id, *duration, *amp))),
        )
        .collect()
}
/// Roman amplifier suffix (`potion.potency.N`) and duration lines of a potion.
pub fn tooltip(
    potion: Option<&str>,
    scale: f32,
    translate: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, Category)> {
    let Some(def) = potion.and_then(self::potion) else {
        return vec![];
    };
    if def.effects.is_empty() {
        return vec![(
            translate("effect.none").unwrap_or_else(|| "No Effects".into()),
            Category::Neutral,
        )];
    }
    effect_lines(def.effects.iter().copied(), scale, translate)
}
/// `PotionContents.addPotionTooltip`'s line per effect: its name, potency and
/// scaled duration, for (effect id, duration, amplifier) entries.
pub fn effect_lines<'a>(
    effects: impl IntoIterator<Item = (&'a str, i32, i32)>,
    scale: f32,
    translate: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, Category)> {
    effects
        .into_iter()
        .map(|(e, duration, amp)| {
            let e = e.trim_start_matches("minecraft:");
            let mut line = translate(&description_id(e)).unwrap_or_else(|| e.to_owned());
            if amp > 0 {
                line.push(' ');
                line.push_str(
                    &translate(&format!("potion.potency.{amp}"))
                        .unwrap_or_else(|| crate::enchant::level_name(amp as u32 + 1)),
                );
            }
            let instant = effect(e).is_some_and(|d| d.instant);
            let scaled = (duration as f32 * scale) as i32;
            if !instant && scaled > 20 {
                line = format!("{line} ({})", format_duration(scaled));
            }
            (line, effect(e).map_or(Category::Neutral, |d| d.category))
        })
        .collect()
}

/// A `PotionIngredient`: item ids plus an optional potion filter.
#[derive(Clone, Debug)]
pub struct PotionIngredient {
    pub items: HashSet<String>,
    pub potions: Option<HashSet<String>>,
}
impl PotionIngredient {
    fn parse(v: &Value, items: &Items) -> Self {
        let mut set = HashSet::new();
        let add = |s: &str, set: &mut HashSet<String>| match s.strip_prefix('#') {
            Some(tag) => set.extend(items.item_tags.get(tag).into_iter().flatten().cloned()),
            None => {
                set.insert(s.to_owned());
            }
        };
        match &v["item"] {
            Value::String(s) => add(s, &mut set),
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .for_each(|s| add(s, &mut set)),
            _ => {}
        }
        let potions = match &v["potion_contents"]["potions"] {
            Value::String(s) => Some([s.clone()].into_iter().collect()),
            Value::Array(a) => Some(
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect(),
            ),
            _ => None,
        };
        Self {
            items: set,
            potions,
        }
    }
    pub fn test(&self, stack: &ItemStack) -> bool {
        self.items.contains(&*stack.item)
            && self
                .potions
                .as_ref()
                .is_none_or(|p| stack.potion().is_some_and(|x| p.contains(x)))
    }
}
#[derive(Clone, Debug)]
pub struct BrewingRecipe {
    pub id: String,
    pub input: PotionIngredient,
    pub reagent: PotionIngredient,
    pub output: ItemStack,
}
pub struct Brewing {
    pub recipes: Vec<BrewingRecipe>,
    /// `RecipePropertySet.BREWING_REAGENTS`.
    pub reagents: HashSet<String>,
    /// Items accepted in the bottle slots (`PotionIngredient.isPotionInput`).
    pub inputs: HashSet<String>,
}
/// The bottle items of `PotionBrewing.addVanillaMixes`, in registry order.
const VANILLA_1215_CONTAINERS: [&str; 3] = ["potion", "splash_potion", "lingering_potion"];
/// `PotionBrewing.addVanillaMixes`'s potion mixes in order, as
/// `(from potion, reagent item, to potion)` without the `minecraft:` namespace.
/// `addStartMix(item, to)` is expanded to its two mixes:
/// `water + item -> mundane` and `awkward + item -> to`.
const VANILLA_1215_POTION_MIXES: [(&str, &str, &str); 63] = [
    ("water", "glowstone_dust", "thick"),
    ("water", "redstone", "mundane"),
    ("water", "nether_wart", "awkward"),
    ("water", "breeze_rod", "mundane"),
    ("awkward", "breeze_rod", "wind_charged"),
    ("water", "slime_block", "mundane"),
    ("awkward", "slime_block", "oozing"),
    ("water", "stone", "mundane"),
    ("awkward", "stone", "infested"),
    ("water", "cobweb", "mundane"),
    ("awkward", "cobweb", "weaving"),
    ("awkward", "golden_carrot", "night_vision"),
    ("night_vision", "redstone", "long_night_vision"),
    ("night_vision", "fermented_spider_eye", "invisibility"),
    (
        "long_night_vision",
        "fermented_spider_eye",
        "long_invisibility",
    ),
    ("invisibility", "redstone", "long_invisibility"),
    ("water", "magma_cream", "mundane"),
    ("awkward", "magma_cream", "fire_resistance"),
    ("fire_resistance", "redstone", "long_fire_resistance"),
    ("water", "rabbit_foot", "mundane"),
    ("awkward", "rabbit_foot", "leaping"),
    ("leaping", "redstone", "long_leaping"),
    ("leaping", "glowstone_dust", "strong_leaping"),
    ("leaping", "fermented_spider_eye", "slowness"),
    ("long_leaping", "fermented_spider_eye", "long_slowness"),
    ("slowness", "redstone", "long_slowness"),
    ("slowness", "glowstone_dust", "strong_slowness"),
    ("awkward", "turtle_helmet", "turtle_master"),
    ("turtle_master", "redstone", "long_turtle_master"),
    ("turtle_master", "glowstone_dust", "strong_turtle_master"),
    ("swiftness", "fermented_spider_eye", "slowness"),
    ("long_swiftness", "fermented_spider_eye", "long_slowness"),
    ("water", "sugar", "mundane"),
    ("awkward", "sugar", "swiftness"),
    ("swiftness", "redstone", "long_swiftness"),
    ("swiftness", "glowstone_dust", "strong_swiftness"),
    ("awkward", "pufferfish", "water_breathing"),
    ("water_breathing", "redstone", "long_water_breathing"),
    ("water", "glistering_melon_slice", "mundane"),
    ("awkward", "glistering_melon_slice", "healing"),
    ("healing", "glowstone_dust", "strong_healing"),
    ("healing", "fermented_spider_eye", "harming"),
    ("strong_healing", "fermented_spider_eye", "strong_harming"),
    ("harming", "glowstone_dust", "strong_harming"),
    ("poison", "fermented_spider_eye", "harming"),
    ("long_poison", "fermented_spider_eye", "harming"),
    ("strong_poison", "fermented_spider_eye", "strong_harming"),
    ("water", "spider_eye", "mundane"),
    ("awkward", "spider_eye", "poison"),
    ("poison", "redstone", "long_poison"),
    ("poison", "glowstone_dust", "strong_poison"),
    ("water", "ghast_tear", "mundane"),
    ("awkward", "ghast_tear", "regeneration"),
    ("regeneration", "redstone", "long_regeneration"),
    ("regeneration", "glowstone_dust", "strong_regeneration"),
    ("water", "blaze_powder", "mundane"),
    ("awkward", "blaze_powder", "strength"),
    ("strength", "redstone", "long_strength"),
    ("strength", "glowstone_dust", "strong_strength"),
    ("water", "fermented_spider_eye", "weakness"),
    ("weakness", "redstone", "long_weakness"),
    ("awkward", "phantom_membrane", "slow_falling"),
    ("slow_falling", "redstone", "long_slow_falling"),
];
/// `PotionBrewing.Builder.addContainerRecipe`'s two container mixes, as
/// `(from item, reagent item, to item)` without the `minecraft:` namespace.
/// They keep the input potion on the new container item and apply to every
/// potion, including `luck` (which has no potion mixes).
const VANILLA_1215_CONTAINER_MIXES: [(&str, &str, &str); 2] = [
    ("potion", "gunpowder", "splash_potion"),
    ("splash_potion", "dragon_breath", "lingering_potion"),
];
fn item_only_ingredient(item: String) -> PotionIngredient {
    PotionIngredient {
        items: [item].into_iter().collect(),
        potions: None,
    }
}
fn potion_only_ingredient(container: &str, potion: &str) -> PotionIngredient {
    PotionIngredient {
        items: [format!("minecraft:{container}")].into_iter().collect(),
        potions: Some([format!("minecraft:{potion}")].into_iter().collect()),
    }
}
/// The recipes `PotionBrewing.bootstrap` registers in 1.21.5: each potion mix
/// applies to every potion bottle item (keeping the item), and each container
/// mix applies to every registered potion (keeping the potion), expanded into
/// the same per-container shape as 26.3's data-driven files.
fn vanilla_1215_recipes() -> Vec<BrewingRecipe> {
    let mut recipes = Vec::with_capacity(
        VANILLA_1215_POTION_MIXES.len() * VANILLA_1215_CONTAINERS.len()
            + VANILLA_1215_CONTAINER_MIXES.len() * POTIONS.len(),
    );
    for &(from, reagent, to) in &VANILLA_1215_POTION_MIXES {
        for container in VANILLA_1215_CONTAINERS {
            recipes.push(BrewingRecipe {
                id: format!("minecraft:brewing/{container}_{from}_{reagent}"),
                input: potion_only_ingredient(container, from),
                reagent: item_only_ingredient(format!("minecraft:{reagent}")),
                output: ItemStack::new(&format!("minecraft:{container}"), 1)
                    .with_potion(&format!("minecraft:{to}")),
            });
        }
    }
    for &(from, reagent, to) in &VANILLA_1215_CONTAINER_MIXES {
        for potion in POTIONS {
            let potion_id = format!("minecraft:{}", potion.id);
            recipes.push(BrewingRecipe {
                id: format!("minecraft:brewing/{from}_{}_{reagent}", potion.id),
                input: potion_only_ingredient(from, potion.id),
                reagent: item_only_ingredient(format!("minecraft:{reagent}")),
                output: ItemStack::new(&format!("minecraft:{to}"), 1).with_potion(&potion_id),
            });
        }
    }
    recipes.sort_by(|a, b| a.id.cmp(&b.id));
    recipes
}
/// The files right in `recipe/brewing/`, parsed, by id: taken from the whole
/// recipe folder's read when another table holds it (the start loads them
/// together), else read alone. A file that doesn't parse is left out.
fn brewing_sources(root: &Path) -> Vec<(String, Value)> {
    let recipe = root.join("data/minecraft/recipe");
    let (folder, prefix) = match crate::json_folder::held(&recipe) {
        Some(folder) => (folder, "brewing/"),
        None => match crate::json_folder::read(&recipe.join("brewing")) {
            Ok(folder) => (folder, ""),
            Err(_) => return Vec::new(),
        },
    };
    folder
        .files
        .iter()
        .filter_map(|f| {
            let name = f.name.strip_prefix(prefix).filter(|n| !n.contains('/'))?;
            let v = serde_json::from_slice::<Value>(f.bytes().ok()?).ok()?;
            Some((format!("minecraft:brewing/{name}"), v))
        })
        .collect()
}
impl Brewing {
    pub fn load(root: &Path, items: &Items, overlay: &PackOverlay) -> Self {
        // NeoForge's load conditions: a file whose don't hold is silently
        // absent. Vanilla's brewing recipes carry none; a pack's can.
        let mods: Vec<String> = {
            let mut mods = horizon_items::content_namespaces::mod_ids(root);
            if !mods.iter().any(|m| m == "minecraft") {
                mods.push("minecraft".to_owned());
            }
            mods
        };
        let conditions_hold = |v: &Value| {
            horizon_world::conditions::conditions_hold(v, &|id: &str| mods.iter().any(|m| m == id))
        };
        let mut sources: Vec<(String, Value)> = brewing_sources(root);
        // The world's packs' brewing recipes over the game's own: the top
        // pack's file for each id replaces it (`SimpleJsonResourceReloadListener`).
        for (id, files) in overlay.kind("recipe") {
            if !id.starts_with("minecraft:brewing/") {
                continue;
            }
            let Ok(v) = serde_json::from_slice::<Value>(PackOverlay::top(files)) else {
                continue;
            };
            match sources.iter_mut().find(|(n, _)| n == id) {
                Some(slot) => slot.1 = v,
                None => sources.push((id.to_owned(), v)),
            }
        }
        // The gate answers the merged file, as the crafting loader's does:
        // a false-conditioned pack file leaves the lower one gone too.
        // The data's recipe filters, over the final set.
        let filters = horizon_items::recipe_filters::RecipeFilters::load(root, overlay);
        sources.retain_mut(|(id, v)| conditions_hold(v) && filters.apply(id, v));
        sources.sort_by(|a, b| a.0.cmp(&b.0));
        // 26.3's brewing recipes are data files under `recipe/brewing/`;
        // 1.21.5 has no such folder: `PotionBrewing.bootstrap` hardcodes them.
        let data_driven = root.join("data/minecraft/recipe/brewing").is_dir();
        let mut recipes = if data_driven {
            Vec::new()
        } else {
            vanilla_1215_recipes()
        };
        for (id, v) in sources {
            if v["type"] != "minecraft:brewing" {
                continue;
            }
            let mut output = ItemStack::new(
                v["output"]["id"].as_str().unwrap_or("minecraft:potion"),
                v["output"]["count"].as_u64().unwrap_or(1) as u32,
            );
            if let Some(potion) =
                v["output"]["components"]["minecraft:potion_contents"]["potion"].as_str()
            {
                output = output.with_potion(potion);
            }
            let pasted = BrewingRecipe {
                id,
                input: PotionIngredient::parse(&v["input"], items),
                reagent: PotionIngredient::parse(&v["reagent"], items),
                output,
            };
            // A pack may replace a vanilla hardcoded recipe by its id.
            match recipes.iter_mut().find(|r| r.id == pasted.id) {
                Some(slot) => *slot = pasted,
                None => recipes.push(pasted),
            }
        }
        if !data_driven {
            recipes.sort_by(|a, b| a.id.cmp(&b.id));
        }
        let reagents = recipes
            .iter()
            .flat_map(|r| r.reagent.items.iter().cloned())
            .collect();
        let inputs = recipes
            .iter()
            .flat_map(|r| r.input.items.iter().cloned())
            .chain(std::iter::once("minecraft:glass_bottle".to_owned()))
            .collect();
        Self {
            recipes,
            reagents,
            inputs,
        }
    }
    pub fn find(&self, input: &ItemStack, reagent: &ItemStack) -> Option<&BrewingRecipe> {
        self.recipes
            .iter()
            .find(|r| r.input.test(input) && r.reagent.test(reagent))
    }
    pub fn is_reagent(&self, stack: &ItemStack) -> bool {
        self.reagents.contains(&*stack.item)
    }
    pub fn is_bottle(&self, stack: &ItemStack) -> bool {
        self.inputs.contains(&*stack.item)
    }
}

/// What a brewing tick asks the world to do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrewTick {
    /// New `has_bottle_0..2` block state values.
    pub bottles: Option<[bool; 3]>,
    /// Level event 1035 (brew sound).
    pub brewed: bool,
    /// Remainders dropped at the stand.
    pub drops: Vec<ItemStack>,
}
impl BrewingStand {
    pub fn new() -> Self {
        Self {
            total_brew_time: 400,
            total_fuel: 20,
            speed: 1.0,
            ..Default::default()
        }
    }
    fn brewable(&self, brewing: &Brewing) -> bool {
        let Some(ingredient) = &self.items[3] else {
            return false;
        };
        if !brewing.is_reagent(ingredient) {
            return false;
        }
        self.items[..3]
            .iter()
            .flatten()
            .any(|b| brewing.find(b, ingredient).is_some())
    }
    /// `BrewingStandBlockEntity.serverTick`.
    pub fn tick(&mut self, brewing: &Brewing, items: &Items, providers: &Providers) -> BrewTick {
        let mut out = BrewTick::default();
        if self.fuel <= 0
            && let Some(fuel) = self.items[4].as_mut()
            && let Some((uses, speed)) = brewing_fuel(items, fuel)
        {
            self.fuel = providers.int_value(&uses);
            self.total_fuel = self.fuel;
            self.speed = providers.float_value(&speed, 1.0);
            let remainder = items.get(&fuel.item).and_then(|i| i.remainder.clone());
            fuel.count -= 1;
            if fuel.count == 0 {
                self.items[4] = remainder.map(|r| ItemStack::new(&r, 1));
            } else if let Some(r) = remainder {
                out.drops.push(ItemStack::new(&r, 1));
            }
        }
        let brewable = self.brewable(brewing);
        if self.brew_time > 0 {
            self.brew_time -= 1;
            let same = self.items[3].as_ref().map(|s| s.item.clone()) == self.ingredient;
            if self.brew_time == 0 && brewable {
                self.brew(brewing, items, &mut out);
            } else if !brewable || !same {
                self.brew_time = 0;
            }
        } else if brewable && self.fuel > 0 {
            let speed = if self.speed > 0.0 { self.speed } else { 1.0 };
            self.fuel -= 1;
            self.brew_time = (400.0 / speed).ceil() as i32;
            self.total_brew_time = self.brew_time;
            self.ingredient = self.items[3].as_ref().map(|s| s.item.clone());
        }
        let bottles = [
            self.items[0].is_some(),
            self.items[1].is_some(),
            self.items[2].is_some(),
        ];
        if self.last_bottles != Some(bottles) {
            self.last_bottles = Some(bottles);
            out.bottles = Some(bottles);
        }
        out
    }
    pub fn idle(&self) -> bool {
        let bottles = [
            self.items[0].is_some(),
            self.items[1].is_some(),
            self.items[2].is_some(),
        ];
        self.brew_time <= 0
            && self.items[3].is_none()
            && (self.fuel > 0 || self.items[4].is_none())
            && self.last_bottles == Some(bottles)
    }
    fn brew(&mut self, brewing: &Brewing, items: &Items, out: &mut BrewTick) {
        let Some(ingredient) = self.items[3].clone() else {
            return;
        };
        for slot in 0..3 {
            if let Some(input) = &self.items[slot]
                && let Some(r) = brewing.find(input, &ingredient)
            {
                self.items[slot] = Some(r.output.clone());
            }
        }
        let remainder = items
            .get(&ingredient.item)
            .and_then(|i| i.remainder.clone());
        if let Some(i) = self.items[3].as_mut() {
            i.count -= 1;
            if i.count == 0 {
                self.items[3] = remainder.map(|r| ItemStack::new(&r, 1));
            } else if let Some(r) = remainder {
                out.drops.push(ItemStack::new(&r, 1));
            }
        }
        out.brewed = true;
    }
}
/// The `minecraft:brewing_fuel` providers of an item: (uses, speed_multiplier).
pub fn brewing_fuel(items: &Items, stack: &ItemStack) -> Option<(Value, Value)> {
    items.get(&stack.item).and_then(|i| i.brewing_fuel.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_1215_brewing_recipes() {
        let items = Items::for_tests(std::collections::HashMap::new());
        let brewing = Brewing::load(Path::new(""), &items, &PackOverlay::NONE);
        // 63 potion mixes over the three potion containers, plus the two
        // container mixes over all 46 potions (including the unbrewable luck).
        assert_eq!(brewing.recipes.len(), 281);
        let item = |id: &str| ItemStack::new(&format!("minecraft:{id}"), 1);
        let potion = |kind: &str, id: &str| {
            ItemStack::new(&format!("minecraft:{kind}"), 1).with_potion(&format!("minecraft:{id}"))
        };
        let check = |kind: &str, from: &str, reagent: &str, out_kind: &str, out_potion: &str| {
            let r = brewing
                .find(&potion(kind, from), &item(reagent))
                .unwrap_or_else(|| panic!("{kind} {from} + {reagent} has no mix"));
            assert_eq!(&*r.output.item, out_kind, "{kind} {from} + {reagent}");
            assert_eq!(
                r.output.potion(),
                Some(out_potion),
                "{kind} {from} + {reagent}"
            );
        };
        check(
            "potion",
            "water",
            "nether_wart",
            "minecraft:potion",
            "minecraft:awkward",
        );
        check(
            "splash_potion",
            "water",
            "nether_wart",
            "minecraft:splash_potion",
            "minecraft:awkward",
        );
        check(
            "lingering_potion",
            "water",
            "nether_wart",
            "minecraft:lingering_potion",
            "minecraft:awkward",
        );
        check(
            "potion",
            "water",
            "glowstone_dust",
            "minecraft:potion",
            "minecraft:thick",
        );
        check(
            "potion",
            "water",
            "redstone",
            "minecraft:potion",
            "minecraft:mundane",
        );
        check(
            "potion",
            "water",
            "spider_eye",
            "minecraft:potion",
            "minecraft:mundane",
        );
        check(
            "potion",
            "awkward",
            "golden_carrot",
            "minecraft:potion",
            "minecraft:night_vision",
        );
        check(
            "potion",
            "night_vision",
            "redstone",
            "minecraft:potion",
            "minecraft:long_night_vision",
        );
        check(
            "potion",
            "night_vision",
            "fermented_spider_eye",
            "minecraft:potion",
            "minecraft:invisibility",
        );
        check(
            "potion",
            "swiftness",
            "fermented_spider_eye",
            "minecraft:potion",
            "minecraft:slowness",
        );
        check(
            "potion",
            "healing",
            "fermented_spider_eye",
            "minecraft:potion",
            "minecraft:harming",
        );
        check(
            "potion",
            "awkward",
            "turtle_helmet",
            "minecraft:potion",
            "minecraft:turtle_master",
        );
        check(
            "potion",
            "turtle_master",
            "glowstone_dust",
            "minecraft:potion",
            "minecraft:strong_turtle_master",
        );
        check(
            "potion",
            "turtle_master",
            "redstone",
            "minecraft:potion",
            "minecraft:long_turtle_master",
        );
        for (reagent, to) in [
            ("breeze_rod", "wind_charged"),
            ("slime_block", "oozing"),
            ("stone", "infested"),
            ("cobweb", "weaving"),
            ("phantom_membrane", "slow_falling"),
        ] {
            check(
                "potion",
                "awkward",
                reagent,
                "minecraft:potion",
                &format!("minecraft:{to}"),
            );
        }
        check(
            "splash_potion",
            "awkward",
            "blaze_powder",
            "minecraft:splash_potion",
            "minecraft:strength",
        );
        check(
            "lingering_potion",
            "swiftness",
            "redstone",
            "minecraft:lingering_potion",
            "minecraft:long_swiftness",
        );
        check(
            "potion",
            "swiftness",
            "gunpowder",
            "minecraft:splash_potion",
            "minecraft:swiftness",
        );
        check(
            "splash_potion",
            "swiftness",
            "dragon_breath",
            "minecraft:lingering_potion",
            "minecraft:swiftness",
        );
        check(
            "potion",
            "luck",
            "gunpowder",
            "minecraft:splash_potion",
            "minecraft:luck",
        );
        assert!(
            brewing
                .find(&potion("splash_potion", "water"), &item("gunpowder"))
                .is_none()
        );
        assert!(
            brewing
                .find(&potion("potion", "water"), &item("dragon_breath"))
                .is_none()
        );
        assert!(
            brewing
                .find(&potion("lingering_potion", "water"), &item("gunpowder"))
                .is_none()
        );
        let reagents = [
            "blaze_powder",
            "breeze_rod",
            "cobweb",
            "dragon_breath",
            "fermented_spider_eye",
            "ghast_tear",
            "glistering_melon_slice",
            "glowstone_dust",
            "golden_carrot",
            "gunpowder",
            "magma_cream",
            "nether_wart",
            "phantom_membrane",
            "pufferfish",
            "rabbit_foot",
            "redstone",
            "slime_block",
            "spider_eye",
            "stone",
            "sugar",
            "turtle_helmet",
        ];
        assert_eq!(brewing.reagents.len(), reagents.len());
        for r in reagents {
            assert!(brewing.is_reagent(&item(r)), "{r}");
        }
        for b in [
            "potion",
            "splash_potion",
            "lingering_potion",
            "glass_bottle",
        ] {
            assert!(brewing.is_bottle(&item(b)), "{b}");
        }
        assert!(!brewing.is_bottle(&item("nether_wart")));
        assert!(!brewing.is_reagent(&item("glass_bottle")));
    }

    #[test]
    fn brewing_stand_brews_with_vanilla_1215_recipes() {
        let items = Items::for_tests(std::collections::HashMap::new());
        let brewing = Brewing::load(Path::new(""), &items, &PackOverlay::NONE);
        let providers = Providers::empty();
        let mut stand = BrewingStand::new();
        stand.fuel = 1;
        stand.items[0] =
            Some(ItemStack::new("minecraft:potion", 1).with_potion("minecraft:swiftness"));
        stand.items[3] = Some(ItemStack::new("minecraft:gunpowder", 1));
        for _ in 0..=400 {
            stand.tick(&brewing, &items, &providers);
        }
        let out = stand.items[0].as_ref().unwrap();
        assert_eq!(
            (&*out.item, out.potion()),
            ("minecraft:splash_potion", Some("minecraft:swiftness"))
        );
        assert!(stand.items[3].is_none());
    }

    #[test]
    fn potion_colours_and_names() {
        // Swiftness: speed colour 3402751 = 0x33EBFF.
        assert_eq!(potion_color(Some("minecraft:swiftness")), 0x33EBFF);
        assert_eq!(potion_color(Some("minecraft:water")), BASE_POTION_COLOR);
        // Turtle master mixes slowness x4 and resistance x3.
        let (s, r) = (9154528u32, 9520880u32);
        let mix = |sh: u32| ((s >> sh & 255) * 4 + (r >> sh & 255) * 3) / 7;
        assert_eq!(
            potion_color(Some("minecraft:turtle_master")),
            mix(16) << 16 | mix(8) << 8 | mix(0)
        );
        assert_eq!(
            potion_name_key("minecraft:splash_potion", Some("minecraft:long_swiftness")),
            "item.minecraft.splash_potion.effect.swiftness"
        );
        assert_eq!(format_duration(9600), "08:00");
        assert_eq!(format_duration(450), "00:22");
        assert_eq!(format_duration(140), "00:07");
        assert_eq!(format_duration(1800), "01:30");
        assert_eq!(format_duration(72000), "01:00:00");
        assert_eq!(format_tick_duration(9600, 40.0), "04:00");
        let t = tooltip(Some("minecraft:strong_poison"), 1.0, &|_| None);
        assert_eq!(t[0].0, "poison II (00:21)");
        assert_eq!(POTIONS.len(), 46);
    }

    #[test]
    fn brewing_stand_brews_after_400_ticks() {
        let mut item_tags = std::collections::HashMap::new();
        item_tags.insert("x".into(), HashSet::new());
        let items = Items::for_tests(item_tags);
        let recipe = BrewingRecipe {
            id: "awkward".into(),
            input: PotionIngredient {
                items: ["minecraft:potion".to_owned()].into_iter().collect(),
                potions: Some(["minecraft:water".to_owned()].into_iter().collect()),
            },
            reagent: PotionIngredient {
                items: ["minecraft:nether_wart".to_owned()].into_iter().collect(),
                potions: None,
            },
            output: ItemStack::new("minecraft:potion", 1).with_potion("minecraft:awkward"),
        };
        let brewing = Brewing {
            reagents: ["minecraft:nether_wart".to_owned()].into_iter().collect(),
            inputs: HashSet::new(),
            recipes: vec![recipe],
        };
        let providers = Providers::empty();
        let mut stand = BrewingStand::new();
        stand.fuel = 1;
        stand.items[0] = Some(ItemStack::new("minecraft:potion", 1).with_potion("minecraft:water"));
        stand.items[2] =
            Some(ItemStack::new("minecraft:potion", 1).with_potion("minecraft:awkward"));
        stand.items[3] = Some(ItemStack::new("minecraft:nether_wart", 2));
        let first = stand.tick(&brewing, &items, &providers);
        assert_eq!(first.bottles, Some([true, false, true]));
        assert_eq!((stand.brew_time, stand.fuel), (400, 0));
        let mut brewed_at = 0;
        for t in 1..=400 {
            if stand.tick(&brewing, &items, &providers).brewed {
                brewed_at = t;
            }
        }
        assert_eq!(brewed_at, 400);
        assert_eq!(
            stand.items[0].as_ref().unwrap().potion(),
            Some("minecraft:awkward")
        );
        // The awkward potion had no recipe and stays.
        assert_eq!(
            stand.items[2].as_ref().unwrap().potion(),
            Some("minecraft:awkward")
        );
        assert_eq!(stand.items[3].as_ref().unwrap().count, 1);
        // No fuel left: nothing more brews.
        stand.tick(&brewing, &items, &providers);
        assert_eq!(stand.brew_time, 0);
    }

    #[test]
    fn a_brewing_stand_is_idle_only_while_its_tick_changes_nothing() {
        let mut stand = BrewingStand::new();
        assert!(!stand.idle());
        stand.last_bottles = Some([false; 3]);
        assert!(stand.idle());
        stand.items[0] = Some(ItemStack::new("minecraft:potion", 1));
        assert!(!stand.idle());
        stand.last_bottles = Some([true, false, false]);
        assert!(stand.idle());
        stand.items[4] = Some(ItemStack::new("minecraft:blaze_powder", 1));
        assert!(!stand.idle());
        stand.fuel = 3;
        assert!(stand.idle());
        stand.items[3] = Some(ItemStack::new("minecraft:nether_wart", 1));
        assert!(!stand.idle());
        stand.items[3] = None;
        stand.brew_time = 5;
        assert!(!stand.idle());
    }

    /// The stand sleeps while `idle`, so its tick must change nothing then: run the real
    /// tick on idle stands and compare, and check a stand with fuel to take wakes.
    #[test]
    fn an_idle_brewing_stand_tick_changes_nothing() {
        let items = Items::for_tests(std::collections::HashMap::new());
        let brewing = Brewing {
            reagents: ["minecraft:nether_wart".to_owned()].into_iter().collect(),
            inputs: HashSet::new(),
            recipes: vec![BrewingRecipe {
                id: "awkward".into(),
                input: PotionIngredient {
                    items: ["minecraft:potion".to_owned()].into_iter().collect(),
                    potions: Some(["minecraft:water".to_owned()].into_iter().collect()),
                },
                reagent: PotionIngredient {
                    items: ["minecraft:nether_wart".to_owned()].into_iter().collect(),
                    potions: None,
                },
                output: ItemStack::new("minecraft:potion", 1).with_potion("minecraft:awkward"),
            }],
        };
        let providers = Providers::empty();
        let water = || Some(ItemStack::new("minecraft:potion", 1).with_potion("minecraft:water"));
        let stand = |bottle: bool, fuel: i32, powder: bool| {
            let mut s = BrewingStand::new();
            s.fuel = fuel;
            if bottle {
                s.items[1] = water();
            }
            if powder {
                s.items[4] = Some(ItemStack::new("minecraft:blaze_powder", 1));
            }
            s.last_bottles = Some([false, bottle, false]);
            s
        };
        for before in [
            stand(false, 0, false),
            stand(true, 0, false),
            stand(true, 5, false),
            stand(true, 5, true),
        ] {
            assert!(before.idle(), "{before:?}");
            let mut after = before.clone();
            assert_eq!(
                after.tick(&brewing, &items, &providers),
                BrewTick::default()
            );
            assert_eq!(format!("{after:?}"), format!("{before:?}"));
        }
        // A brewable ingredient starts the brew: not idle, and the tick changes it.
        let mut brewing_now = stand(true, 5, false);
        brewing_now.items[3] = Some(ItemStack::new("minecraft:nether_wart", 1));
        assert!(!brewing_now.idle());
        brewing_now.tick(&brewing, &items, &providers);
        assert_eq!(brewing_now.brew_time, 400);
    }

    /// #3312: `PotionContents.getPotionDescription` names the effects with
    /// translatable components, so a Russian game reads them from ru_ru.json
    /// (the prepared one; skipped without it), as the tooltip's other lines.
    #[test]
    fn effect_lines_read_the_selected_language() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("assets/minecraft/lang/ru_ru.json").exists() {
            return;
        }
        let ru = crate::lang::Language::load(&[&root], "ru_ru");
        let translate = |key: &str| ru.get(key).map(str::to_owned);
        let lines = tooltip(Some("minecraft:turtle_master"), 0.125, &translate);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].0.starts_with("Замедление IV ("), "{lines:?}");
        assert!(lines[1].0.starts_with("Сопротивление III ("), "{lines:?}");
    }
}
