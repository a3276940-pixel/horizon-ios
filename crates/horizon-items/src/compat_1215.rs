//! What 26.x keeps as default item components and 1.21.5 decides in Java:
//! the dye of a dye item (`DyeItem.getDyeColor`), a composter's chances
//! (`ComposterBlock.COMPOSTABLES`), the brewing stand's fuel
//! (`BrewingStandBlockEntity`), a villager's food (`Villager.FOOD_POINTS`),
//! the heads mobs see through (`LivingEntity.getVisibilityPercent`) and the
//! tools' block transformers (`AxeItem`, `HoeItem`, `ShovelItem`). Each is
//! given as the 26.x component JSON, so the readers of the items' components
//! work on 1.21.5's item report, which lacks them.
use serde_json::{Value, json};
use std::{collections::HashMap, sync::OnceLock};

const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// `ComposterBlock.bootStrap`'s `add(chance, item)` lines, by chance.
const COMPOSTABLES: &[(f32, &[&str])] = &[
    (
        0.3,
        &[
            "jungle_leaves", "oak_leaves", "spruce_leaves", "dark_oak_leaves", "pale_oak_leaves",
            "acacia_leaves", "cherry_leaves", "birch_leaves", "azalea_leaves", "mangrove_leaves",
            "oak_sapling", "spruce_sapling", "birch_sapling", "jungle_sapling", "acacia_sapling",
            "cherry_sapling", "dark_oak_sapling", "pale_oak_sapling", "mangrove_propagule",
            "beetroot_seeds", "dried_kelp", "short_grass", "kelp", "melon_seeds", "pumpkin_seeds",
            "seagrass", "sweet_berries", "glow_berries", "wheat_seeds", "moss_carpet",
            "pale_moss_carpet", "pale_hanging_moss", "pink_petals", "wildflowers", "leaf_litter",
            "small_dripleaf", "hanging_roots", "mangrove_roots", "torchflower_seeds", "pitcher_pod",
            "firefly_bush", "bush", "cactus_flower", "dry_short_grass", "dry_tall_grass",
        ],
    ),
    (
        0.5,
        &[
            "dried_kelp_block", "tall_grass", "flowering_azalea_leaves", "cactus", "sugar_cane",
            "vine", "nether_sprouts", "weeping_vines", "twisting_vines", "melon_slice",
            "glow_lichen",
        ],
    ),
    (
        0.65,
        &[
            "sea_pickle", "lily_pad", "pumpkin", "carved_pumpkin", "melon", "apple", "beetroot",
            "carrot", "cocoa_beans", "potato", "wheat", "brown_mushroom", "red_mushroom",
            "mushroom_stem", "crimson_fungus", "warped_fungus", "nether_wart", "crimson_roots",
            "warped_roots", "shroomlight", "dandelion", "poppy", "blue_orchid", "allium",
            "azure_bluet", "red_tulip", "orange_tulip", "white_tulip", "pink_tulip",
            "oxeye_daisy", "cornflower", "lily_of_the_valley", "wither_rose", "open_eyeblossom",
            "closed_eyeblossom", "fern", "sunflower", "lilac", "rose_bush", "peony", "large_fern",
            "spore_blossom", "azalea", "moss_block", "pale_moss_block", "big_dripleaf",
        ],
    ),
    (
        0.85,
        &[
            "hay_block", "brown_mushroom_block", "red_mushroom_block", "nether_wart_block",
            "warped_wart_block", "flowering_azalea", "bread", "baked_potato", "cookie",
            "torchflower", "pitcher_plant",
        ],
    ),
    (1.0, &["cake", "pumpkin_pie"]),
];

/// `Villager.FOOD_POINTS`.
const VILLAGER_FOOD: [(&str, i64); 4] = [
    ("bread", 4),
    ("potato", 1),
    ("carrot", 1),
    ("beetroot", 1),
];

fn table() -> &'static HashMap<String, Value> {
    static TABLE: OnceLock<HashMap<String, Value>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: HashMap<String, Value> = HashMap::new();
        let mut put = |item: &str, key: &str, value: Value| {
            let slot = table.entry(format!("minecraft:{item}")).or_insert_with(|| json!({}));
            slot[key] = value;
        };
        for color in DYES {
            put(&format!("{color}_dye"), "minecraft:dye", json!(color));
        }
        for (chance, items) in COMPOSTABLES {
            for item in *items {
                // The chance rides in the layers provider: `ComposterBlock.addItem`
                // adds a layer at once to an empty composter, else with this chance.
                put(
                    item,
                    "minecraft:compostable",
                    json!({"layers": {"compost_chance": chance}}),
                );
            }
        }
        for (item, nutrition) in VILLAGER_FOOD {
            put(item, "minecraft:villager_food", json!({"nutrition": nutrition}));
        }
        // `BrewingStandBlockEntity.serverTick`: blaze powder refills 20 uses.
        put(
            "blaze_powder",
            "minecraft:brewing_fuel",
            json!({"uses": 20, "speed_multiplier": 1.0}),
        );
        for (tool, transformer) in [("axe", "axe"), ("hoe", "hoe"), ("shovel", "shovel")] {
            for material in ["wooden", "stone", "copper", "golden", "iron", "diamond", "netherite"] {
                put(
                    &format!("{material}_{tool}"),
                    "minecraft:block_transformer",
                    json!(format!("minecraft:{transformer}")),
                );
            }
        }
        // LivingEntity.getVisibilityPercent: the heads that halve a mob's range.
        for (head, mobs) in [
            ("skeleton_skull", json!("minecraft:skeleton")),
            ("zombie_head", json!("minecraft:zombie")),
            ("creeper_head", json!("minecraft:creeper")),
            ("piglin_head", json!(["minecraft:piglin", "minecraft:piglin_brute"])),
        ] {
            put(
                head,
                "minecraft:mob_visibility",
                json!({"targeting_entity_types": mobs, "visibility": 0.5}),
            );
        }
        table
    })
}

/// The components 26.x's item report would give `item` beyond `components`
/// (an item's 1.21.5 defaults): None when it needs none or has them.
pub fn patch(item: &str, components: &Value) -> Option<Value> {
    let extra = table().get(item)?;
    let mut merged = components.clone();
    let mut added = false;
    for (key, value) in extra.as_object()? {
        if components.get(key).is_none() {
            merged[key] = value.clone();
            added = true;
        }
    }
    added.then_some(merged)
}
