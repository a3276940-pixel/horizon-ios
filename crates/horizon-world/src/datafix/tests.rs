use super::*;
use crate::nbt::parse_snbt;

fn snbt(s: &str) -> Tag {
    parse_snbt(s).unwrap().0
}

#[test]
fn current_data_is_left_alone() {
    let mut tag = snbt("{DataVersion: 5023, Status: \"minecraft:full\"}");
    let before = tag.clone();
    update_chunk(&mut tag, "minecraft:overworld", Some("minecraft:noise"));
    assert_eq!(tag, before);
}

#[test]
fn item_stacks_of_1_20_take_components() {
    let mut player = snbt(
        "{DataVersion: 3465, Inventory: [{Slot: 0b, id: \"minecraft:diamond_sword\", Count: 1b, \
         tag: {Damage: 5, display: {Name: '{\"text\":\"Blade\"}'}}}]}",
    );
    update_player(&mut player);
    let stack = &dynamic::stream(player.get("Inventory"))[0];
    assert_eq!(
        dynamic::as_str(stack.get("id")).as_deref(),
        Some("minecraft:diamond_sword")
    );
    assert_eq!(stack.get("count"), Some(&Tag::Int(1)));
    let components = stack.get("components").expect("components");
    assert_eq!(components.get("minecraft:damage"), Some(&Tag::Int(5)));
    assert_eq!(
        components.get("minecraft:custom_name"),
        Some(&Tag::compound([("text", dynamic::string("Blade"))]))
    );
}

#[test]
fn level_data_of_1_20_keeps_1215_fields() {
    let mut level = snbt(
        "{DataVersion: 3465, Difficulty: 3b, DifficultyLocked: 1b, hardcore: 0b, SpawnX: 1, SpawnY: 64, SpawnZ: -3, \
         SpawnAngle: 90.0f, GameRules: {doFireTick: \"false\", keepInventory: \"true\", randomTickSpeed: \"5\"}, \
         enabled_features: [\"minecraft:update_1_21\", \"minecraft:vanilla\"]}",
    );
    update(Ty::Level, &mut level, 3465, CURRENT);
    // 1.21.5 keeps these fields as they were; difficulty_settings/game_rules/
    // spawn are later 26.x fixes.
    assert_eq!(level.get("Difficulty"), Some(&Tag::Byte(3)));
    assert_eq!(level.get("DifficultyLocked"), Some(&Tag::Byte(1)));
    assert_eq!(level.get("hardcore"), Some(&Tag::Byte(0)));
    assert_eq!(level.get("SpawnX"), Some(&Tag::Int(1)));
    assert_eq!(level.get("SpawnY"), Some(&Tag::Int(64)));
    assert_eq!(level.get("SpawnZ"), Some(&Tag::Int(-3)));
    assert_eq!(
        level.get("SpawnAngle"),
        Some(&Tag::Float(90.0f32.to_bits()))
    );
    let rules = level.get("GameRules").expect("game rules");
    assert_eq!(rules.get("keepInventory"), Some(&dynamic::string("true")));
    assert_eq!(rules.get("randomTickSpeed"), Some(&dynamic::string("5")));
    // 3939 removes update_1_21 from the enabled feature flags.
    assert_eq!(
        level.get("removed_features"),
        Some(&Tag::List(vec![dynamic::string("minecraft:update_1_21")]))
    );
    assert_eq!(
        level.get("enabled_features"),
        Some(&Tag::List(vec![dynamic::string("minecraft:vanilla")]))
    );
    assert!(level.get("difficulty_settings").is_none());
    assert!(level.get("game_rules").is_none());
    assert!(level.get("spawn").is_none());
}

#[test]
fn block_states_keep_1215_field_names() {
    let mut chunk = snbt(
        "{DataVersion: 3465, Status: \"minecraft:full\", sections: [{Y: 0b, block_states: \
         {palette: [{Name: \"minecraft:grass\", Properties: {snowy: \"false\"}}, \
                     {Name: \"minecraft:chain\", Properties: {axis: \"y\"}}]}}]}",
    );
    update_chunk(&mut chunk, "minecraft:the_nether", Some("minecraft:noise"));
    let section = &dynamic::stream(chunk.get("sections"))[0];
    let palette = dynamic::stream(section.get("block_states").and_then(|b| b.get("palette")));
    let grass = &palette[0];
    assert_eq!(
        dynamic::as_str(grass.get("Name")).as_deref(),
        Some("minecraft:short_grass")
    );
    assert_eq!(
        grass
            .get("Properties")
            .and_then(|p| dynamic::as_str(p.get("snowy")))
            .as_deref(),
        Some("false")
    );
    assert!(grass.get("id").is_none());
    assert!(grass.get("properties").is_none());
    // 26.x renames chain to iron_chain; 1.21.5 leaves it alone.
    assert_eq!(
        dynamic::as_str(palette[1].get("Name")).as_deref(),
        Some("minecraft:chain")
    );
    assert_eq!(chunk.get("DataVersion"), Some(&Tag::Int(CURRENT)));
}
