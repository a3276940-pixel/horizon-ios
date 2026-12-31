//! Survival rules of the world generator's feature placement: each block's rule from the class
//! vanilla gives it and the class of its placement check (tools/test_block_survival_parity.py's
//! `bind_definitions` and its tables).

use crate::pyjson::Value;

const CLASS_RULES: &[(&str, &str)] = &[
    ("FireBlock", "Fire"),
    ("CactusBlock", "Cactus"),
    ("DirtPathBlock", "Path"),
    ("MushroomBlock", "Mushroom"),
    ("MultifaceBlock", "Multiface"),
    ("VineBlock", "Vine"),
    ("HangingMossBlock", "HangingMoss"),
    ("SeaPickleBlock", "SeaPickle"),
    ("SnowLayerBlock", "SnowLayer"),
    ("BellBlock", "Bell"),
    ("ShelfMushroomBlock", "FullBehind"),
    ("GrowingPlantBlock", "GrowingPlant"),
    ("MangrovePropaguleBlock", "MangrovePropagule"),
    ("SpeleothemBlock", "Speleothem"),
    ("ScaffoldingBlock", "Scaffolding"),
    ("PistonHeadBlock", "PistonHead"),
    ("ChorusPlantBlock", "ChorusPlant"),
    ("ChorusFlowerBlock", "ChorusFlower"),
    ("PitcherCropBlock", "PitcherCrop"),
    ("BigDripleafBlock", "BigDripleaf"),
    ("BigDripleafStemBlock", "BigDripleafStem"),
    ("FarmBlock", "Farmland"),
    ("CocoaBlock", "Cocoa"),
    ("SugarCaneBlock", "SugarCane"),
    ("SporeBlossomBlock", "SporeBlossom"),
    ("FrogspawnBlock", "Frogspawn"),
    ("SmallDripleafBlock", "SmallDripleaf"),
    ("TallSeagrassBlock", "TallSeagrass"),
    ("DoorBlock", "Door"),
    ("BaseRailBlock", "RigidBelow"),
    ("LeafLitterBlock", "FullBelow"),
    ("WallSignBlock", "SolidBehind"),
    ("GrindstoneBlock", "Always"),
    ("RedstoneWallTorchBlock", "FullBehind"),
    ("BubbleColumnBlock", "BubbleColumn"),
    ("RedStoneWireBlock", "RedstoneWire"),
    ("SoulFireBlock", "TagBelow:minecraft:soul_fire_base_blocks"),
    ("BlockBehaviour", "Always"),
    ("CakeBlock", "SolidBelow"),
    ("CandleCakeBlock", "SolidBelow"),
    ("BannerBlock", "SolidBelow"),
    ("StandingSignBlock", "SolidBelow"),
    ("WallBannerBlock", "SolidBehind"),
    ("CarpetBlock", "NonAirBelow"),
    ("MossyCarpetBlock", "MossCarpet"),
    ("BaseTorchBlock", "CenterBelow"),
    ("CandleBlock", "CenterBelow"),
    ("LanternBlock", "Lantern"),
    ("HangingRootsBlock", "FullAbove"),
    ("LadderBlock", "FullBehind"),
    ("AmethystClusterBlock", "FullBehind"),
    ("TripWireHookBlock", "FullBehind"),
    ("BaseCoralWallFanBlock", "FullBehind"),
    ("WallTorchBlock", "FullBehind"),
    ("BasePressurePlateBlock", "RigidOrCenterBelow"),
    ("DiodeBlock", "RigidBelow"),
    ("BaseCoralPlantTypeBlock", "FullBelow"),
    ("CeilingHangingSignBlock", "CenterAbove"),
    ("FaceAttachedHorizontalDirectionalBlock", "FaceAttached"),
    ("BambooSaplingBlock", "SupportsBamboo"),
    ("BambooStalkBlock", "SupportsBamboo"),
];

