//! Ruined portals (RuinedPortalStructure, RuinedPortalPiece).
use super::{
    BoundingBox, Mirror, Rotation, StructureResources,
    legacy::{
        HORIZONTAL, PieceContext, Result, TemplateHandler, TemplatePiece, direction_name, offset,
        opposite,
    },
    processor::ProcessorList,
    start::StartContext,
};
use crate::{
    heightmap::HeightmapType, registry::BlockStateId, worldgen::block_feature::FeatureBlockBindings,
};
use horizon_core::{geometry::Direction, position::ChunkPos, random::RandomSource};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vertical {
    OnLandSurface,
    PartlyBuried,
    OnOceanFloor,
    InMountain,
    Underground,
    InNether,
}
impl Vertical {
    /// `RuinedPortalPiece.VerticalPlacement.getSerializedName`.
    fn saved_name(self) -> &'static str {
        match self {
            Self::OnLandSurface => "on_land_surface",
            Self::PartlyBuried => "partly_buried",
            Self::OnOceanFloor => "on_ocean_floor",
            Self::InMountain => "in_mountain",
            Self::Underground => "underground",
            Self::InNether => "in_nether",
        }
    }
    fn heightmap(self) -> HeightmapType {
        if self == Self::OnOceanFloor {
            HeightmapType::OceanFloorWg
        } else {
            HeightmapType::WorldSurfaceWg
        }
    }
}
#[derive(Clone, Debug)]
pub struct Setup {
    placement: Vertical,
    air_pocket: f32,
    mossiness: f32,
    overgrown: bool,
    vines: bool,
    can_be_cold: bool,
    blackstone: bool,
    weight: f32,
}
impl Setup {
    pub fn decode(v: &Value) -> Self {
        let float = |k: &str| v[k].as_f64().unwrap_or(0.) as f32;
        let flag = |k: &str| v[k].as_bool().unwrap_or(false);
        Self {
            placement: match v["placement"].as_str().unwrap_or_default() {
                "partly_buried" => Vertical::PartlyBuried,
                "on_ocean_floor" => Vertical::OnOceanFloor,
                "in_mountain" => Vertical::InMountain,
                "underground" => Vertical::Underground,
                "in_nether" => Vertical::InNether,
                _ => Vertical::OnLandSurface,
            },
            air_pocket: float("air_pocket_probability"),
            mossiness: float("mossiness"),
            overgrown: flag("overgrown"),
            vines: flag("vines"),
            can_be_cold: flag("can_be_cold"),
            blackstone: flag("replace_with_blackstone"),
            weight: float("weight"),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct PortalProps {
    placement: Vertical,
    mossiness: f32,
    air_pocket: bool,
    blackstone: bool,
    cold: bool,
    overgrown: bool,
    vines: bool,
}

fn between(random: &mut impl RandomSource, min: i32, max: i32) -> i32 {
    random.next_int_bound(max - min + 1).unwrap_or(0) + min
}
fn within(random: &mut impl RandomSource, min: i32, max: i32) -> i32 {
    if min < max {
        between(random, min, max)
    } else {
        max
    }
}

/// RuinedPortalStructure.findGenerationPoint: the start position and piece.
pub fn start(
    context: &mut impl StartContext,
    resources: &StructureResources,
    bindings: &FeatureBlockBindings<'_>,
    random: &mut impl RandomSource,
    chunk: ChunkPos,
    setups: &[Setup],
) -> Option<([i32; 3], TemplatePiece)> {
    let setup = if setups.len() > 1 {
        let total: f32 = setups.iter().map(|s| s.weight).sum();
        let mut pick = random.next_float();
        setups.iter().find(|s| {
            pick -= s.weight / total;
            pick < 0.
        })?
    } else {
        setups.first()?
    };
    let air_pocket = match setup.air_pocket {
        0. => false,
        1. => true,
        p => random.next_float() < p,
    };
    let name = if random.next_float() < 0.05 {
        format!(
            "minecraft:ruined_portal/giant_portal_{}",
            random.next_int_bound(3).ok()? + 1
        )
    } else {
        format!(
            "minecraft:ruined_portal/portal_{}",
            random.next_int_bound(10).ok()? + 1
        )
    };
    let template = resources.template(&name)?;
    let rotation = Rotation::random(random);
    let mirror = if random.next_float() < 0.5 {
        Mirror::None
    } else {
        Mirror::FrontBack
    };
    let pivot = [template.size[0] / 2, 0, template.size[2] / 2];
    let base = [chunk.x * 16, 0, chunk.z * 16];
    let b = template.bounding_box(base, rotation, pivot, mirror);
    let center = b.center();
    let surface = context.base_height(center[0], center[2], setup.placement.heightmap()) - 1;
    let span = b.span()[1];
    let min_y = context.min_y() + 15;
    let new_y = match setup.placement {
        Vertical::InNether => {
            if air_pocket {
                between(random, 32, 100)
            } else if random.next_float() < 0.5 {
                between(random, 27, 29)
            } else {
                between(random, 29, 100)
            }
        }
        Vertical::InMountain => within(random, 70, surface - span),
        Vertical::Underground => within(random, min_y, surface - span),
        Vertical::PartlyBuried => surface - span + between(random, 2, 8),
        _ => surface,
    };
    let kind = setup.placement.heightmap();
    let columns: Vec<Vec<bool>> = [
        [b.min[0], b.min[2]],
        [b.max[0], b.min[2]],
        [b.min[0], b.max[2]],
        [b.max[0], b.max[2]],
    ]
    .into_iter()
    .map(|[x, z]| context.base_column(x, z, kind))
    .collect();
    let world_min = context.min_y();
    let mut y = new_y;
    'search: while y > min_y {
        let mut solid = 0;
        for column in &columns {
            let index = y - world_min;
            if index >= 0 && column.get(index as usize).copied().unwrap_or(false) {
                solid += 1;
                if solid == 3 {
                    break 'search;
                }
            }
        }
        y -= 1;
    }
    let origin = [base[0], y, base[2]];
    let cold = setup.can_be_cold && {
        let biome = context.noise_biome(origin.map(|v| v >> 2));
        context.cold_enough_to_snow(biome, origin)
    };
    let props = PortalProps {
        placement: setup.placement,
        mossiness: setup.mossiness,
        air_pocket,
        blackstone: setup.blackstone,
        cold,
        overgrown: setup.overgrown,
        vines: setup.vines,
    };
    let rule = |source: &str, probability: Option<f32>, target: &str| {
        let input = match probability {
            Some(p) => {
                json!({"predicate_type": "minecraft:random_block_match", "block": source, "probability": p})
            }
            None => json!({"predicate_type": "minecraft:block_match", "block": source}),
        };
        json!({"input_predicate": input, "location_predicate": {"predicate_type": "minecraft:always_true"}, "output_state": target})
    };
    let mut rules = vec![rule("minecraft:gold_block", Some(0.3), "minecraft:air")];
    rules.push(if setup.placement == Vertical::OnOceanFloor {
        rule("minecraft:lava", None, "minecraft:magma_block")
    } else if cold {
        rule("minecraft:lava", None, "minecraft:netherrack")
    } else {
        rule("minecraft:lava", Some(0.2), "minecraft:magma_block")
    });
    if !cold {
        rules.push(rule(
            "minecraft:netherrack",
            Some(0.07),
            "minecraft:magma_block",
        ));
    }
    let mut list = vec![
        json!({"processor_type": "minecraft:rule", "rules": rules}),
        json!({"processor_type": "minecraft:block_age", "mossiness": setup.mossiness}),
        json!({"processor_type": "minecraft:protected_blocks", "value": "#minecraft:features_cannot_replace"}),
        json!({"processor_type": "minecraft:lava_submerged_block"}),
    ];
    if setup.blackstone {
        list.push(json!({"processor_type": "minecraft:blackstone_replace"}));
    }
    let processors = ProcessorList::decode(
        &json!({ "processors": list }).to_string(),
        resources,
        bindings,
    )
    .ok()?;
    let mut ignore = vec!["minecraft:structure_block".to_owned()];
    if !air_pocket {
        ignore.push("minecraft:air".into());
    }
    let piece = TemplatePiece::new(
        "minecraft:rupo",
        &name,
        template,
        origin,
        rotation,
        mirror,
        pivot,
        Arc::new(processors),
        true,
        ignore,
        TemplateHandler::RuinedPortal(props),
    );
    Some((origin, piece))
}

const NETHERRACK_BY_DISTANCE: [f32; 14] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.9, 0.9, 0.8, 0.7, 0.6, 0.4, 0.2,
];
fn replaceable(c: &PieceContext<'_>, props: PortalProps, state: BlockStateId) -> bool {
    let name = c.name(state);
    name != "minecraft:air"
        && name != "minecraft:obsidian"
        && !c
            .resources
            .block_tags
            .get("minecraft:features_cannot_replace")
            .is_some_and(|t| t.contains(name))
        && (props.placement == Vertical::InNether || name != "minecraft:lava")
}
fn place_netherrack_or_magma(
    c: &mut PieceContext<'_>,
    props: PortalProps,
    pos: [i32; 3],
) -> Result<()> {
    // RuinedPortalPiece.placeNetherrackOrMagma: always consumes the magma
    // chance and writes, with no replaceability check.
    let block = if !props.cold && c.random.float() < 0.07 {
        "magma_block"
    } else {
        "netherrack"
    };
    c.world.set(pos, c.state(block), 3)?;
    Ok(())
}
fn drip_column(c: &mut PieceContext<'_>, props: PortalProps, mut pos: [i32; 3]) -> Result<()> {
    place_netherrack_or_magma(c, props, pos)?;
    let mut remaining = 8;
    while remaining > 0 && c.random.float() < 0.5 {
        pos[1] -= 1;
        remaining -= 1;
        place_netherrack_or_magma(c, props, pos)?;
    }
    Ok(())
}
fn leaves_above(c: &mut PieceContext<'_>, pos: [i32; 3]) -> Result<()> {
    if c.random.float() < 0.5 && c.is_block(pos, "minecraft:netherrack")? {
        let above = [pos[0], pos[1] + 1, pos[2]];
        let state = c.world.block(above)?;
        if c.is_air(state) {
            let leaves = c.state_with("jungle_leaves", &[("persistent", "true")]);
            c.world.set(above, leaves, 3)?;
        }
    }
    Ok(())
}
fn vines(c: &mut PieceContext<'_>, pos: [i32; 3]) -> Result<()> {
    let state = c.world.block(pos)?;
    if c.is_air(state) || c.name(state) == "minecraft:vine" {
        return Ok(());
    }
    let direction = random_horizontal_dyn(c);
    let neighbour = offset(pos, direction, 1);
    let n = c.world.block(neighbour)?;
    if c.is_air(n) && c.world.face_full(pos, direction)? {
        let vine = c.state_with("vine", &[(direction_name(opposite(direction)), "true")]);
        c.world.set(neighbour, vine, 3)?;
    }
    Ok(())
}
fn random_horizontal_dyn(c: &mut PieceContext<'_>) -> Direction {
    HORIZONTAL[c.random.int(4) as usize]
}
/// `RuinedPortalPiece.spreadNetherrack`: only the top block of each column is
/// guarded by `canBlockBeReplacedByNetherrackOrMagma`; the drip below is not.
fn spread_netherrack(c: &mut PieceContext<'_>, props: PortalProps, b: BoundingBox) -> Result<()> {
    let follow = matches!(
        props.placement,
        Vertical::OnLandSurface | Vertical::OnOceanFloor
    );
    let [cx, _, cz] = b.center();
    let max = NETHERRACK_BY_DISTANCE.len() as i32;
    let [sx, _, sz] = b.span();
    let adjustment = c.random.int((8 - (sx + sz) / 2 / 2).max(1));
    for x in cx - max..=cx + max {
        for z in cz - max..=cz + max {
            let distance = (x - cx).abs() + (z - cz).abs();
            let adjusted = (distance + adjustment).max(0);
            if adjusted >= max {
                continue;
            }
            if c.random.double() < f64::from(NETHERRACK_BY_DISTANCE[adjusted as usize]) {
                let surface = c.world.height(props.placement.heightmap(), x, z)? - 1;
                let y = if follow {
                    surface
                } else {
                    b.min[1].min(surface)
                };
                let pos = [x, y, z];
                let state = c.world.block(pos)?;
                if (y - b.min[1]).abs() <= 3 && replaceable(c, props, state) {
                    place_netherrack_or_magma(c, props, pos)?;
                    if props.overgrown {
                        leaves_above(c, pos)?;
                    }
                    drip_column(c, props, [x, y - 1, z])?;
                }
            }
        }
    }
    Ok(())
}
/// RuinedPortalPiece.postProcess.
pub fn post_process(piece: &TemplatePiece, c: &mut PieceContext<'_>) -> Result<()> {
    let TemplateHandler::RuinedPortal(props) = piece.handler else {
        return Ok(());
    };
    let b = piece.bounding_box;
    if !c.chunk_box.is_inside(b.center()) {
        return Ok(());
    }
    c.chunk_box.encapsulate(&b);
    piece.place_at(c, piece.position, &[])?;
    spread_netherrack(c, props, b)?;
    // addNetherrackDripColumnsBelowPortal
    for x in b.min[0] + 1..b.max[0] {
        for z in b.min[2] + 1..b.max[2] {
            if c.is_block([x, b.min[1], z], "minecraft:netherrack")? {
                drip_column(c, props, [x, b.min[1] - 1, z])?;
            }
        }
    }
    if props.vines || props.overgrown {
        for z in b.min[2]..=b.max[2] {
            for y in b.min[1]..=b.max[1] {
                for x in b.min[0]..=b.max[0] {
                    if props.vines {
                        vines(c, [x, y, z])?;
                    }
                    if props.overgrown {
                        leaves_above(c, [x, y, z])?;
                    }
                }
            }
        }
    }
    Ok(())
}

impl PortalProps {
    /// `RuinedPortalPiece`'s `VerticalPlacement` and `Properties` tags.
    pub fn save(&self) -> [(&'static str, crate::nbt::Tag); 2] {
        use crate::nbt::Tag;
        let flag = |b: bool| Tag::Byte(i8::from(b));
        [
            (
                "VerticalPlacement",
                Tag::String(self.placement.saved_name().into()),
            ),
            (
                "Properties",
                Tag::compound([
                    ("cold", flag(self.cold)),
                    ("mossiness", Tag::Float(self.mossiness.to_bits())),
                    ("air_pocket", flag(self.air_pocket)),
                    ("overgrown", flag(self.overgrown)),
                    ("vines", flag(self.vines)),
                    ("replace_with_blackstone", flag(self.blackstone)),
                ]),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fluid::FluidState,
        nbt::Compound,
        registry::BlockRegistry,
        worldgen::{
            placement::PlacementQueryError,
            structure::{
                StateTransforms, StructureTemplate,
                legacy::{PieceWorld, SolidRender},
                processor::{PlaceSettings, ProcessorRandom},
            },
        },
    };
    use horizon_core::random::LegacyRandom;
    use std::{collections::BTreeMap, path::Path};

    fn registry() -> &'static BlockRegistry {
        let names = [
            "minecraft:air",
            "minecraft:chest",
            "minecraft:obsidian",
            "minecraft:bedrock",
            "minecraft:dirt",
            "minecraft:lava",
            "minecraft:netherrack",
            "minecraft:magma_block",
        ];
        let mut rows = Vec::new();
        let mut defaults = BTreeMap::new();
        for name in names {
            defaults.insert(name.to_owned(), rows.len() as i64);
            let properties = if name == "minecraft:lava" {
                serde_json::json!({"level": "0"})
            } else {
                serde_json::json!({})
            };
            rows.push(serde_json::json!([name, name.ends_with("air"), false, "",
                {"id": name, "properties": properties}]));
        }
        let facts = serde_json::json!({"states": rows, "defaults": defaults});
        Box::leak(Box::new(
            BlockRegistry::from_facts_json(facts.to_string().as_bytes()).unwrap(),
        ))
    }

    fn resources(registry: &'static BlockRegistry) -> StructureResources {
        let tags = BTreeMap::from([(
            "minecraft:features_cannot_replace".to_owned(),
            vec!["minecraft:chest".to_owned(), "minecraft:bedrock".to_owned()],
        )]);
        StructureResources::new(
            registry,
            StateTransforms::default(),
            Path::new("/nonexistent"),
            BTreeMap::new(),
            &tags,
        )
    }

    /// A world of one block everywhere plus listed overrides, recording writes.
    struct World {
        registry: &'static BlockRegistry,
        fill: BlockStateId,
        blocks: BTreeMap<[i32; 3], BlockStateId>,
        height: i32,
        sets: Vec<([i32; 3], BlockStateId, i32)>,
    }
    impl World {
        fn new(registry: &'static BlockRegistry, fill: &str) -> Self {
            Self {
                registry,
                fill: registry.default_state(fill).unwrap(),
                blocks: BTreeMap::new(),
                height: 10,
                sets: Vec::new(),
            }
        }
        fn put(&mut self, pos: [i32; 3], name: &str) {
            self.blocks
                .insert(pos, self.registry.default_state(name).unwrap());
        }
        fn name_of(&self, state: BlockStateId) -> &str {
            self.registry.state(state).map(|s| s.name.as_str()).unwrap()
        }
    }
    impl PieceWorld for World {
        fn block(&mut self, pos: [i32; 3]) -> Result<BlockStateId> {
            Ok(self.blocks.get(&pos).copied().unwrap_or(self.fill))
        }
        fn set(&mut self, pos: [i32; 3], state: BlockStateId, flags: i32) -> Result<bool> {
            self.sets.push((pos, state, flags));
            self.blocks.insert(pos, state);
            Ok(true)
        }
        fn fluid(&mut self, _: [i32; 3]) -> Result<FluidState> {
            Ok(FluidState::EMPTY)
        }
        fn height(&mut self, _: HeightmapType, _: i32, _: i32) -> Result<i32> {
            Ok(self.height)
        }
        fn min_y(&mut self) -> Result<i32> {
            Ok(-64)
        }
        fn max_y(&mut self) -> Result<i32> {
            Ok(384)
        }
        fn block_entity(&mut self, _: [i32; 3], _: Compound) -> Result<()> {
            Ok(())
        }
        fn entity(&mut self, _: Compound) -> Result<()> {
            Ok(())
        }
        fn post_process(&mut self, _: [i32; 3]) -> Result<()> {
            Ok(())
        }
        fn fluid_tick(&mut self, _: [i32; 3], _: crate::fluid::FluidKind, _: i32) -> Result<()> {
            Ok(())
        }
        fn seed(&mut self) -> Result<i64> {
            Ok(0)
        }
        fn level_boolean(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn level_float(&mut self) -> Result<f32> {
            Ok(0.0)
        }
        fn level_int(&mut self, _: i32) -> Result<i32> {
            Ok(0)
        }
        fn sea_level(&mut self) -> Result<i32> {
            Ok(63)
        }
        fn face_full(&mut self, _: [i32; 3], _: Direction) -> Result<bool> {
            Ok(false)
        }
        fn face_sturdy(&mut self, _: [i32; 3], _: Direction) -> Result<bool> {
            Ok(false)
        }
        fn center_sturdy(&mut self, _: [i32; 3], _: Direction) -> Result<bool> {
            Ok(false)
        }
        fn biome(&mut self, _: [i32; 3]) -> Result<crate::worldgen::biome::BiomeId> {
            Err(PlacementQueryError::Unavailable)
        }
        fn place_template(
            &mut self,
            _: &StructureResources,
            _: &StructureTemplate,
            _: [i32; 3],
            _: [i32; 3],
            _: &mut PlaceSettings<'_>,
            _: &mut dyn ProcessorRandom,
            _: i32,
        ) -> Result<bool> {
            Ok(false)
        }
    }
    struct NoSolid;
    impl SolidRender for NoSolid {
        fn solid_render(&self, _: BlockStateId) -> bool {
            false
        }
    }

    fn props(placement: Vertical, cold: bool) -> PortalProps {
        PortalProps {
            placement,
            mossiness: 0.0,
            air_pocket: false,
            blackstone: false,
            cold,
            overgrown: false,
            vines: false,
        }
    }

    /// A seed whose first six floats drive a warm drip through two steps:
    /// magma, continue, netherrack, continue, magma, stop.
    fn two_step_seed() -> i64 {
        (0i64..1_000_000)
            .find(|&seed| {
                let mut r = LegacyRandom::new(seed);
                let [a, b, c, d, e, f] = std::array::from_fn(|_| r.next_float());
                a < 0.07 && b < 0.5 && c >= 0.07 && d < 0.5 && e < 0.07 && f >= 0.5
            })
            .expect("a seed with the two-step drip draws")
    }

    /// A seed whose eight loop-condition floats are all below 0.5.
    fn eight_step_seed() -> i64 {
        (0i64..1_000_000)
            .find(|&seed| {
                let mut r = LegacyRandom::new(seed);
                let mut ok = true;
                for i in 0..17 {
                    let f = r.next_float();
                    ok &= i % 2 == 0 || f < 0.5;
                }
                ok
            })
            .expect("a seed with eight drip steps")
    }

    /// `RuinedPortalPiece.addNetherrackDripColumn` overwrites protected blocks
    /// (obsidian, a features_cannot_replace chest) and consumes the magma
    /// chance at each step.
    #[test]
    fn a_drip_column_overwrites_protected_blocks_and_draws_magma_chances() {
        let registry = registry();
        let resources = resources(registry);
        let seed = two_step_seed();
        let mut world = World::new(registry, "minecraft:air");
        world.put([0, 0, 0], "minecraft:obsidian");
        world.put([0, -1, 0], "minecraft:chest");
        let mut random = LegacyRandom::new(seed);
        {
            let blocks = NoSolid;
            let mut c = PieceContext {
                world: &mut world,
                resources: &resources,
                blocks: &blocks,
                random: &mut random,
                chunk_box: BoundingBox::new([-32, -64, -32], [32, 384, 32]),
                chunk: ChunkPos::new(0, 0),
                reference: [0, 0, 0],
            };
            drip_column(&mut c, props(Vertical::OnLandSurface, false), [0, 0, 0]).unwrap();
        }
        let mut writes = Vec::new();
        for (pos, state, flags) in &world.sets {
            writes.push((*pos, world.name_of(*state).to_owned(), *flags));
        }
        assert_eq!(
            writes,
            vec![
                ([0, 0, 0], "minecraft:magma_block".to_owned(), 3),
                ([0, -1, 0], "minecraft:netherrack".to_owned(), 3),
                ([0, -2, 0], "minecraft:magma_block".to_owned(), 3),
            ]
        );
        // One magma roll per placed block and one continuation roll per step,
        // including the roll that stops the loop: six draws, no more.
        let mut expected = LegacyRandom::new(seed);
        for _ in 0..6 {
            expected.next_float();
        }
        assert_eq!(random.state(), expected.state());
    }

    /// A cold portal writes netherrack unconditionally and never draws a magma
    /// chance.
    #[test]
    fn a_cold_portal_places_netherrack_without_a_magma_draw() {
        let registry = registry();
        let resources = resources(registry);
        let mut world = World::new(registry, "minecraft:air");
        world.put([1, 2, 3], "minecraft:obsidian");
        let mut random = LegacyRandom::new(0);
        let before = random.state();
        {
            let blocks = NoSolid;
            let mut c = PieceContext {
                world: &mut world,
                resources: &resources,
                blocks: &blocks,
                random: &mut random,
                chunk_box: BoundingBox::new([-32, -64, -32], [32, 384, 32]),
                chunk: ChunkPos::new(0, 0),
                reference: [0, 0, 0],
            };
            let p = props(Vertical::OnLandSurface, true);
            place_netherrack_or_magma(&mut c, p, [1, 2, 3]).unwrap();
        }
        assert_eq!(world.sets.len(), 1);
        assert_eq!(world.name_of(world.sets[0].1), "minecraft:netherrack");
        assert_eq!(random.state(), before);
    }

    /// The drip runs at most eight blocks and draws no ninth continuation roll
    /// once the count reaches zero.
    #[test]
    fn a_drip_column_stops_after_eight_steps() {
        let registry = registry();
        let resources = resources(registry);
        let seed = eight_step_seed();
        let mut world = World::new(registry, "minecraft:air");
        let mut random = LegacyRandom::new(seed);
        {
            let blocks = NoSolid;
            let mut c = PieceContext {
                world: &mut world,
                resources: &resources,
                blocks: &blocks,
                random: &mut random,
                chunk_box: BoundingBox::new([-32, -64, -32], [32, 384, 32]),
                chunk: ChunkPos::new(0, 0),
                reference: [0, 0, 0],
            };
            drip_column(&mut c, props(Vertical::OnLandSurface, false), [0, 11, 0]).unwrap();
        }
        let positions: Vec<[i32; 3]> = world.sets.iter().map(|(pos, _, _)| *pos).collect();
        assert_eq!(
            positions,
            (0..=8i32).map(|d| [0, 11 - d, 0]).collect::<Vec<_>>()
        );
        let mut expected = LegacyRandom::new(seed);
        for _ in 0..17 {
            expected.next_float();
        }
        assert_eq!(random.state(), expected.state());
    }

    /// `spreadNetherrack` still guards only the top block: air, obsidian and a
    /// features_cannot_replace block are left alone, dirt is replaced.
    #[test]
    fn spread_netherrack_skips_non_replaceable_top_blocks() {
        let registry = registry();
        let resources = resources(registry);
        let b = BoundingBox::new([0, 9, 0], [0, 9, 0]);
        let run = |fill: &str| {
            let mut world = World::new(registry, fill);
            let mut random = LegacyRandom::new(1);
            {
                let blocks = NoSolid;
                let mut c = PieceContext {
                    world: &mut world,
                    resources: &resources,
                    blocks: &blocks,
                    random: &mut random,
                    chunk_box: BoundingBox::new([-32, -64, -32], [32, 384, 32]),
                    chunk: ChunkPos::new(0, 0),
                    reference: [0, 0, 0],
                };
                spread_netherrack(&mut c, props(Vertical::OnLandSurface, false), b).unwrap();
            }
            world.sets
        };
        for fill in ["minecraft:air", "minecraft:obsidian", "minecraft:bedrock"] {
            assert!(run(fill).is_empty(), "{fill} was replaced");
        }
        assert!(!run("minecraft:dirt").is_empty());
    }
}
