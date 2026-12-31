//! Boots the Java mod host for a game folder without the game and drives it like Horizon does: join a world,
//! feed a small 3×3 chunk world snapshot, tick with a snapshot, render HUD frames, open the inventory and
//! scroll over a slot, then probe the facade's block/fluid/height queries, entities, block entities and
//! light/biomes. Prints what the mods drew and sent, the probe results and the timings.
//!
//!   cargo run -p horizon-java-host --example java_host_smoke -- <gameDir>
use horizon_java_host::wire::{
    self, DrawOp, JavaBakedModel, JavaBlockModels, JavaCreativeItem, JavaCreativeTab,
    JavaMerchantOffer, JavaModelChoice, JavaModelChoiceGroup, JavaModelQuad, JavaPlayerInfo,
    JavaRecipe, JavaStateModel, OutboxOp, Snapshot, Stack, WorldBiomeSection, WorldBlock,
    WorldBlockEntity, WorldBlockEntityData, WorldContainer, WorldContainerSlot, WorldDrawOp,
    WorldEffect, WorldEntity, WorldEntityType, WorldEquipment, WorldFluid, WorldItemStack,
    WorldLightSection, WorldSection, WorldSign, WorldSignSide, WorldSnapshot, WorldUv,
};
use std::time::{Duration, Instant};

/// Big-endian NBT string (u16 byte length + UTF-8).
fn nbt_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn nbt_named_str(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(0x08);
    nbt_str(out, name);
    nbt_str(out, value);
}

fn nbt_named_int(out: &mut Vec<u8>, name: &str, value: i32) {
    out.push(0x03);
    nbt_str(out, name);
    out.extend_from_slice(&value.to_be_bytes());
}

/// Network NBT for `{id:"minecraft:diamond_sword", count:1, components:{"minecraft:custom_name":"Blade"}}`.
fn network_nbt_item_blade() -> Vec<u8> {
    let mut out = vec![0x0A]; // root compound, no root name
    nbt_named_str(&mut out, "id", "minecraft:diamond_sword");
    nbt_named_int(&mut out, "count", 1);
    out.push(0x0A);
    nbt_str(&mut out, "components");
    nbt_named_str(&mut out, "minecraft:custom_name", "Blade");
    out.push(0x00); // end components
    out.push(0x00); // end root
    out
}

/// Network NBT for a Mod block entity: `{Foo:"bar", Count:7}`.
fn network_nbt_widget() -> Vec<u8> {
    let mut out = vec![0x0A];
    nbt_named_str(&mut out, "Foo", "bar");
    nbt_named_int(&mut out, "Count", 7);
    out.push(0x00);
    out
}

/// Network NBT for the chest's raw wrapper payload: `{Note:"raw"}`.
fn network_nbt_chest_note() -> Vec<u8> {
    let mut out = vec![0x0A];
    nbt_named_str(&mut out, "Note", "raw");
    out.push(0x00);
    out
}

/// Network NBT for the carried snapshot stack: `{id:"minecraft:diamond_sword", count:1,
/// components:{"minecraft:custom_name":"Carried", "minecraft:damage":12}}`.
fn network_nbt_item_carried() -> Vec<u8> {
    let mut out = vec![0x0A]; // root compound, no root name
    nbt_named_str(&mut out, "id", "minecraft:diamond_sword");
    nbt_named_int(&mut out, "count", 1);
    out.push(0x0A);
    nbt_str(&mut out, "components");
    nbt_named_str(&mut out, "minecraft:custom_name", "Carried");
    nbt_named_int(&mut out, "minecraft:damage", 12);
    out.push(0x00); // end components
    out.push(0x00); // end root
    out
}

/// Network NBT for the decorated pot: sherds (three brick sides and a skull front), a
/// `minecraft:diamond_sword` named "PotItem" and an unknown key kept through a save.
fn network_nbt_decorated_pot() -> Vec<u8> {
    let mut out = vec![0x0A]; // root compound, no root name
    out.push(0x0A);
    nbt_str(&mut out, "sherds");
    nbt_named_str(&mut out, "back", "minecraft:brick");
    nbt_named_str(&mut out, "left", "minecraft:brick");
    nbt_named_str(&mut out, "right", "minecraft:brick");
    nbt_named_str(&mut out, "front", "minecraft:skull_pottery_sherd");
    out.push(0x00); // end sherds
    out.push(0x0A);
    nbt_str(&mut out, "item");
    nbt_named_str(&mut out, "id", "minecraft:diamond_sword");
    nbt_named_int(&mut out, "count", 1);
    out.push(0x0A);
    nbt_str(&mut out, "components");
    nbt_named_str(&mut out, "minecraft:custom_name", "PotItem");
    out.push(0x00); // end components
    out.push(0x00); // end item
    nbt_named_str(&mut out, "UnknownPotKey", "keep");
    out.push(0x00); // end root
    out
}

/// Six outward quads of the unit cube, one per Direction ordinal (0 down, 1 up, 2 north,
/// 3 south, 4 west, 5 east), with cull and facing set to that direction.
fn cube_quads(sprites: [&str; 6], tint: i8) -> Vec<JavaModelQuad> {
    const POSITIONS: [[[f32; 3]; 4]; 6] = [
        [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
        ], // down
        [
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
        ], // up
        [
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
        ], // north
        [
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 1.0],
        ], // south
        [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0],
        ], // west
        [
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
        ], // east
    ];
    const UV: [[f32; 2]; 4] = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    (0..6)
        .map(|dir| JavaModelQuad {
            sprite: sprites[dir].to_owned(),
            tint_index: tint,
            cull: dir as i8,
            facing: dir as i8,
            shade: true,
            ambient_occlusion: true,
            block_light: 0,
            sky_light: 0,
            color: 0,
            positions: POSITIONS[dir],
            uv: UV,
        })
        .collect()
}

fn stone_model() -> JavaBakedModel {
    JavaBakedModel {
        ambient_occlusion: true,
        quads: cube_quads(
            [
                "minecraft:block/stone",
                "minecraft:block/stone",
                "minecraft:block/stone",
                "minecraft:block/stone",
                "minecraft:block/stone",
                "minecraft:block/stone",
            ],
            -1,
        ),
    }
}

fn log_model() -> JavaBakedModel {
    // UP/NORTH/SOUTH/DOWN use the bark sprite; WEST/EAST are the log ends.
    let log = "minecraft:block/oak_log";
    let top = "minecraft:block/oak_log_top";
    JavaBakedModel {
        ambient_occlusion: true,
        quads: cube_quads([log, log, log, log, top, top], -1),
    }
}

/// A one-quad model (the cube's down face) on `sprite`, for the weighted/multipart states.
fn single_quad_model(sprite: &str) -> JavaBakedModel {
    let mut quads = cube_quads([sprite; 6], -1);
    quads.truncate(1);
    JavaBakedModel {
        ambient_occlusion: true,
        quads,
    }
}

/// The fed block models and state choices: a deterministic stone, a deterministic
/// `oak_log[axis=x]`, a weighted `grass_block` and a multipart `oak_fence`.
fn fixture_models() -> JavaBlockModels {
    let mut log_quad = single_quad_model("minecraft:block/oak_log");
    if let Some(q) = log_quad.quads.first_mut() {
        q.color = 0x80FF_0000u32 as i32;
    }
    JavaBlockModels {
        models: vec![
            stone_model(),
            log_model(),
            single_quad_model("minecraft:block/stone"),
            log_quad,
        ],
        states: vec![
            JavaStateModel {
                key: "minecraft:stone".into(),
                choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Single { model: 0 }),
            },
            JavaStateModel {
                key: wire::block_model_key("minecraft:oak_log", &[("axis".into(), "x".into())]),
                choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Single { model: 1 }),
            },
            JavaStateModel {
                key: "minecraft:grass_block".into(),
                choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Weighted {
                    total: 2,
                    entries: vec![(1, 2), (1, 3)],
                }),
            },
            JavaStateModel {
                key: "minecraft:oak_fence".into(),
                choice: JavaModelChoiceGroup::Multipart(vec![
                    JavaModelChoice::Single { model: 0 },
                    JavaModelChoice::Weighted {
                        total: 2,
                        entries: vec![(1, 1), (1, 2)],
                    },
                ]),
            },
        ],
    }
}