const VEGETATION_RULES: &[(&str, &str)] = &[
    ("WaterlilyBlock", "LilyPad"),
    // 1.21.5 `StemBlock`/`AttachedStemBlock.mayPlaceOn`: farmland.
    ("StemBlock", "FarmlandBelow"),
    ("AttachedStemBlock", "FarmlandBelow"),
    ("VegetationBlock", "TagBelow:minecraft:supports_vegetation"),
    ("AzaleaBlock", "TagBelow:minecraft:supports_azalea"),
    (
        "DryVegetationBlock",
        "TagBelow:minecraft:supports_dry_vegetation",
    ),
    (
        "NetherSproutsBlock",
        "TagBelow:minecraft:supports_nether_sprouts",
    ),
    ("NetherWartBlock", "TagBelow:minecraft:supports_nether_wart"),
    ("WitherRoseBlock", "TagBelow:minecraft:supports_wither_rose"),
    // 1.21.5's FungusBlock.mayPlaceOn is #nylium, mycelium, soul soil or VegetationBlock's (#dirt
    // or farmland); RootsBlock's is #nylium, soul soil or VegetationBlock's. The compat tags
    // supports_warped_fungus and supports_warped_roots list exactly these (26.3 names the classes
    // NetherFungusBlock and NetherRootsBlock and reads a support tag per block).
    ("FungusBlock", "TagBelow:minecraft:supports_warped_fungus"),
    ("RootsBlock", "TagBelow:minecraft:supports_warped_roots"),
    ("CactusFlowerBlock", "CactusFlower"),
    ("SeagrassBlock", "Seagrass"),
];

fn lookup(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// `{block: rule}` from the exporter's `{block: class}` and `{block: placement class}`, in the
/// order Python's dict built it. `support_tags` is accepted for the exporter's call shape but
/// 1.21.5 reads no support tags: stems, crops and pitcher crops use farmland directly.
pub fn bind_definitions(
    classes: &Value,
    placement: &Value,
    _support_tags: &Value,
) -> Result<Value, String> {
    let classes = classes
        .as_object()
        .ok_or("survival-classes.json is not an object")?;
    let mut definitions = Value::Object(Vec::new());
    for (name, owner) in classes {
        if let Some(rule) = owner.as_str().and_then(|o| lookup(CLASS_RULES, o)) {
            definitions.insert(name, Value::str(rule));
        }
    }
    for (name, owner) in classes {
        let owner = owner.as_str().unwrap_or("");
        let placed = placement.get(name).and_then(Value::as_str);
        if owner == "CropBlock" && placed == Some("CropBlock") {
            definitions.insert(name, Value::str("Crop"));
        }
        if owner == "DoublePlantBlock" && placed == Some("VegetationBlock") {
            definitions.insert(name, Value::str("DoublePlant"));
        }
        if owner != "VegetationBlock" {
            continue;
        }
        let method = placed.ok_or_else(|| format!("No placement class for {name}"))?;
        if let Some(rule) = lookup(VEGETATION_RULES, method) {
            definitions.insert(name, Value::str(rule));
        }
    }
    Ok(definitions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyjson::loads;

    fn rules(classes: &str, placement: &str) -> Value {
        bind_definitions(
            &loads(classes).unwrap(),
            &loads(placement).unwrap(),
            &loads("{}").unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn plants_bind_by_1215_class_names() {
        let r = rules(
            r#"{"crimson_fungus":"VegetationBlock","warped_roots":"VegetationBlock","pumpkin_stem":"VegetationBlock","attached_melon_stem":"VegetationBlock","wheat":"CropBlock","poppy":"VegetationBlock"}"#,
            r#"{"crimson_fungus":"FungusBlock","warped_roots":"RootsBlock","pumpkin_stem":"StemBlock","attached_melon_stem":"AttachedStemBlock","wheat":"CropBlock","poppy":"VegetationBlock"}"#,
        );
        let get = |k: &str| r.get(k).and_then(Value::as_str).unwrap().to_owned();
        assert_eq!(
            get("crimson_fungus"),
            "TagBelow:minecraft:supports_warped_fungus"
        );
        assert_eq!(
            get("warped_roots"),
            "TagBelow:minecraft:supports_warped_roots"
        );
        assert_eq!(get("pumpkin_stem"), "FarmlandBelow");
        assert_eq!(get("attached_melon_stem"), "FarmlandBelow");
        assert_eq!(get("wheat"), "Crop");
        assert_eq!(get("poppy"), "TagBelow:minecraft:supports_vegetation");
    }

    #[test]
    fn stems_and_crops_ignore_compat_support_tags() {
        let r = bind_definitions(
            &loads(
                r#"{"pumpkin_stem":"VegetationBlock","attached_melon_stem":"VegetationBlock","wheat":"CropBlock","carrots":"CropBlock"}"#,
            )
            .unwrap(),
            &loads(
                r#"{"pumpkin_stem":"StemBlock","attached_melon_stem":"AttachedStemBlock","wheat":"CropBlock","carrots":"CropBlock"}"#,
            )
            .unwrap(),
            &loads(
                r#"{"pumpkin_stem":{"stemSupportBlocks":"minecraft:other_support","fruitSupportBlocks":"minecraft:other_fruit_support"},"attached_melon_stem":{"supportBlocks":"minecraft:other_support"},"wheat":{"supportBlocks":"minecraft:other_crop_support"}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let get = |k: &str| r.get(k).and_then(Value::as_str).unwrap().to_owned();
        assert_eq!(get("pumpkin_stem"), "FarmlandBelow");
        assert_eq!(get("attached_melon_stem"), "FarmlandBelow");
        assert_eq!(get("wheat"), "Crop");
        assert_eq!(get("carrots"), "Crop");
        for k in ["pumpkin_stem", "attached_melon_stem", "wheat", "carrots"] {
            let rule = get(k);
            assert!(
                !rule.contains("TagBelow:"),
                "{k} still reads a support tag: {rule}"
            );
        }
    }

    #[test]
    fn blocks_bind_by_1215_class_names() {
        let r = rules(
            r#"{"farmland":"FarmBlock","dirt_path":"DirtPathBlock","redstone_wire":"RedStoneWireBlock","lily_pad":"VegetationBlock"}"#,
            r#"{"lily_pad":"WaterlilyBlock"}"#,
        );
        let get = |k: &str| r.get(k).and_then(Value::as_str).unwrap().to_owned();
        assert_eq!(get("farmland"), "Farmland");
        assert_eq!(get("dirt_path"), "Path");
        assert_eq!(get("redstone_wire"), "RedstoneWire");
        assert_eq!(get("lily_pad"), "LilyPad");
    }

    #[test]
    fn compat_tags_are_1215s_hard_coded_plant_checks() {
        let tags = loads(include_str!("compat_tags.json")).unwrap();
        let values = |k: &str| -> Vec<String> {
            let raw = tags.get(k).and_then(Value::as_str).unwrap();
            let v = loads(raw).unwrap();
            let Some(Value::Array(a)) = v.get("values") else {
                panic!("no values")
            };
            a.iter().map(|x| x.as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(
            values("minecraft:supports_vegetation"),
            ["#minecraft:substrate_overworld", "minecraft:farmland"]
        );
        assert_eq!(
            values("minecraft:supports_warped_fungus"),
            [
                "#minecraft:supports_vegetation",
                "#minecraft:nylium",
                "minecraft:mycelium",
                "minecraft:soul_soil"
            ]
        );
        assert_eq!(
            values("minecraft:supports_warped_roots"),
            [
                "#minecraft:supports_vegetation",
                "#minecraft:nylium",
                "minecraft:soul_soil"
            ]
        );
    }
}