/// A Carpet `Message` as a text component JSON tree (`{"text":"","extra":[...]}`), keeping each
/// piece's text and style flags so MiniHUD's `Component.getString()` sees the plain footer text.
fn message_json(message: &horizon_server_mods::messenger::Message) -> String {
    let mut extra = Vec::new();
    for piece in &message.0 {
        let mut obj = serde_json::Map::new();
        obj.insert("text".into(), serde_json::Value::String(piece.text.clone()));
        if let Some(color) = piece.style.color {
            obj.insert(
                "color".into(),
                serde_json::Value::String(format!("#{color:06X}")),
            );
        }
        if piece.style.bold {
            obj.insert("bold".into(), true.into());
        }
        if piece.style.italic {
            obj.insert("italic".into(), true.into());
        }
        if piece.style.underlined {
            obj.insert("underlined".into(), true.into());
        }
        if piece.style.strikethrough {
            obj.insert("strikethrough".into(), true.into());
        }
        if piece.style.obfuscated {
            obj.insert("obfuscated".into(), true.into());
        }
        extra.push(serde_json::Value::Object(obj));
    }
    serde_json::json!({"text": "", "extra": extra}).to_string()
}

/// A small world around the smoke player: only the centre chunk is loaded (stone, water and an oak
/// log in one section, uniform air/plains elsewhere), with known sky/block light values and one
/// desert biome quart cell, plus a player, a pig, a zombie and a second spectator player entity.
fn smoke_world() -> WorldSnapshot {
    use wire::world::*;
    // Player at (100.5, 64, -200.25) is in chunk (6, -13); the region is chunks (5..=7, -14..=-12).
    let origin_x = 5 * 16;
    let origin_z = -14 * 16;
    let mut sections = vec![WorldSection::Uniform(0); 9 * 24];
    let mut light_sections = vec![WorldLightSection::Uniform(0); 9 * 24];
    let mut biome_sections = vec![WorldBiomeSection::Uniform(1); 9 * 24];
    let mut cells = vec![0u16; SECTION_CELLS];
    // Section (cx=1, cz=1, sy=8) covers x 96..111, y 64..79, z -208..-193.
    let cell = |x: i32, y: i32, z: i32| -> usize {
        let lx = (x - (origin_x + 16)) as usize;
        let ly = (y - 64) as usize;
        let lz = (z - (origin_z + 16)) as usize;
        (ly << 8) | (lz << 4) | lx
    };
    cells[cell(104, 70, -208)] = 1; // stone
    cells[cell(105, 70, -208)] = 2; // water
    cells[cell(104, 70, -207)] = 3; // oak_log[axis=x]
    cells[cell(106, 70, -208)] = 4; // chest (block entity)
    cells[cell(106, 70, -207)] = 5; // oak_sign[rotation=0] (block entity)
    cells[cell(107, 70, -207)] = 6; // decorated_pot (block entity)
    // Section index for centre chunk (cx=1, cz=1), sy=8: ((cz*3 + cx)*24 + sy) = 4*24 + 8.
    sections[4 * 24 + 8] = WorldSection::Cells(cells);
    let mut light_cells = vec![0xF0u8; SECTION_CELLS];
    light_cells[cell(104, 70, -208)] = 0xE0; // sky 14, block 0 (stone)
    light_cells[cell(105, 70, -208)] = 0xC3; // sky 12, block 3 (water)
    light_cells[cell(104, 70, -207)] = 0xD0; // sky 13, block 0 (oak log)
    light_sections[4 * 24 + 8] = WorldLightSection::Cells(light_cells);
    // Biome palette: 0 = empty placeholder, 1 = plains, 2 = desert. The quart cell around
    // (104, 70, -208) is desert; the rest of the loaded section stays plains.
    let mut biome_cells = vec![1u16; BIOME_SECTION_CELLS];
    let qx = ((104 - (origin_x + 16)) & 15) >> 2;
    let qy = ((70 - 64) & 15) >> 2;
    let qz = ((-208 - (origin_z + 16)) & 15) >> 2;
    biome_cells[((qy << 4) | (qz << 2) | qx) as usize] = 2;
    biome_sections[4 * 24 + 8] = WorldBiomeSection::Cells(biome_cells);
    let solid =
        F_SOLID_RENDER | F_CAN_OCCLUDE | F_FULL_COLLISION | F_LEGACY_SOLID | F_SHAPE_OCCLUSION;
    WorldSnapshot {
        sequence: 1,
        origin_x,
        origin_z,
        size_x: 48,
        size_z: 48,
        min_y: -64,
        height: 384,
        logical_height: 384,
        ambient_light: 0.0,
        has_skylight: true,
        has_ceiling: false,
        chunk_mask: 1 << 4,
        palette: vec![
            WorldBlock {
                id: "minecraft:air".into(),
                properties: vec![],
                fluid: None,
                flags: F_AIR | F_SKYLIGHT_DOWN,
                light_emission: 0,
                light_block: 0,
                render_shape: 0,
                outline: vec![],
            },
            WorldBlock {
                id: "minecraft:stone".into(),
                properties: vec![],
                fluid: None,
                flags: solid,
                light_emission: 0,
                light_block: 15,
                render_shape: 0,
                outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
            },
            WorldBlock {
                id: "minecraft:water".into(),
                properties: vec![("level".into(), "0".into())],
                fluid: Some(WorldFluid {
                    id: "minecraft:water".into(),
                    amount: 8,
                    source: true,
                    falling: false,
                }),
                flags: 0,
                light_emission: 0,
                light_block: 1,
                render_shape: 0,
                outline: vec![],
            },
            WorldBlock {
                id: "minecraft:oak_log".into(),
                properties: vec![("axis".into(), "x".into())],
                fluid: None,
                flags: solid,
                light_emission: 0,
                light_block: 15,
                render_shape: 0,
                outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
            },
            WorldBlock {
                id: "minecraft:chest".into(),
                properties: vec![],
                fluid: None,
                flags: solid | F_BLOCK_ENTITY,
                light_emission: 0,
                light_block: 15,
                render_shape: 0,
                outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
            },
            WorldBlock {
                id: "minecraft:oak_sign".into(),
                properties: vec![("rotation".into(), "0".into())],
                fluid: None,
                flags: F_BLOCK_ENTITY,
                light_emission: 0,
                light_block: 0,
                render_shape: 0,
                outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
            },
            WorldBlock {
                id: "minecraft:decorated_pot".into(),
                properties: vec![],
                fluid: None,
                flags: F_BLOCK_ENTITY,
                light_emission: 0,
                light_block: 0,
                render_shape: 0,
                outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
            },
        ],
        sections,
        light_sections,
        biome_palette: vec![
            "".into(),
            "minecraft:plains".into(),
            "minecraft:desert".into(),
        ],
        biome_sections,
        surface_heights: vec![71; 48 * 48],
        motion_heights: vec![71; 48 * 48],
        entity_types: vec![
            WorldEntityType {
                id: "minecraft:player".into(),
                width: 0.6,
                height: 1.8,
                eye_height: 1.62,
                category: 7,
                flags: 0,
            },
            WorldEntityType {
                id: "minecraft:pig".into(),
                width: 0.9,
                height: 0.9,
                eye_height: 0.765,
                category: 1,
                flags: 0,
            },
            WorldEntityType {
                id: "minecraft:zombie".into(),
                width: 0.6,
                height: 1.95,
                eye_height: 1.74,
                category: 0,
                flags: 0,
            },
        ],
        entities: vec![
            WorldEntity {
                id: 1,
                kind: "minecraft:player".into(),
                position: [100.5, 64.0, -200.25],
                bounds: [100.2, 64.0, -200.55, 100.8, 65.8, -199.95],
                width: 0.6,
                height: 1.8,
                eye_height: 1.62,
                yaw: 0.0,
                pitch: 0.0,
                body_yaw: 0.0,
                head_yaw: 0.0,
                health: 20.0,
                max_health: 20.0,
                uuid: Some(0x8667_ba71_b85a_4004_af54_457a_9734_eed7),
                flags: wire::world::ENT_PLAYER
                    | wire::world::ENT_LIVING
                    | wire::world::ENT_SELF
                    | wire::world::ENT_ALIVE
                    | wire::world::ENT_HAS_UUID,
                name: "Tester".into(),
                name_json: r#"{"text":"Tester","color":"gold"}"#.into(),
                velocity: [0.1, 0.0, -0.2],
                pose: 0,
                absorption: 4.0,
                vehicle: -1,
                passengers: vec![],
                effects: vec![WorldEffect {
                    id: "minecraft:speed".into(),
                    amplifier: 1,
                    duration: 200,
                    flags: EFFECT_AMBIENT | EFFECT_VISIBLE | EFFECT_SHOW_ICON,
                }],
                equipment: Default::default(),
                variant: 0,
                variant2: 0,
                variant3: 0,
                color: 0,
                size: 0,
                variant_id: String::new(),
                owner: None,
                leash_holder: -1,
                leash_pos: None,
                entity_flags: 0,
                villager_xp: 0,
            },
            WorldEntity {
                id: 1001,
                kind: "minecraft:pig".into(),
                position: [103.5, 64.0, -199.5],
                bounds: [103.05, 64.0, -199.95, 103.95, 64.9, -199.05],
                width: 0.9,
                height: 0.9,
                eye_height: 0.765,
                yaw: 90.0,
                pitch: 0.0,
                body_yaw: 90.0,
                head_yaw: 60.0,
                health: 10.0,
                max_health: 10.0,
                uuid: Some(0x1111_1111_2222_3333_4444_5555_5555_5555),
                flags: wire::world::ENT_LIVING
                    | wire::world::ENT_ALIVE
                    | wire::world::ENT_ON_GROUND
                    | wire::world::ENT_HAS_UUID,
                name: "".into(),
                name_json: String::new(),
                velocity: [0.2, 0.0, 0.0],
                pose: 0,
                absorption: 2.5,
                vehicle: -1,
                passengers: vec![1002],
                effects: vec![WorldEffect {
                    id: "minecraft:glowing".into(),
                    amplifier: 0,
                    duration: 100,
                    flags: EFFECT_VISIBLE | EFFECT_SHOW_ICON,
                }],
                equipment: WorldEquipment {
                    mainhand: Some(WorldItemStack {
                        item: "minecraft:stick".into(),
                        count: 1,
                        damage: 0,
                        ..Default::default()
                    }),
                    offhand: Some(WorldItemStack {
                        item: "minecraft:dirt".into(),
                        count: 2,
                        damage: 0,
                        ..Default::default()
                    }),
                    head: Some(WorldItemStack {
                        item: "minecraft:diamond_sword".into(),
                        count: 1,
                        damage: 7,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                variant: 2,
                variant2: 0,
                variant3: 0,
                color: 0,
                size: 3,
                variant_id: "minecraft:cold".into(),
                owner: Some(0x8667_ba71_b85a_4004_af54_457a_9734_eed7),
                leash_holder: 1,
                leash_pos: None,
                entity_flags: 1 | 2,
                villager_xp: 0,
            },
            WorldEntity {
                id: 1002,
                kind: "minecraft:zombie".into(),
                position: [150.5, 64.0, -200.25],
                bounds: [150.2, 64.0, -200.55, 150.8, 65.95, -199.95],
                width: 0.6,
                height: 1.95,
                eye_height: 1.74,
                yaw: 0.0,
                pitch: 0.0,
                body_yaw: 0.0,
                head_yaw: 0.0,
                health: 20.0,
                max_health: 20.0,
                uuid: None,
                flags: wire::world::ENT_LIVING | wire::world::ENT_ALIVE,
                name: "".into(),
                name_json: String::new(),
                velocity: [0.0; 3],
                pose: 0,
                absorption: 0.0,
                vehicle: 1001,
                passengers: vec![],
                effects: vec![],
                equipment: Default::default(),
                variant: 0,
                variant2: 0,
                variant3: 0,
                color: 0,
                size: 0,
                variant_id: String::new(),
                owner: None,
                leash_holder: -1,
                leash_pos: Some([150, 64, -200]),
                entity_flags: 0,
                villager_xp: 0,
            },
            WorldEntity {
                id: 1003,
                kind: "minecraft:player".into(),
                position: [104.5, 64.0, -200.25],
                bounds: [104.2, 64.0, -200.55, 104.8, 65.8, -199.95],
                width: 0.6,
                height: 1.8,
                eye_height: 1.62,
                yaw: 0.0,
                pitch: 0.0,
                body_yaw: 0.0,
                head_yaw: 0.0,
                health: 20.0,
                max_health: 20.0,
                uuid: Some(0x2222_2222_3333_4444_5555_6666_6666_6666),
                flags: wire::world::ENT_PLAYER
                    | wire::world::ENT_LIVING
                    | wire::world::ENT_SPECTATOR
                    | wire::world::ENT_ALIVE
                    | wire::world::ENT_HAS_UUID,
                name: "Spec".into(),
                name_json: r#"{"text":"Spec","color":"gray","italic":true}"#.into(),
                velocity: [0.0; 3],
                pose: 2,
                absorption: 1.5,
                vehicle: -1,
                passengers: vec![],
                effects: vec![WorldEffect {
                    id: "minecraft:night_vision".into(),
                    amplifier: 0,
                    duration: 300,
                    flags: EFFECT_VISIBLE | EFFECT_SHOW_ICON,
                }],
                equipment: Default::default(),
                variant: 0,
                variant2: 0,
                variant3: 0,
                color: 0,
                size: 0,
                variant_id: String::new(),
                owner: None,
                leash_holder: -1,
                leash_pos: None,
                entity_flags: 0,
                villager_xp: 0,
            },
        ],
        block_entity_types: vec![
            "minecraft:chest".into(),
            "minecraft:sign".into(),
            "mymod:widget".into(),
            "minecraft:decorated_pot".into(),
        ],
        block_entities: vec![
            WorldBlockEntity {
                pos: [106, 70, -208],
                kind: "minecraft:chest".into(),
                data: WorldBlockEntityData::RawNbtWithPayload {
                    raw: network_nbt_chest_note(),
                    inner: Box::new(WorldBlockEntityData::Container(WorldContainer {
                        size: 27,
                        items: vec![
                            WorldContainerSlot {
                                slot: 0,
                                stack: WorldItemStack {
                                    item: "minecraft:cobblestone".into(),
                                    count: 12,
                                    ..Default::default()
                                },
                            },
                            WorldContainerSlot {
                                slot: 4,
                                stack: WorldItemStack {
                                    item: "minecraft:dirt".into(),
                                    count: 3,
                                    ..Default::default()
                                },
                            },
                            WorldContainerSlot {
                                slot: 5,
                                stack: WorldItemStack {
                                    item: "minecraft:diamond_sword".into(),
                                    count: 1,
                                    components: 0,
                                    damage: 7,
                                    max_damage: 250,
                                    nbt: Some(network_nbt_item_blade()),
                                },
                            },
                        ],
                    })),
                },
            },
            WorldBlockEntity {
                pos: [106, 70, -207],
                kind: "minecraft:sign".into(),
                data: WorldBlockEntityData::Sign(WorldSign {
                    waxed: true,
                    front: WorldSignSide {
                        lines: ["Hello".into(), "World".into(), String::new(), String::new()],
                        color: 14,
                        glowing: true,
                    },
                    back: WorldSignSide {
                        lines: ["Back".into(), String::new(), String::new(), String::new()],
                        color: 1,
                        glowing: false,
                    },
                }),
            },
            WorldBlockEntity {
                pos: [107, 70, -208],
                kind: "mymod:widget".into(),
                data: WorldBlockEntityData::RawNbt(network_nbt_widget()),
            },
            WorldBlockEntity {
                pos: [107, 70, -207],
                kind: "minecraft:decorated_pot".into(),
                data: WorldBlockEntityData::RawNbt(network_nbt_decorated_pot()),
            },
        ],
    }
}

fn main() {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: java_host_smoke <gameDir>"),
    );
    let mut cfg = match horizon_java_host::discover(&dir) {
        None => return println!("no javamods/ in {}: the host stays off", dir.display()),
        Some(Err(e)) => return println!("{e}"),
        Some(Ok(c)) => c,
    };
    // The smoke test's tiny item list, available to mod initializers just like Horizon's full one.
    cfg.initial_items = vec![
        ("minecraft:cobblestone".into(), 64),
        ("minecraft:dirt".into(), 64),
        ("minecraft:stick".into(), 64),
        ("minecraft:diamond_sword".into(), 1),
    ];
    println!("JDK {}", cfg.jdk.display());
    let mut booting = horizon_java_host::start(cfg);
    let mut host = loop {
        if let Some(r) = booting.poll() {
            break r.expect("boot");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    println!("booted in {:?}", host.boot_time);
    host.attach().expect("attach");
    host.set_items(
        &[
            "minecraft:cobblestone",
            "minecraft:dirt",
            "minecraft:stick",
            "minecraft:diamond_sword",
        ],
        &[64, 64, 64, 1],
    )
    .unwrap();
    host.set_font(&[6.0; 256]).unwrap();
    // A couple of shared-atlas sprites, as the game sends: u0, v0, u1, v1, pixel width, pixel height.
    host.set_sprites(
        &[
            "block/stone",
            "block/oak_log",
            "horizon/white",
            "block/oak_log_top",
        ],
        &[
            0.0, 0.0, 0.25, 0.25, 16.0, 16.0, 0.25, 0.0, 0.5, 0.25, 16.0, 16.0, 0.5, 0.0, 0.5, 0.0,
            4.0, 4.0, 0.5, 0.25, 0.75, 0.5, 16.0, 16.0,
        ],
    )
    .unwrap();
    host.join_world(
        "minecraft:overworld",
        "Tester",
        "8667ba71-b85a-4004-af54-457a9734eed7",
    )
    .unwrap();
    // Data feeds: baked block models for stone, oak_log[axis=x], a weighted grass_block and a
    // multipart oak_fence, biome colours (grass, foliage, dry foliage, water, sky, fog, water fog
    // per biome; zeros leave the facade environment defaults) and climate and one shaped recipe.
    host.set_block_models(&wire::encode_block_models(&fixture_models()))
        .unwrap();
    host.set_biome_colors(
        &["minecraft:plains", "minecraft:desert"],
        &[
            0x79C05A, 0x59AE30, 0x6A7039, 0x445566, 0, 0, 0, // plains
            0xBFB755, 0xBDB25F, 0x6A7039, 0x112233, 0, 0, 0, // desert
        ],
    )
    .unwrap();
    host.set_biome_climate(
        &["minecraft:plains", "minecraft:desert"],
        &[0, 0],
        &[0.8, 2.0],
        &[0.4, 0.0],
    )
    .unwrap();
    host.set_recipes(&wire::encode_recipes(&[JavaRecipe {
        id: 7,
        kind: 0,
        width: 1,
        height: 1,
        category: 3,
        group: 0,
        cells: vec![vec!["minecraft:cobblestone".into()]],
        result: "minecraft:dirt".into(),
        result_count: 2,
        requirements: vec![vec!["minecraft:cobblestone".into()]],
    }]))
    .unwrap();
    // The player list, the recipe book's initial open/filter settings and, later, a ghost
    // recipe for the crafting screen.
    host.set_player_list(&wire::encode_player_list(&[
        JavaPlayerInfo {
            uuid: 0x8667_ba71_b85a_4004_af54_457a_9734_eed7,
            name: "Tester".into(),
            display_name_json: r#"{"text":"Tester","color":"gold"}"#.into(),
            game_mode: 0,
            latency: 42,
            listed: true,
            list_order: 0,
            show_hat: true,
        },
        JavaPlayerInfo {
            uuid: 0x2222_2222_3333_4444_5555_6666_6666_6666,
            name: "Spec".into(),
            display_name_json: r#"{"text":"Spec","color":"gray","italic":true}"#.into(),
            game_mode: 3,
            latency: 17,
            listed: true,
            list_order: 0,
            show_hat: false,
        },
    ]))
    .unwrap();
    host.set_recipe_book_settings(&wire::encode_recipe_book_settings(&[
        (true, false),
        (false, false),
        (false, false),
        (false, false),
    ]))
    .unwrap();
    host.tab_list("Header", "TPS: 20.0 MSPT: 1.0\nMobcaps: 0, 0, 0")
        .unwrap();
    host.tab_list_json(
        r#"{"text":"Header"}"#,
        r#"{"translate":"multiplayer.player.joined","with":[{"text":"Steve"}]}"#,
    )
    .unwrap();
    host.system_chat("Test", false).unwrap();
    host.system_chat_json(
        r#"{"translate":"multiplayer.player.joined","with":[{"text":"Steve"}]}"#,
        false,
    )
    .unwrap();
    let mut slots = vec![Stack::EMPTY; 41];
    slots[0] = Stack {
        item: 0,
        count: 10,
        ..Stack::EMPTY
    };
    slots[9] = Stack {
        item: 0,
        count: 64,
        ..Stack::EMPTY
    };
    slots[10] = Stack {
        item: 3,
        count: 1,
        max_stack: 1,
        components: 0,
        damage: 50,
        max_damage: 250,
    };
    let mut s = Snapshot {
        pos: [100.5, 64.0, -200.25],
        old: [100.5, 64.0, -200.25],
        velocity: [0.1, 0.0, -0.2],
        slots,
        carried: Stack {
            item: 3,
            count: 1,
            max_stack: 1,
            components: 0,
            damage: 0,
            max_damage: 250,
        },
        stack_nbt: vec![(0, network_nbt_item_carried()), (11, network_nbt_item_blade())],
        cooldown_tick: 100,
        cooldowns: vec![wire::Cooldown {
            group: "minecraft:diamond_sword".into(),
            start: 80,
            end: 120,
        }],
        ..Default::default()
    };
    assert!(host.write_world(&smoke_world()));
    for i in 0..400 {
        s.old = s.pos;
        s.pos[0] += 0.2;
        s.game_time += 1;
        assert!(host.write_snapshot(&s));
        host.tick().unwrap();
        if i == 20 && std::env::var_os("HORIZON_SMOKE_OPEN_GUI").is_some() {
            // MaLiLib's default open-config hotkey is A + C.
            println!("key A+C consumed={}", host.key(65, 0, 1, 0).unwrap());
            println!("key C consumed={}", host.key(67, 0, 1, 0).unwrap());
            host.key(67, 0, 0, 0).unwrap();
            host.key(65, 0, 0, 0).unwrap();
        }
        let ops = wire::draw_ops(
            host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
                .unwrap(),
        )
        .unwrap();
        if i == 399 {
            println!("{} draw ops", ops.len());
            for op in &ops {
                match op {
                    DrawOp::Text { text, x, y, .. } => println!("  text {text} @ {x},{y}"),
                    DrawOp::Fill { x1, y1, x2, y2, .. } => {
                        println!("  fill {x1},{y1}..{x2},{y2}")
                    }
                    other => println!("  {other:?}"),
                }
            }
        }
        if i % 20 == 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let (tm, tp) = horizon_java_host::Timings::summary(&host.timings.tick);
    let (fm, fp) = horizon_java_host::Timings::summary(&host.timings.frame);
    println!("tick median {tm:.1} us p99 {tp:.1} us; frame median {fm:.1} us p99 {fp:.1} us");
    // One world-space frame: run the mods' world render hooks (Bridge.renderWorld, MaLiLib/Litematica)
    // and decode WorldDrawList. Before miss_report() so any misses from this path are included.
    {
        let buf = host
            .render_world(
                1.0,
                100.5,
                64.0,
                -200.25,
                0.0,
                0.0,
                70.0,
                [1708, 960],
                768.0,
            )
            .expect("world render");
        let bytes = buf.len();
        let ops = wire::world_draw_ops(buf).expect("world draw list");
        println!(
            "world render: {bytes} bytes, {} ops{}",
            ops.len(),
            if ops.is_empty() { " (empty)" } else { "" }
        );
        let mut offset = 4usize;
        let mut total_vertices = 0usize;
        for op in &ops {
            match op {
                WorldDrawOp::Mesh {
                    pipeline,
                    topology,
                    line_width,
                    uv,
                    vertices,
                } => {
                    let (uv_desc, uv_bytes) = match uv {
                        WorldUv::None => ("none".to_string(), 0usize),
                        WorldUv::Atlas => ("atlas".to_string(), 3),
                        WorldUv::Sprite(tex) => (format!("sprite:{tex}"), 3 + tex.len()),
                    };
                    println!(
                        "  op @{offset}: pipeline={pipeline} topology={topology:?} line_width={line_width} uv={uv_desc} vertices={}",
                        vertices.len()
                    );
                    total_vertices += vertices.len();
                    offset += 12 + uv_bytes + pipeline.len() + 24 * vertices.len();
                }
                WorldDrawOp::Text {
                    text,
                    pos,
                    unit,
                    argb,
                    flags,
                } => {
                    println!(
                        "  op @{offset}: text={text:?} pos={pos:?} unit={unit} argb=0x{argb:08X} flags=0x{flags:02X}"
                    );
                    total_vertices += text.chars().count() * 6;
                    offset += 24 + text.len();
                }
                WorldDrawOp::TextStyled {
                    pos,
                    unit,
                    argb,
                    bg_argb,
                    flags,
                    runs,
                } => {
                    let text: String = runs.iter().map(|run| run.text).collect();
                    println!(
                        "  op @{offset}: styled text={text:?} runs={} pos={pos:?} unit={unit} argb=0x{argb:08X} bg=0x{bg_argb:08X} flags=0x{flags:02X}",
                        runs.len()
                    );
                    total_vertices += text.chars().count() * 6;
                    offset += 28 + runs.iter().map(|run| 11 + run.text.len()).sum::<usize>();
                }
            }
        }
        if !ops.is_empty() {
            println!("  total vertices={total_vertices}, wire bytes={offset}");
        }
    }
    let got = host.probe_render_view().unwrap();
    println!("render view probe: {got}");
    assert_eq!(got, "fov=70.00 far=768.00 w=1708 h=960 aspect=1.7792");
    let got = host.probe_draw_ops().unwrap();
    println!("draw ops probe: {got}");
    assert!(got.starts_with("ok=true"), "draw ops probe failed: {got}");
    let got = host.probe_block_model_variants().unwrap();
    println!("block model variants probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "block model variants probe failed: {got}"
    );
    let got = host.probe_biome_modifiers().unwrap();
    println!("biome modifiers probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "biome modifiers probe failed: {got}"
    );
    let got = host.probe_advanced_components().unwrap();
    println!("advanced components probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "advanced components probe failed: {got}"
    );
    let got = host.probe_player_list().unwrap();
    println!("player list probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "player list probe failed: {got}"
    );
    let got = host.probe_styled_hud().unwrap();
    println!("styled hud probe: {got}");
    assert!(got.starts_with("ok=true"), "styled hud probe failed: {got}");
    let got = host.probe_chat_history().unwrap();
    println!("chat history probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "chat history probe failed: {got}"
    );
    let got = host.probe_entity_subclasses().unwrap();
    println!("entity subclasses probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "entity subclasses probe failed: {got}"
    );
    let (wm, wp) = horizon_java_host::Timings::summary(&host.timings.world);
    println!("world hook median {wm:.1} us p99 {wp:.1} us");
    host.open_screen(1).unwrap();
    host.mouse_move(355.0 * 2.0, 249.0 * 2.0).unwrap();
    host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
        .unwrap();
    let t = Instant::now();
    let consumed = host.scroll(0.0, 1.0).unwrap();
    println!("scroll consumed={consumed} in {:?}", t.elapsed());
    for op in host.take_outbox().unwrap() {
        println!("  {op:?}");
    }
    for (x, y, z, expected) in [
        (
            104,
            70,
            -208,
            "minecraft:stone[] air=false solid=true fluid=empty hs=71 hb=71 minY=-64 maxY=320 height=384",
        ),
        (
            105,
            70,
            -208,
            "minecraft:water[level=0] air=false solid=false fluid=minecraft:water:8:source hs=71 hb=71 minY=-64 maxY=320 height=384",
        ),
        (
            104,
            70,
            -207,
            "minecraft:oak_log[axis=x] air=false solid=true fluid=empty hs=71 hb=71 minY=-64 maxY=320 height=384",
        ),
        (
            104,
            71,
            -208,
            "minecraft:air[] air=true solid=false fluid=empty hs=71 hb=71 minY=-64 maxY=320 height=384",
        ),
    ] {
        let got = host.probe_world(x, y, z).unwrap();
        println!("world probe ({x},{y},{z}): {got}");
        assert_eq!(got, expected);
    }
    let expected_entities = "all=4 \
        1:minecraft:player:180.50,64.00,-200.25:bb=0.60,1.80:yaw=0:alive=true:cls=player:self=true \
        1001:minecraft:pig:103.50,64.00,-199.50:bb=0.90,0.90:yaw=90:alive=true:cls=living:self=false \
        1002:minecraft:zombie:150.50,64.00,-200.25:bb=0.60,1.95:yaw=0:alive=true:cls=living:self=false \
        1003:minecraft:player:104.50,64.00,-200.25:bb=0.60,1.80:yaw=0:alive=true:cls=player:self=false \
        box=2 boxPlayers=1 boxNonSpec=1 near=1 players=2 byId=true byUuid=true pigType=minecraft:pig:0.90,0.90:0.90,0.90";
    let got = host.probe_entities().unwrap();
    println!("entities probe: {got}");
    assert_eq!(got, expected_entities);
    let expected_block_entities = "count=4 types=minecraft:chest,minecraft:decorated_pot,minecraft:sign,mymod:widget \
        chest=true chestCls=chest chestType=minecraft:chest chestState=minecraft:chest \
        size=27 item0=minecraft:cobblestone x12 item4=minecraft:dirt x3 empty=false \
        sign=true signCls=sign signType=minecraft:sign signState=minecraft:oak_sign[rotation=0] \
        front=Hello|World|| frontColor=red frontGlow=true back=Back||| backColor=orange backGlow=false waxed=true \
        posOk=true levelOk=true missing=null";
    let got = host.probe_block_entities().unwrap();
    println!("block entities probe: {got}");
    assert_eq!(got, expected_block_entities);
    let got = host.probe_entity_detail().unwrap();
    println!("entity detail probe: {got}");
    assert!(
        got.starts_with("all=4 "),
        "entity detail probe failed: {got}"
    );
    assert!(
        got.contains(
            "1:minecraft:player:pose=STANDING:vel=0.10,0.00,-0.20:veh=-1:pass=-:abs=4.00:fx=minecraft:speed:1:200:amb=1:vis=1:icon=1:eq="
        ),
        "player entity detail mismatch: {got}"
    );
    assert!(
        got.contains(
            "1001:minecraft:pig:pose=STANDING:vel=0.20,0.00,0.00:veh=-1:pass=1002:abs=2.50:fx=minecraft:glowing:0:100:amb=0:vis=1:icon=1:eq=minecraft:stick:1:0|minecraft:dirt:2:0|-|-|-|minecraft:diamond_sword:1:7"
        ),
        "pig entity detail mismatch: {got}"
    );
    assert!(
        got.contains(
            "1002:minecraft:zombie:pose=STANDING:vel=0.00,0.00,0.00:veh=1001:pass=-:abs=0.00:fx=-:eq=-|-|-|-|-|-"
        ),
        "zombie entity detail mismatch: {got}"
    );
    assert!(
        got.contains(
            "1003:minecraft:player:pose=SWIMMING:vel=0.00,0.00,0.00:veh=-1:pass=-:abs=1.50:fx=minecraft:night_vision:0:300:amb=0:vis=1:icon=1:eq="
        ),
        "spectator entity detail mismatch: {got}"
    );
    let got = host.probe_block_entity_payloads().unwrap();
    println!("block entity payloads probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "block entity payloads probe failed: {got}"
    );
    assert!(
        got.contains("item=minecraft:diamond_sword x1 dmg=7 max=250 name=Blade"),
        "chest slot 5 payload mismatch: {got}"
    );
    assert!(
        got.contains("type=mymod:widget"),
        "raw block entity type mismatch: {got}"
    );
    assert!(
        got.contains("rawFoo=bar"),
        "raw block entity Foo mismatch: {got}"
    );
    assert!(
        got.contains("rawCount=7"),
        "raw block entity Count mismatch: {got}"
    );
    let got = host.probe_decorated_pot().unwrap();
    println!("decorated pot probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "decorated pot probe failed: {got}"
    );
    // Light and biomes, day (day time 0 -> sky darkening 0) then night (18000 -> darkening 11).
    let light_probe = |x: i32, y: i32, z: i32, expected: &str, host: &horizon_java_host::Host| {
        let got = host.probe_light_biomes(x, y, z).unwrap();
        println!("light/biome probe ({x},{y},{z}): {got}");
        assert_eq!(got, expected);
    };
    light_probe(
        104,
        70,
        -208,
        "sky=14 block=0 raw0=14 raw4=10 max=14 max4=10 seeSky=false skyDarken=0 biome=minecraft:desert reg=minecraft:desert",
        &host,
    );
    light_probe(
        105,
        70,
        -208,
        "sky=12 block=3 raw0=12 raw4=8 max=12 max4=8 seeSky=false skyDarken=0 biome=minecraft:desert reg=minecraft:desert",
        &host,
    );
    light_probe(
        104,
        71,
        -208,
        "sky=15 block=0 raw0=15 raw4=11 max=15 max4=11 seeSky=true skyDarken=0 biome=minecraft:desert reg=minecraft:desert",
        &host,
    );
    light_probe(
        98,
        64,
        -206,
        "sky=15 block=0 raw0=15 raw4=11 max=15 max4=11 seeSky=true skyDarken=0 biome=minecraft:plains reg=minecraft:plains",
        &host,
    );
    light_probe(
        0,
        64,
        0,
        "sky=0 block=0 raw0=0 raw4=0 max=0 max4=0 seeSky=false skyDarken=0 biome=- reg=-",
        &host,
    );
    light_probe(
        80,
        64,
        -224,
        "sky=0 block=0 raw0=0 raw4=0 max=0 max4=0 seeSky=false skyDarken=0 biome=- reg=-",
        &host,
    );
    // Advance the snapshot to midnight and tick once so getSkyDarken() is 11.
    s.day_time = 18000;
    assert!(host.write_snapshot(&s));
    host.tick().unwrap();
    light_probe(
        104,
        70,
        -208,
        "sky=14 block=0 raw0=14 raw4=10 max=3 max4=10 seeSky=false skyDarken=11 biome=minecraft:desert reg=minecraft:desert",
        &host,
    );
    light_probe(
        105,
        70,
        -208,
        "sky=12 block=3 raw0=12 raw4=8 max=3 max4=8 seeSky=false skyDarken=11 biome=minecraft:desert reg=minecraft:desert",
        &host,
    );
    light_probe(
        104,
        71,
        -208,
        "sky=15 block=0 raw0=15 raw4=11 max=4 max4=11 seeSky=true skyDarken=11 biome=minecraft:desert reg=minecraft:desert",
        &host,
    );
    let got = host.probe_durability_cooldown().unwrap();
    println!("durability/cooldown probe: {got}");
    assert_eq!(
        got,
        "dmg=50 max=250 damageable=true damaged=true bar=true width=10 colorOk=true onCd=true pct=0.500"
    );
    let got = host.probe_snapshot_stack_nbt().unwrap();
    println!("snapshot stack nbt probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "snapshot stack nbt probe failed: {got}"
    );
    let got = host.probe_component_streams().unwrap();
    println!("component streams probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "component streams probe failed: {got}"
    );
    let got = host.probe_components_nbt().unwrap();
    println!("components/nbt probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "components/nbt probe failed: {got}"
    );
    let got = host.probe_block_render().unwrap();
    println!("block render probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "block render probe failed: {got}"
    );
    let got = host.probe_block_models().unwrap();
    println!("block models probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "block models probe failed: {got}"
    );
    assert!(
        got.contains("stoneQuads=6 stoneDirs=true"),
        "block models stone mismatch: {got}"
    );
    assert!(
        got.contains("logUp=minecraft:block/oak_log"),
        "block models logUp mismatch: {got}"
    );
    assert!(
        got.contains("logWest=minecraft:block/oak_log_top"),
        "block models logWest mismatch: {got}"
    );
    let got = host.probe_block_colors().unwrap();
    println!("block colors probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "block colors probe failed: {got}"
    );
    assert!(
        got.contains("desertGrass=BFB755"),
        "desert grass colour mismatch: {got}"
    );
    assert!(
        got.contains("desertWater=112233"),
        "desert water colour mismatch: {got}"
    );
    assert!(
        got.contains("plainsGrass=79C05A"),
        "plains grass colour mismatch: {got}"
    );
    assert!(
        got.contains("waterBlock=112233"),
        "water block tint mismatch: {got}"
    );
    let got = host.probe_structured_text().unwrap();
    println!("structured text probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "structured text probe failed: {got}"
    );
    assert!(
        got.contains("contents=TranslatableContents"),
        "structured text contents mismatch: {got}"
    );
    let got = host.probe_recipe_villager().unwrap();
    println!("recipe/villager probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "recipe/villager probe failed: {got}"
    );
    let got = host.probe_recipe_book().unwrap();
    println!("recipe book probe: {got}");
    assert!(
        got.starts_with("ok=true count=1"),
        "recipe book probe failed: {got}"
    );
    assert!(
        got.contains("minecraft:dirt"),
        "recipe book result mismatch: {got}"
    );
    assert!(got.contains("x2"), "recipe book count mismatch: {got}");
    host.set_merchant_offers(&wire::encode_merchant_offers(&[
        JavaMerchantOffer {
            cost_a_item: "minecraft:cobblestone".into(),
            cost_a_count: 4,
            cost_b_item: None,
            cost_b_count: 0,
            result_item: "minecraft:dirt".into(),
            result_count: 2,
            uses: 1,
            max_uses: 12,
            reward_exp: true,
            special_price_diff: 0,
            demand: 0,
            price_multiplier: 0.05,
            xp: 1,
        },
        JavaMerchantOffer {
            cost_a_item: "minecraft:stick".into(),
            cost_a_count: 2,
            cost_b_item: Some("minecraft:dirt".into()),
            cost_b_count: 1,
            result_item: "minecraft:cobblestone".into(),
            result_count: 1,
            uses: 0,
            max_uses: 8,
            reward_exp: true,
            special_price_diff: 0,
            demand: 0,
            price_multiplier: 0.05,
            xp: 1,
        },
    ]))
    .unwrap();
    host.open_screen(2).unwrap();
    {
        let ops = wire::draw_ops(
            host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
                .unwrap(),
        )
        .unwrap();
        println!("merchant screen draw ops: {}", ops.len());
        assert!(!ops.is_empty(), "merchant screen drew nothing");
    }
    let got = host.probe_merchant_offers().unwrap();
    println!("merchant offers probe: {got}");
    assert!(
        got.starts_with("ok=true offers=2"),
        "merchant offers probe failed: {got}"
    );
    assert!(
        got.contains("first=minecraft:cobblestonex4->minecraft:dirtx2"),
        "merchant first offer mismatch: {got}"
    );
    let got = host.probe_select_trade(1).unwrap();
    println!("select trade probe: {got}");
    assert_eq!(got, "ok=true index=1");
    let ops = host.take_outbox().unwrap();
    let mut saw_select_trade = false;
    for op in &ops {
        println!("  {op:?}");
        if matches!(op, OutboxOp::SelectTrade { item: 1 }) {
            saw_select_trade = true;
        }
    }
    assert!(saw_select_trade, "outbox missing SelectTrade 1: {ops:?}");
    host.open_screen(3).unwrap();
    host.set_ghost_recipe(
        &wire::encode_ghost_recipe(
            0,
            &JavaRecipe {
                id: 7,
                kind: 0,
                width: 1,
                height: 1,
                category: 3,
                group: 0,
                cells: vec![vec!["minecraft:cobblestone".into()]],
                result: "minecraft:dirt".into(),
                result_count: 2,
                requirements: vec![vec!["minecraft:cobblestone".into()]],
            },
        )
        .unwrap(),
    )
    .unwrap();
    {
        let ops = wire::draw_ops(
            host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
                .unwrap(),
        )
        .unwrap();
        println!("crafting screen draw ops: {}", ops.len());
        assert!(!ops.is_empty(), "crafting screen drew nothing");
    }
    let got = host.probe_recipe_book_flow().unwrap();
    println!("recipe book flow probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "recipe book flow probe failed: {got}"
    );
    let ops = host.take_outbox().unwrap();
    let mut saw_place_recipe = false;
    let mut saw_recipe_book_settings = false;
    for op in &ops {
        println!("  {op:?}");
        if matches!(
            op,
            OutboxOp::PlaceRecipe {
                container: 0,
                recipe: 7,
                use_max: false
            }
        ) {
            saw_place_recipe = true;
        }
        if matches!(
            op,
            OutboxOp::RecipeBookChangeSettings {
                book_type: 0,
                open: true,
                filtering: false
            }
        ) {
            saw_recipe_book_settings = true;
        }
    }
    assert!(
        saw_place_recipe,
        "outbox missing PlaceRecipe container=0 recipe=7 use_max=false: {ops:?}"
    );
    assert!(
        saw_recipe_book_settings,
        "outbox missing RecipeBookChangeSettings book_type=0 open=true filtering=false: {ops:?}"
    );
    // Container forwarding: open the crafting screen under server menu container 4 and feed the
    // facade a content snapshot, container 0's inventory menu, a slot update, a cursor, a player
    // inventory slot and menu data, then let HorizonScreenItems check the applied state.
    host.open_screen_with(3, 4, "").unwrap();
    {
        let mut slots = vec![None; 46];
        slots[0] = Some(WorldItemStack {
            item: "minecraft:cobblestone".into(),
            count: 12,
            ..Default::default()
        });
        slots[1] = Some(WorldItemStack {
            item: "minecraft:dirt".into(),
            count: 4,
            ..Default::default()
        });
        slots[5] = Some(WorldItemStack {
            item: "minecraft:diamond_sword".into(),
            count: 1,
            components: 0,
            damage: 7,
            max_damage: 250,
            nbt: Some(network_nbt_item_blade()),
        });
        let carried = WorldItemStack {
            item: "minecraft:diamond_sword".into(),
            count: 1,
            components: 0,
            damage: 12,
            max_damage: 250,
            nbt: Some(network_nbt_item_carried()),
        };
        let mut inv_slots = vec![None; 46];
        inv_slots[9] = Some(WorldItemStack {
            item: "minecraft:cobblestone".into(),
            count: 10,
            ..Default::default()
        });
        let ops = vec![
            wire::ScreenOp::Content {
                container_id: 4,
                state_id: 7,
                slots,
                carried: Some(carried.clone()),
            },
            wire::ScreenOp::Content {
                container_id: 0,
                state_id: 3,
                slots: inv_slots,
                carried: None,
            },
            wire::ScreenOp::Slot {
                container_id: 4,
                state_id: 8,
                slot: 2,
                stack: Some(WorldItemStack {
                    item: "minecraft:stick".into(),
                    count: 7,
                    ..Default::default()
                }),
            },
            wire::ScreenOp::Cursor {
                stack: Some(carried),
            },
            wire::ScreenOp::Inventory {
                slot: 0,
                stack: Some(WorldItemStack {
                    item: "minecraft:dirt".into(),
                    count: 2,
                    ..Default::default()
                }),
            },
            wire::ScreenOp::Data {
                container_id: 4,
                data_id: 1,
                value: 42,
            },
        ];
        let data = wire::encode_screen_ops(&ops).expect("screen ops encode");
        host.set_screen_items(&data).unwrap();
    }
    let got = host.probe_screen_items().unwrap();
    println!("screen items probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "screen items probe failed: {got}"
    );
    for op in host.take_outbox().unwrap() {
        println!("  {op:?}");
    }
    host.close_screen().unwrap();
    // Creative inventory screen: open, render once, and query its search state.
    host.open_screen(4).unwrap();
    {
        let ops = wire::draw_ops(
            host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
                .unwrap(),
        )
        .unwrap();
        println!("creative screen draw ops: {}", ops.len());
        assert!(!ops.is_empty(), "creative screen drew nothing");
    }
    let got = host.probe_creative_search().unwrap();
    println!("creative search probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "creative search probe failed: {got}"
    );
    host.close_screen().unwrap();
    // MiniHUD / Servux / Carpet end-to-end: enable MiniHUD's structure overlay, HUD data sync
    // and mob caps, feed Servux's structures and HUD metadata payloads, then Carpet's tab-list
    // footer (TPS/MSPT and mobcaps) through structured JSON text.
    {
        use horizon_server_mods::loggers;
        use horizon_server_mods::servux::nbt::{Tag, compound, write_network};
        use horizon_server_mods::servux::protocol::{SERVUX_MOD_STRING, write_varint};
        use horizon_server_mods::servux::structures::{
            StructureEntry, StructuresPacket, metadata_nbt, split_structure_data,
            structure_data_nbt, structures_encode,
        };

        host.enable_mini_hud().unwrap();
        let got = host.probe_mini_hud().unwrap();
        println!("mini hud probe (enabled): {got}");

        host.custom_payload(
            "servux:structures",
            &structures_encode(&StructuresPacket::Metadata(metadata_nbt())),
        )
        .unwrap();
        let nbt = structure_data_nbt(&[StructureEntry {
            id: "minecraft:village_plains".into(),
            chunk_x: 6,
            chunk_z: -13,
            expand_box: false,
            pieces: vec![[10, 60, -20, 30, 70, 0]],
        }]);
        for payload in split_structure_data(&nbt) {
            host.custom_payload("servux:structures", &payload).unwrap();
        }
        let got = host.probe_mini_hud().unwrap();
        println!("mini hud probe (structures): {got}");
        assert!(
            got.contains("servuxStruct=1"),
            "mini hud structure count mismatch: {got}"
        );
        assert!(
            got.contains("boxes=10,60,-20,30,70,0"),
            "mini hud structure box mismatch: {got}"
        );

        let mut hud_payload = Vec::new();
        write_varint(&mut hud_payload, 1);
        hud_payload.extend_from_slice(&write_network(&compound([
            ("name", Tag::string("hud_data")),
            ("id", Tag::string("servux:hud_metadata")),
            ("version", Tag::int(1)),
            ("servux", Tag::string(SERVUX_MOD_STRING)),
            ("spawnPosX", Tag::int(123)),
            ("spawnPosY", Tag::int(64)),
            ("spawnPosZ", Tag::int(-456)),
            ("spawnChunkRadius", Tag::int(5)),
            ("worldSeed", Tag::long(9876543210)),
        ])));
        host.custom_payload("servux:hud_metadata", &hud_payload)
            .unwrap();
        let got = host.probe_mini_hud().unwrap();
        println!("mini hud probe (hud metadata): {got}");
        assert!(
            got.contains("spawn=123,64,-456"),
            "mini hud spawn mismatch: {got}"
        );
        assert!(
            got.contains("spawnValid=true"),
            "mini hud spawnValid mismatch: {got}"
        );
        assert!(got.contains("radius=5"), "mini hud radius mismatch: {got}");
        assert!(
            got.contains("seed=9876543210"),
            "mini hud seed mismatch: {got}"
        );
        assert!(
            got.contains("seedValid=true"),
            "mini hud seedValid mismatch: {got}"
        );
        assert!(
            got.contains("hudServux=true"),
            "mini hud servux flag mismatch: {got}"
        );
        assert!(
            got.contains("hudVersion=servux-fabric-1.21.5-0.6.1"),
            "mini hud version mismatch: {got}"
        );

        let footer = loggers::footer_message(&[
            loggers::tps_message(17.5, 60.0, 50.0),
            loggers::mobcaps_message("3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0"),
        ]);
        host.tab_list_json(r#"{"text":""}"#, &message_json(&footer))
            .unwrap();
        let got = host.probe_mini_hud().unwrap();
        println!("mini hud probe (carpet footer): {got}");
        assert!(got.contains("tps=17.5"), "mini hud TPS mismatch: {got}");
        assert!(got.contains("mspt=60.0"), "mini hud MSPT mismatch: {got}");
        assert!(
            got.contains("tpsValid=true"),
            "mini hud TPS valid mismatch: {got}"
        );
        assert!(
            got.contains("carpet=true"),
            "mini hud carpet flag mismatch: {got}"
        );
        assert!(
            got.contains("mobcapValid=true"),
            "mini hud mobcap valid mismatch: {got}"
        );
        assert!(
            got.contains("mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0"),
            "mini hud mobcaps mismatch: {got}"
        );
        assert!(
            got.split_whitespace()
                .any(|token| token == "mobcaps=3/70,1/10,0/15,0/5,0/5,0/5,0/20,5/0"),
            "mini hud mobcaps token mismatch: {got}"
        );
    }
    let got = host.probe_tweakeroo_features().unwrap();
    println!("tweakeroo features probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "tweakeroo features probe failed: {got}"
    );
    let got = host.probe_item_scroller_features().unwrap();
    println!("item scroller features probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "item scroller features probe failed: {got}"
    );
    // Phase 5 probes: run after the exact fixture assertions above so their synthetic state does
    // not disturb them.
    host.set_biome_zoom_seed(0).unwrap();
    host.set_biome_blend(2).unwrap();
    let got = host.probe_snapshot_variants().unwrap();
    println!("snapshot variants probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "snapshot variants probe failed: {got}"
    );
    let got = host.probe_mixin_targets().unwrap();
    println!("mixin targets probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "mixin targets probe failed: {got}"
    );
    let got = host.probe_selectors_and_nbt_path().unwrap();
    println!("selectors/nbt path probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "selectors/nbt path probe failed: {got}"
    );
    let got = host.probe_entity_variants().unwrap();
    println!("entity variants probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "entity variants probe failed: {got}"
    );
    let got = host.probe_variant_factory().unwrap();
    println!("variant factory probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "variant factory probe failed: {got}"
    );
    let got = host.probe_renderers_load().unwrap();
    println!("renderers load probe: {got}");
    let got = host.probe_entity_renderers().unwrap();
    println!("entity renderers probe: {got}");
    let got = host.probe_ghost_render().unwrap();
    println!("ghost render probe: {got}");
    let got = host.probe_model_light_ao().unwrap();
    println!("model light/ao probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "model light/ao probe failed: {got}"
    );
    let got = host.probe_biome_zoom().unwrap();
    println!("biome zoom probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "biome zoom probe failed: {got}"
    );
    let got = host.probe_biome_blend().unwrap();
    println!("biome blend probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "biome blend probe failed: {got}"
    );
    let got = host.probe_special_liquid().unwrap();
    println!("special liquid probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "special liquid probe failed: {got}"
    );
    let got = host.probe_recipe_book_fidelity().unwrap();
    println!("recipe book fidelity probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "recipe book fidelity probe failed: {got}"
    );
    let got = host.probe_recipe_book_seen().unwrap();
    println!("recipe book seen probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "recipe book seen probe failed: {got}"
    );
    let got = host.probe_creative_tabs().unwrap();
    println!("creative tabs probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "creative tabs probe failed: {got}"
    );
    let got = host.probe_creative_tab_registry().unwrap();
    println!("creative tab registry probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "creative tab registry probe failed: {got}"
    );
    let got = host.probe_creative_extra_items().unwrap();
    println!("creative extra items probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "creative extra items probe failed: {got}"
    );
    // Creative tab feed: a synthetic three-tab feed with registered smoke items, including an
    // operator-gated op_blocks tab, once without and once with operator permissions.
    let creative_tabs = vec![
        JavaCreativeTab {
            id: "minecraft:building_blocks".into(),
            title_key: "itemGroup.buildingBlocks".into(),
            title: "Building Blocks".into(),
            icon: "minecraft:cobblestone".into(),
            row: wire::creative::ROW_TOP,
            column: 0,
            kind: wire::creative::KIND_CATEGORY,
            flags: 0,
            items: vec![
                JavaCreativeItem {
                    item: "minecraft:cobblestone".into(),
                    count: 64,
                    components: 0,
                    damage: 0,
                    max_damage: 0,
                },
                JavaCreativeItem {
                    item: "minecraft:dirt".into(),
                    count: 64,
                    components: 0,
                    damage: 0,
                    max_damage: 0,
                },
            ],
        },
        JavaCreativeTab {
            id: "minecraft:ingredients".into(),
            title_key: "itemGroup.ingredients".into(),
            title: "Ingredients".into(),
            icon: "minecraft:stick".into(),
            row: wire::creative::ROW_BOTTOM,
            column: 3,
            kind: wire::creative::KIND_CATEGORY,
            flags: 0,
            items: vec![JavaCreativeItem {
                item: "minecraft:stick".into(),
                count: 64,
                components: 0,
                damage: 0,
                max_damage: 0,
            }],
        },
        JavaCreativeTab {
            id: "minecraft:op_blocks".into(),
            title_key: "itemGroup.op".into(),
            title: "Operator Utilities".into(),
            icon: "minecraft:diamond_sword".into(),
            row: wire::creative::ROW_BOTTOM,
            column: 5,
            kind: wire::creative::KIND_CATEGORY,
            flags: wire::creative::FLAG_OPERATOR_GATED,
            items: vec![JavaCreativeItem {
                item: "minecraft:diamond_sword".into(),
                count: 1,
                components: 0,
                damage: 0,
                max_damage: 0,
            }],
        },
    ];
    for has_permissions in [false, true] {
        let data = wire::encode_creative_tabs(&creative_tabs, has_permissions)
            .expect("creative tabs encode");
        host.set_creative_tabs(&data).unwrap();
        let got = host.probe_creative_feed().unwrap();
        println!("creative feed probe (permissions={has_permissions}): {got}");
        assert!(
            got.starts_with("ok=true"),
            "creative feed probe failed: {got}"
        );
        assert!(got.contains("fed=true"), "creative feed not fed: {got}");
        assert!(
            got.contains("opHidden=true") && got.contains("opVisible=true"),
            "creative feed op gating mismatch: {got}"
        );
    }
    let got = host.probe_chat_screen().unwrap();
    println!("chat screen probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "chat screen probe failed: {got}"
    );
    let got = host.probe_chat_screen_hooks().unwrap();
    println!("chat screen hooks probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "chat screen hooks probe failed: {got}"
    );
    let got = host.probe_chat_history_helper().unwrap();
    println!("chat history helper probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "chat history helper probe failed: {got}"
    );
    let got = host.probe_player_chat_feed().unwrap();
    println!("player chat feed probe: {got}");
    assert!(
        got.starts_with("ok=true"),
        "player chat feed probe failed: {got}"
    );
    // Behavioral probes: print-only for now (inspected in smoke logs before tightening).
    let got = host.probe_tweakeroo_behavioral().unwrap();
    println!("tweakeroo behavioral probe: {got}");
    let got = host.probe_item_scroller_behavioral().unwrap();
    println!("item scroller behavioral probe: {got}");
    let got = host.probe_feature_classes().unwrap();
    println!("feature classes probe: {got}");
    println!("{}", host.stats().unwrap());
    let missing = host.miss_report().unwrap();
    assert!(
        missing.trim().is_empty(),
        "missing facade members:\n{missing}"
    );
    println!("missing:\n{missing}");
}
