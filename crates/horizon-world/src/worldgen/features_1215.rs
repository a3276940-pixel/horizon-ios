//! Feature types of 1.21.5 that 26.x rewrote as others which draw other random numbers: their
//! 1.21.5 code (`net.minecraft.world.level.levelgen.feature`, the classes named on each type).
//! `random_patch` is in `feature_graph`, since it places a nested feature.
use super::{
    DecodeError, Object,
    block_feature::FeatureBlockBindings,
    block_predicate::PredicateBlockResolver,
    feature::{FeatureError, FeatureWorld},
    feature_graph::FeatureExecutionError,
    number_text, optional,
    placement::PlacementContext,
    required,
    state_provider::BlockStateProvider,
    value_provider::IntProvider,
};
use crate::{heightmap::HeightmapType, nbt::Tag, registry::BlockStateId};
use horizon_core::{
    geometry::Direction,
    random::{InvalidBound, RandomSource},
};
use std::{collections::BTreeSet, sync::Arc};

type Result<T, E> = std::result::Result<T, FeatureExecutionError<E>>;

#[derive(Clone, Debug)]
pub enum Feature1215 {
    /// SeagrassFeature.
    Seagrass { probability: f64 },
    /// KelpFeature.
    Kelp,
    /// SeaPickleFeature.
    SeaPickle { count: IntProvider },
    /// CoralTreeFeature, CoralClawFeature, CoralMushroomFeature.
    Coral(CoralShape),
    /// TwistingVinesFeature.
    TwistingVines {
        spread_width: i32,
        spread_height: i32,
        max_height: i32,
    },
    /// WeepingVinesFeature.
    WeepingVines,
    /// NetherForestVegetationFeature.
    NetherForestVegetation {
        provider: BlockStateProvider,
        spread_width: i32,
        spread_height: i32,
    },
    /// GlowstoneFeature.
    Glowstone,
    /// BasaltColumnsFeature.
    BasaltColumns {
        reach: IntProvider,
        height: IntProvider,
    },
    /// BasaltPillarFeature.
    BasaltPillar,
    /// DesertWellFeature.
    DesertWell,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoralShape {
    Tree,
    Claw,
    Mushroom,
}
#[derive(Clone, Debug)]
pub struct LegacyFeature {
    kind: Feature1215,
    blocks: Arc<Blocks>,
}

/// The blocks these features test and place.
#[derive(Debug)]
pub(crate) struct Blocks {
    air: [BlockStateId; 3],
    water: Arc<BTreeSet<BlockStateId>>,
    water_source: BlockStateId,
    seagrass: BlockStateId,
    tall_seagrass: [BlockStateId; 2],
    kelp: Arc<BTreeSet<BlockStateId>>,
    /// KelpBlock.AGE 20..=23.
    kelp_aged: [BlockStateId; 4],
    kelp_plant: BlockStateId,
    /// SeaPickleBlock.PICKLES 1..=4 (waterlogged).
    sea_pickles: [BlockStateId; 4],
    /// Tags `coral_blocks`, `corals`, `wall_corals` in their order: default states.
    coral_blocks: Vec<BlockStateId>,
    corals: Vec<BlockStateId>,
    /// Each wall coral facing north, south, west, east.
    wall_corals: Vec<[BlockStateId; 4]>,
    coral_tag: Arc<BTreeSet<BlockStateId>>,
    /// AGE 17..=25.
    twisting_vines: [BlockStateId; 9],
    twisting_vines_plant: BlockStateId,
    weeping_vines: [BlockStateId; 9],
    weeping_vines_plant: BlockStateId,
    netherrack: Arc<BTreeSet<BlockStateId>>,
    warped_nylium: Arc<BTreeSet<BlockStateId>>,
    warped_wart_block: Arc<BTreeSet<BlockStateId>>,
    nether_wart_block: Arc<BTreeSet<BlockStateId>>,
    nether_wart_default: BlockStateId,
    nylium: Arc<BTreeSet<BlockStateId>>,
    basalt: Arc<BTreeSet<BlockStateId>>,
    basalt_default: BlockStateId,
    blackstone: Arc<BTreeSet<BlockStateId>>,
    glowstone: Arc<BTreeSet<BlockStateId>>,
    glowstone_default: BlockStateId,
    lava: Arc<BTreeSet<BlockStateId>>,
    /// BasaltColumnsFeature.CANNOT_PLACE_ON.
    basalt_cannot_place_on: BTreeSet<BlockStateId>,
    sand: Arc<BTreeSet<BlockStateId>>,
    sand_default: BlockStateId,
    sandstone: BlockStateId,
    sandstone_slab: BlockStateId,
    suspicious_sand: BlockStateId,
}
const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];
impl Blocks {
    pub(crate) fn new(
        bindings: &FeatureBlockBindings<'_>,
    ) -> std::result::Result<Self, DecodeError> {
        let state = |name: &str, properties: &[(&str, String)]| {
            let properties: serde_json::Map<String, serde_json::Value> = properties
                .iter()
                .map(|(k, v)| ((*k).to_owned(), serde_json::Value::from(v.as_str())))
                .collect();
            let json = serde_json::json!({"id": name, "properties": properties}).to_string();
            bindings
                .codec
                .decode(&json, false)
                .map_err(|e| DecodeError::Registry(format!("{name}: {e}")))
        };
        let default = |name: &str| state(name, &[]);
        let set = |name: &str| bindings.predicate_block_set(&format!("\"{name}\""));
        let values = |name: &str, property: &str, range: std::ops::RangeInclusive<i32>| {
            range
                .map(|v| state(name, &[(property, v.to_string())]))
                .collect::<std::result::Result<Vec<_>, DecodeError>>()
        };
        let ordered = |tag: &str| -> std::result::Result<Vec<String>, DecodeError> {
            bindings
                .tags
                .ordered(tag)
                .map(<[String]>::to_vec)
                .ok_or_else(|| DecodeError::Registry(format!("unknown block tag {tag}")))
        };
        let mut wall_corals = Vec::new();
        for name in ordered("minecraft:wall_corals")? {
            let mut facing = [BlockStateId(0); 4];
            for (slot, direction) in ["north", "south", "west", "east"].into_iter().enumerate() {
                facing[slot] = state(&name, &[("facing", direction.to_owned())])?;
            }
            wall_corals.push(facing);
        }
        let mut basalt_cannot_place_on = BTreeSet::new();
        for name in [
            "lava",
            "bedrock",
            "magma_block",
            "soul_sand",
            "nether_bricks",
            "nether_brick_fence",
            "nether_brick_stairs",
            "nether_wart",
            "chest",
            "spawner",
        ] {
            basalt_cannot_place_on.extend(set(&format!("minecraft:{name}"))?.iter().copied());
        }
        let tag = |name: &str| {
            bindings
                .tags
                .get(name)
                .cloned()
                .ok_or_else(|| DecodeError::Registry(format!("unknown block tag {name}")))
        };
        Ok(Self {
            air: bindings.air,
            water: set("minecraft:water")?,
            water_source: default("minecraft:water")?,
            seagrass: default("minecraft:seagrass")?,
            tall_seagrass: [
                default("minecraft:tall_seagrass")?,
                state("minecraft:tall_seagrass", &[("half", "upper".to_owned())])?,
            ],
            kelp: set("minecraft:kelp")?,
            kelp_aged: values("minecraft:kelp", "age", 20..=23)?
                .try_into()
                .unwrap(),
            kelp_plant: default("minecraft:kelp_plant")?,
            sea_pickles: values("minecraft:sea_pickle", "pickles", 1..=4)?
                .try_into()
                .unwrap(),
            coral_blocks: ordered("minecraft:coral_blocks")?
                .iter()
                .map(|n| default(n))
                .collect::<std::result::Result<_, _>>()?,
            corals: ordered("minecraft:corals")?
                .iter()
                .map(|n| default(n))
                .collect::<std::result::Result<_, _>>()?,
            wall_corals,
            coral_tag: tag("minecraft:corals")?,
            twisting_vines: values("minecraft:twisting_vines", "age", 17..=25)?
                .try_into()
                .unwrap(),
            twisting_vines_plant: default("minecraft:twisting_vines_plant")?,
            weeping_vines: values("minecraft:weeping_vines", "age", 17..=25)?
                .try_into()
                .unwrap(),
            weeping_vines_plant: default("minecraft:weeping_vines_plant")?,
            netherrack: set("minecraft:netherrack")?,
            warped_nylium: set("minecraft:warped_nylium")?,
            warped_wart_block: set("minecraft:warped_wart_block")?,
            nether_wart_block: set("minecraft:nether_wart_block")?,
            nether_wart_default: default("minecraft:nether_wart_block")?,
            nylium: tag("minecraft:nylium")?,
            basalt: set("minecraft:basalt")?,
            basalt_default: default("minecraft:basalt")?,
            blackstone: set("minecraft:blackstone")?,
            glowstone: set("minecraft:glowstone")?,
            glowstone_default: default("minecraft:glowstone")?,
            lava: set("minecraft:lava")?,
            basalt_cannot_place_on,
            sand: set("minecraft:sand")?,
            sand_default: default("minecraft:sand")?,
            sandstone: default("minecraft:sandstone")?,
            sandstone_slab: default("minecraft:sandstone_slab")?,
            suspicious_sand: default("minecraft:suspicious_sand")?,
        })
    }
    fn is_air(&self, state: BlockStateId) -> bool {
        self.air.contains(&state)
    }
}

fn world_error<E>(e: E) -> FeatureExecutionError<E> {
    FeatureExecutionError::Basic(FeatureError::World(e))
}
/// Mth.nextInt(random, min, max).
fn next_int(
    random: &mut impl RandomSource,
    min: i32,
    max: i32,
) -> std::result::Result<i32, InvalidBound> {
    if min >= max {
        Ok(min)
    } else {
        Ok(random.next_int_bound(max - min + 1)? + min)
    }
}
/// `nextInt(n) - nextInt(n)`.
fn spread(random: &mut impl RandomSource, n: i32) -> std::result::Result<i32, InvalidBound> {
    Ok(random.next_int_bound(n)? - random.next_int_bound(n)?)
}
fn add(p: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [
        p[0].wrapping_add(d[0]),
        p[1].wrapping_add(d[1]),
        p[2].wrapping_add(d[2]),
    ]
}
fn step(p: [i32; 3], direction: Direction) -> [i32; 3] {
    add(p, direction.normal())
}
fn small_int(
    raw: &serde_json::value::RawValue,
    name: &'static str,
    low: i32,
    high: i32,
) -> std::result::Result<i32, DecodeError> {
    super::int_range(raw, name, low, high)
}

impl LegacyFeature {
    /// The 1.21.5 feature `kind`, if it is one of these.
    pub(crate) fn decode(
        kind: &str,
        json: &str,
        depth: usize,
        remaining: &mut usize,
        bindings: &FeatureBlockBindings<'_>,
    ) -> Option<std::result::Result<Self, DecodeError>> {
        let mut decode = || -> std::result::Result<Feature1215, DecodeError> {
            let object: Object = serde_json::from_str(json)?;
            Ok(match kind {
                "minecraft:seagrass" => Feature1215::Seagrass {
                    probability: number_text(required(&object, "probability")?)?
                        .parse::<f64>()
                        .map_err(|_| DecodeError::Field("seagrass probability"))?
                        as f32 as f64,
                },
                "minecraft:kelp" => Feature1215::Kelp,
                "minecraft:sea_pickle" => Feature1215::SeaPickle {
                    count: IntProvider::decode_bounded(
                        required(&object, "count")?,
                        depth + 1,
                        remaining,
                        0,
                        256,
                    )?,
                },
                "minecraft:coral_tree" => Feature1215::Coral(CoralShape::Tree),
                "minecraft:coral_claw" => Feature1215::Coral(CoralShape::Claw),
                "minecraft:coral_mushroom" => Feature1215::Coral(CoralShape::Mushroom),
                "minecraft:twisting_vines" => Feature1215::TwistingVines {
                    spread_width: small_int(
                        required(&object, "spread_width")?,
                        "spread_width",
                        1,
                        i32::MAX,
                    )?,
                    spread_height: small_int(
                        required(&object, "spread_height")?,
                        "spread_height",
                        1,
                        i32::MAX,
                    )?,
                    max_height: small_int(
                        required(&object, "max_height")?,
                        "max_height",
                        1,
                        i32::MAX,
                    )?,
                },
                "minecraft:weeping_vines" => Feature1215::WeepingVines,
                "minecraft:nether_forest_vegetation" => {
                    let (providers, catalog, _) = bindings
                        .simple_blocks
                        .as_ref()
                        .ok_or(DecodeError::Field("nether vegetation provider bindings"))?;
                    Feature1215::NetherForestVegetation {
                        provider: catalog.provider_with_budget(
                            required(&object, "state_provider")?.get(),
                            providers,
                            depth + 1,
                            remaining,
                        )?,
                        spread_width: small_int(
                            required(&object, "spread_width")?,
                            "spread_width",
                            1,
                            i32::MAX,
                        )?,
                        spread_height: small_int(
                            required(&object, "spread_height")?,
                            "spread_height",
                            1,
                            i32::MAX,
                        )?,
                    }
                }
                "minecraft:glowstone_blob" => Feature1215::Glowstone,
                "minecraft:basalt_columns" => Feature1215::BasaltColumns {
                    reach: IntProvider::decode_bounded(
                        required(&object, "reach")?,
                        depth + 1,
                        remaining,
                        0,
                        3,
                    )?,
                    height: IntProvider::decode_bounded(
                        required(&object, "height")?,
                        depth + 1,
                        remaining,
                        1,
                        10,
                    )?,
                },
                "minecraft:basalt_pillar" => Feature1215::BasaltPillar,
                "minecraft:desert_well" => Feature1215::DesertWell,
                _ => return Err(DecodeError::Field("1.21.5 feature type")),
            })
        };
        let known = matches!(
            kind,
            "minecraft:seagrass"
                | "minecraft:kelp"
                | "minecraft:sea_pickle"
                | "minecraft:coral_mushroom"
                | "minecraft:twisting_vines"
                | "minecraft:weeping_vines"
                | "minecraft:nether_forest_vegetation"
                | "minecraft:glowstone_blob"
                | "minecraft:basalt_columns"
                | "minecraft:basalt_pillar"
                | "minecraft:desert_well"
        ) || (matches!(kind, "minecraft:coral_tree" | "minecraft:coral_claw")
            // 26.3's coral types carry the block feature they grow.
            && serde_json::from_str::<Object>(json)
                .is_ok_and(|object| optional(&object, "feature").is_none()));
        if !known {
            return None;
        }
        Some(decode().and_then(|kind| {
            Ok(Self {
                kind,
                blocks: bindings.blocks_1215()?,
            })
        }))
    }

    pub fn place<W: FeatureWorld + PlacementContext, R: RandomSource>(
        &self,
        world: &mut W,
        random: &mut R,
        origin: [i32; 3],
    ) -> Result<bool, W::Error> {
        let b = &*self.blocks;
        match &self.kind {
            Feature1215::Seagrass { probability } => {
                let dx = spread(random, 8)?;
                let dz = spread(random, 8)?;
                let (x, z) = (origin[0].wrapping_add(dx), origin[2].wrapping_add(dz));
                let y = world
                    .height(HeightmapType::OceanFloor, x, z)
                    .map_err(FeatureExecutionError::Query)?;
                let at = [x, y, z];
                if !b.water.contains(&world.block(at).map_err(world_error)?) {
                    return Ok(false);
                }
                let tall = random.next_double() < *probability;
                let state = if tall { b.tall_seagrass[0] } else { b.seagrass };
                if !world
                    .block_survives(state, at)
                    .map_err(FeatureExecutionError::Query)?
                {
                    return Ok(false);
                }
                if tall {
                    let above = step(at, Direction::Up);
                    if b.water.contains(&world.block(above).map_err(world_error)?) {
                        world.set_block(at, state, 2).map_err(world_error)?;
                        world
                            .set_block(above, b.tall_seagrass[1], 2)
                            .map_err(world_error)?;
                    }
                } else {
                    world.set_block(at, state, 2).map_err(world_error)?;
                }
                Ok(true)
            }
            Feature1215::Kelp => {
                let y = world
                    .height(HeightmapType::OceanFloor, origin[0], origin[2])
                    .map_err(FeatureExecutionError::Query)?;
                let mut at = [origin[0], y, origin[2]];
                let mut placed = 0;
                if !b.water.contains(&world.block(at).map_err(world_error)?) {
                    return Ok(false);
                }
                let height = 1 + random.next_int_bound(10)?;
                for i in 0..=height {
                    let water_here = b.water.contains(&world.block(at).map_err(world_error)?)
                        && b.water
                            .contains(&world.block(step(at, Direction::Up)).map_err(world_error)?)
                        && world
                            .block_survives(b.kelp_plant, at)
                            .map_err(FeatureExecutionError::Query)?;
                    if water_here {
                        if i == height {
                            let age = b.kelp_aged[random.next_int_bound(4)? as usize];
                            world.set_block(at, age, 2).map_err(world_error)?;
                            placed += 1;
                        } else {
                            world.set_block(at, b.kelp_plant, 2).map_err(world_error)?;
                        }
                    } else if i > 0 {
                        let below = step(at, Direction::Down);
                        if world
                            .block_survives(b.kelp_aged[0], below)
                            .map_err(FeatureExecutionError::Query)?
                            && !b.kelp.contains(
                                &world
                                    .block(step(below, Direction::Down))
                                    .map_err(world_error)?,
                            )
                        {
                            let age = b.kelp_aged[random.next_int_bound(4)? as usize];
                            world.set_block(below, age, 2).map_err(world_error)?;
                            placed += 1;
                        }
                        break;
                    }
                    at = step(at, Direction::Up);
                }
                Ok(placed > 0)
            }
            Feature1215::SeaPickle { count } => {
                let count = count.sample(random)?;
                let mut placed = 0;
                for _ in 0..count {
                    let dx = spread(random, 8)?;
                    let dz = spread(random, 8)?;
                    let (x, z) = (origin[0].wrapping_add(dx), origin[2].wrapping_add(dz));
                    let y = world
                        .height(HeightmapType::OceanFloor, x, z)
                        .map_err(FeatureExecutionError::Query)?;
                    let at = [x, y, z];
                    let state = b.sea_pickles[random.next_int_bound(4)? as usize];
                    if b.water.contains(&world.block(at).map_err(world_error)?)
                        && world
                            .block_survives(state, at)
                            .map_err(FeatureExecutionError::Query)?
                    {
                        world.set_block(at, state, 2).map_err(world_error)?;
                        placed += 1;
                    }
                }
                Ok(placed > 0)
            }
            Feature1215::Coral(shape) => {
                // CoralFeature: a random block of the coral_blocks tag.
                if b.coral_blocks.is_empty() {
                    return Ok(false);
                }
                let block =
                    b.coral_blocks[random.next_int_bound(b.coral_blocks.len() as i32)? as usize];
                match shape {
                    CoralShape::Tree => coral_tree(b, world, random, origin, block),
                    CoralShape::Claw => coral_claw(b, world, random, origin, block),
                    CoralShape::Mushroom => coral_mushroom(b, world, random, origin, block),
                }
            }
            Feature1215::TwistingVines {
                spread_width,
                spread_height,
                max_height,
            } => {
                if self.twisting_invalid(world, origin)? {
                    return Ok(false);
                }
                let (w, h) = (*spread_width, *spread_height);
                for _ in 0..w.wrapping_mul(w) {
                    let dx = next_int(random, -w, w)?;
                    let dy = next_int(random, -h, h)?;
                    let dz = next_int(random, -w, w)?;
                    let mut at = add(origin, [dx, dy, dz]);
                    // findFirstAirBlockAboveGround
                    let found = loop {
                        at = step(at, Direction::Down);
                        if world
                            .outside_build_height(at[1])
                            .map_err(FeatureExecutionError::Query)?
                        {
                            break false;
                        }
                        if !b.is_air(world.block(at).map_err(world_error)?) {
                            at = step(at, Direction::Up);
                            break true;
                        }
                    };
                    if found && !self.twisting_invalid(world, at)? {
                        let mut length = next_int(random, 1, *max_height)?;
                        if random.next_int_bound(6)? == 0 {
                            length *= 2;
                        }
                        if random.next_int_bound(5)? == 0 {
                            length = 1;
                        }
                        // placeWeepingVinesColumn (TwistingVinesFeature's, growing up)
                        for i in 1..=length {
                            if b.is_air(world.block(at).map_err(world_error)?) {
                                if i == length
                                    || !b.is_air(
                                        world
                                            .block(step(at, Direction::Up))
                                            .map_err(world_error)?,
                                    )
                                {
                                    let age = next_int(random, 17, 25)?;
                                    world
                                        .set_block(at, b.twisting_vines[(age - 17) as usize], 2)
                                        .map_err(world_error)?;
                                    break;
                                }
                                world
                                    .set_block(at, b.twisting_vines_plant, 2)
                                    .map_err(world_error)?;
                            }
                            at = step(at, Direction::Up);
                        }
                    }
                }
                Ok(true)
            }
            Feature1215::WeepingVines => {
                if !b.is_air(world.block(origin).map_err(world_error)?) {
                    return Ok(false);
                }
                let above = world
                    .block(step(origin, Direction::Up))
                    .map_err(world_error)?;
                if !b.netherrack.contains(&above) && !b.nether_wart_block.contains(&above) {
                    return Ok(false);
                }
                // placeRoofNetherWart
                world
                    .set_block(origin, b.nether_wart_default, 2)
                    .map_err(world_error)?;
                for _ in 0..200 {
                    let dx = spread(random, 6)?;
                    let dy = random.next_int_bound(2)? - random.next_int_bound(5)?;
                    let dz = spread(random, 6)?;
                    let at = add(origin, [dx, dy, dz]);
                    if !b.is_air(world.block(at).map_err(world_error)?) {
                        continue;
                    }
                    let mut count = 0;
                    for direction in Direction::ALL {
                        let state = world.block(step(at, direction)).map_err(world_error)?;
                        if b.netherrack.contains(&state) || b.nether_wart_block.contains(&state) {
                            count += 1;
                        }
                        if count > 1 {
                            break;
                        }
                    }
                    if count == 1 {
                        world
                            .set_block(at, b.nether_wart_default, 2)
                            .map_err(world_error)?;
                    }
                }
                // placeRoofWeepingVines
                for _ in 0..100 {
                    let dx = spread(random, 8)?;
                    let dy = random.next_int_bound(2)? - random.next_int_bound(7)?;
                    let dz = spread(random, 8)?;
                    let mut at = add(origin, [dx, dy, dz]);
                    if !b.is_air(world.block(at).map_err(world_error)?) {
                        continue;
                    }
                    let above = world.block(step(at, Direction::Up)).map_err(world_error)?;
                    if !b.netherrack.contains(&above) && !b.nether_wart_block.contains(&above) {
                        continue;
                    }
                    let mut length = next_int(random, 1, 8)?;
                    if random.next_int_bound(6)? == 0 {
                        length *= 2;
                    }
                    if random.next_int_bound(5)? == 0 {
                        length = 1;
                    }
                    for i in 0..=length {
                        if b.is_air(world.block(at).map_err(world_error)?) {
                            if i == length
                                || !b.is_air(
                                    world
                                        .block(step(at, Direction::Down))
                                        .map_err(world_error)?,
                                )
                            {
                                let age = next_int(random, 17, 25)?;
                                world
                                    .set_block(at, b.weeping_vines[(age - 17) as usize], 2)
                                    .map_err(world_error)?;
                                break;
                            }
                            world
                                .set_block(at, b.weeping_vines_plant, 2)
                                .map_err(world_error)?;
                        }
                        at = step(at, Direction::Down);
                    }
                }
                Ok(true)
            }
            Feature1215::NetherForestVegetation {
                provider,
                spread_width,
                spread_height,
            } => {
                let below = world
                    .block(step(origin, Direction::Down))
                    .map_err(world_error)?;
                if !b.nylium.contains(&below) {
                    return Ok(false);
                }
                let min_y = world.min_y().map_err(FeatureExecutionError::Query)?;
                let max_y = world.max_y().map_err(FeatureExecutionError::Query)?;
                if origin[1] < min_y + 1 || origin[1] + 1 > max_y {
                    return Ok(false);
                }
                let (w, h) = (*spread_width, *spread_height);
                let mut placed = 0;
                for _ in 0..w.wrapping_mul(w) {
                    let dx = spread(random, w)?;
                    let dy = spread(random, h)?;
                    let dz = spread(random, w)?;
                    let at = add(origin, [dx, dy, dz]);
                    let state = provider
                        .get_state(world, random, at)
                        .map_err(FeatureExecutionError::Provider)?;
                    if b.is_air(world.block(at).map_err(world_error)?)
                        && at[1] > min_y
                        && world
                            .block_survives(state, at)
                            .map_err(FeatureExecutionError::Query)?
                    {
                        world.set_block(at, state, 2).map_err(world_error)?;
                        placed += 1;
                    }
                }
                Ok(placed > 0)
            }
            Feature1215::Glowstone => {
                if !b.is_air(world.block(origin).map_err(world_error)?) {
                    return Ok(false);
                }
                let above = world
                    .block(step(origin, Direction::Up))
                    .map_err(world_error)?;
                if !b.netherrack.contains(&above)
                    && !b.basalt.contains(&above)
                    && !b.blackstone.contains(&above)
                {
                    return Ok(false);
                }
                world
                    .set_block(origin, b.glowstone_default, 2)
                    .map_err(world_error)?;
                for _ in 0..1500 {
                    let dx = spread(random, 8)?;
                    let dy = -random.next_int_bound(12)?;
                    let dz = spread(random, 8)?;
                    let at = add(origin, [dx, dy, dz]);
                    if !b.is_air(world.block(at).map_err(world_error)?) {
                        continue;
                    }
                    let mut count = 0;
                    for direction in Direction::ALL {
                        if b.glowstone
                            .contains(&world.block(step(at, direction)).map_err(world_error)?)
                        {
                            count += 1;
                        }
                        if count > 1 {
                            break;
                        }
                    }
                    if count == 1 {
                        world
                            .set_block(at, b.glowstone_default, 2)
                            .map_err(world_error)?;
                    }
                }
                Ok(true)
            }
            Feature1215::BasaltColumns { reach, height } => {
                basalt_columns(b, world, random, origin, reach, height)
            }
            Feature1215::BasaltPillar => basalt_pillar(b, world, random, origin),
            Feature1215::DesertWell => desert_well(b, world, random, origin),
        }
    }

    /// TwistingVinesFeature.isInvalidPlacementLocation.
    fn twisting_invalid<W: FeatureWorld + PlacementContext>(
        &self,
        world: &mut W,
        at: [i32; 3],
    ) -> Result<bool, W::Error> {
        let b = &*self.blocks;
        if !b.is_air(world.block(at).map_err(world_error)?) {
            return Ok(true);
        }
        let below = world
            .block(step(at, Direction::Down))
            .map_err(world_error)?;
        Ok(!b.netherrack.contains(&below)
            && !b.warped_nylium.contains(&below)
            && !b.warped_wart_block.contains(&below))
    }
}

/// CoralFeature.placeCoralBlock.
fn place_coral_block<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    at: [i32; 3],
    block: BlockStateId,
) -> Result<bool, W::Error> {
    let above = step(at, Direction::Up);
    let here = world.block(at).map_err(world_error)?;
    if !(b.water.contains(&here) || b.coral_tag.contains(&here))
        || !b.water.contains(&world.block(above).map_err(world_error)?)
    {
        return Ok(false);
    }
    world.set_block(at, block, 3).map_err(world_error)?;
    if random.next_float() < 0.25 {
        if !b.corals.is_empty() {
            let coral = b.corals[random.next_int_bound(b.corals.len() as i32)? as usize];
            world.set_block(above, coral, 2).map_err(world_error)?;
        }
    } else if random.next_float() < 0.05 {
        let pickle = b.sea_pickles[random.next_int_bound(4)? as usize];
        world.set_block(above, pickle, 2).map_err(world_error)?;
    }
    for direction in HORIZONTAL {
        if random.next_float() < 0.2 {
            let side = step(at, direction);
            if b.water.contains(&world.block(side).map_err(world_error)?)
                && !b.wall_corals.is_empty()
            {
                let wall =
                    &b.wall_corals[random.next_int_bound(b.wall_corals.len() as i32)? as usize];
                let index = match direction {
                    Direction::North => 0,
                    Direction::South => 1,
                    Direction::West => 2,
                    _ => 3,
                };
                world.set_block(side, wall[index], 2).map_err(world_error)?;
            }
        }
    }
    Ok(true)
}

/// Direction.Plane.HORIZONTAL.shuffledCopy / Util.toShuffledList: Fisher-Yates from the end.
fn shuffle<T>(
    items: &mut [T],
    random: &mut impl RandomSource,
) -> std::result::Result<(), InvalidBound> {
    for i in (1..items.len()).rev() {
        let j = random.next_int_bound(i as i32 + 1)? as usize;
        items.swap(i, j);
    }
    Ok(())
}

fn clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        other => other,
    }
}
fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::East => Direction::West,
        Direction::West => Direction::East,
        Direction::Up => Direction::Down,
        Direction::Down => Direction::Up,
    }
}

/// CoralTreeFeature.placeFeature.
fn coral_tree<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    origin: [i32; 3],
    block: BlockStateId,
) -> Result<bool, W::Error> {
    let mut at = origin;
    let trunk = random.next_int_bound(3)? + 1;
    for _ in 0..trunk {
        if !place_coral_block(b, world, random, at, block)? {
            return Ok(true);
        }
        at = step(at, Direction::Up);
    }
    let top = at;
    let branches = random.next_int_bound(3)? + 2;
    let mut directions = HORIZONTAL;
    shuffle(&mut directions, random)?;
    for &direction in &directions[..branches as usize] {
        at = step(top, direction);
        let length = random.next_int_bound(5)? + 2;
        let mut run = 0;
        let mut i = 0;
        while i < length && place_coral_block(b, world, random, at, block)? {
            run += 1;
            at = step(at, Direction::Up);
            if i == 0 || run >= 2 && random.next_float() < 0.25 {
                at = step(at, direction);
                run = 0;
            }
            i += 1;
        }
    }
    Ok(true)
}

/// CoralClawFeature.placeFeature.
fn coral_claw<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    origin: [i32; 3],
    block: BlockStateId,
) -> Result<bool, W::Error> {
    if !place_coral_block(b, world, random, origin, block)? {
        return Ok(false);
    }
    // Plane.HORIZONTAL.getRandomDirection: Util.getRandom(faces, random).
    let facing = HORIZONTAL[random.next_int_bound(4)? as usize];
    let arms = random.next_int_bound(2)? + 2;
    let mut directions = [facing, clockwise(facing), opposite(clockwise(facing))];
    shuffle(&mut directions, random)?;
    for &direction in &directions[..arms as usize] {
        let mut at = origin;
        let reach = random.next_int_bound(2)? + 1;
        at = step(at, direction);
        let (heading, length) = if direction == facing {
            (facing, random.next_int_bound(3)? + 2)
        } else {
            at = step(at, Direction::Up);
            let choices = [direction, Direction::Up];
            let heading = choices[random.next_int_bound(2)? as usize];
            (heading, random.next_int_bound(3)? + 3)
        };
        let mut i = 0;
        while i < reach && place_coral_block(b, world, random, at, block)? {
            at = step(at, heading);
            i += 1;
        }
        at = step(at, opposite(heading));
        at = step(at, Direction::Up);
        for _ in 0..length {
            at = step(at, facing);
            if !place_coral_block(b, world, random, at, block)? {
                break;
            }
            if random.next_float() < 0.25 {
                at = step(at, Direction::Up);
            }
        }
    }
    Ok(true)
}

/// CoralMushroomFeature.placeFeature.
fn coral_mushroom<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    origin: [i32; 3],
    block: BlockStateId,
) -> Result<bool, W::Error> {
    let height = random.next_int_bound(3)? + 3;
    let width_x = random.next_int_bound(3)? + 3;
    let width_z = random.next_int_bound(3)? + 3;
    let sink = random.next_int_bound(3)? + 1;
    for x in 0..=width_x {
        for y in 0..=height {
            for z in 0..=width_z {
                let at = [
                    origin[0].wrapping_add(x),
                    origin[1].wrapping_add(y).wrapping_sub(sink),
                    origin[2].wrapping_add(z),
                ];
                let x_edge = x == 0 || x == width_x;
                let y_edge = y == 0 || y == height;
                let z_edge = z == 0 || z == width_z;
                if (!x_edge || !y_edge)
                    && (!z_edge || !y_edge)
                    && (!x_edge || !z_edge)
                    && (x_edge || y_edge || z_edge)
                    && random.next_float() >= 0.1
                {
                    place_coral_block(b, world, random, at, block)?;
                }
            }
        }
    }
    Ok(true)
}

/// BasaltColumnsFeature.
fn basalt_columns<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    origin: [i32; 3],
    reach: &IntProvider,
    height: &IntProvider,
) -> Result<bool, W::Error> {
    // chunkGenerator().getSeaLevel()
    let sea = world.sea_level().map_err(FeatureExecutionError::Query)?;
    if !basalt_can_place_at(b, world, sea, origin)? {
        return Ok(false);
    }
    let size = height.sample(random)?;
    let clustered = random.next_float() < 0.9;
    let radius = size.min(if clustered { 5 } else { 8 });
    let count = if clustered { 50 } else { 15 };
    let mut placed = false;
    // BlockPos.randomBetweenClosed: each position is drawn as the iteration reaches it.
    let width = radius * 2 + 1;
    for _ in 0..count {
        let x = origin[0] - radius + random.next_int_bound(width)?;
        let y = origin[1] + random.next_int_bound(1)?;
        let z = origin[2] - radius + random.next_int_bound(width)?;
        let at = [x, y, z];
        let column = size - manhattan(at, origin);
        if column >= 0 {
            let reach = reach.sample(random)?;
            placed |= basalt_column(b, world, sea, at, column, reach)?;
        }
    }
    Ok(placed)
}
fn manhattan(a: [i32; 3], b: [i32; 3]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}
fn basalt_column<W: FeatureWorld + PlacementContext>(
    b: &Blocks,
    world: &mut W,
    sea: i32,
    center: [i32; 3],
    height: i32,
    reach: i32,
) -> Result<bool, W::Error> {
    let mut placed = false;
    // BlockPos.betweenClosed: x fastest, then y, then z.
    for z in center[2] - reach..=center[2] + reach {
        for x in center[0] - reach..=center[0] + reach {
            let at = [x, center[1], z];
            let distance = manhattan(at, center);
            let start = if basalt_air_or_lava_ocean(b, world, sea, at)? {
                basalt_find_surface(b, world, sea, at, distance)?
            } else {
                basalt_find_air(b, world, at, distance)?
            };
            let Some(mut cursor) = start else {
                continue;
            };
            let mut remaining = height - distance / 2;
            while remaining >= 0 {
                if basalt_air_or_lava_ocean(b, world, sea, cursor)? {
                    world
                        .set_block(cursor, b.basalt_default, 3)
                        .map_err(world_error)?;
                    cursor = step(cursor, Direction::Up);
                    placed = true;
                } else {
                    if !b
                        .basalt
                        .contains(&world.block(cursor).map_err(world_error)?)
                    {
                        break;
                    }
                    cursor = step(cursor, Direction::Up);
                }
                remaining -= 1;
            }
        }
    }
    Ok(placed)
}
fn basalt_find_surface<W: FeatureWorld + PlacementContext>(
    b: &Blocks,
    world: &mut W,
    sea: i32,
    mut at: [i32; 3],
    mut distance: i32,
) -> Result<Option<[i32; 3]>, W::Error> {
    let min_y = world.min_y().map_err(FeatureExecutionError::Query)?;
    while at[1] > min_y + 1 && distance > 0 {
        distance -= 1;
        if basalt_can_place_at(b, world, sea, at)? {
            return Ok(Some(at));
        }
        at = step(at, Direction::Down);
    }
    Ok(None)
}
fn basalt_can_place_at<W: FeatureWorld + PlacementContext>(
    b: &Blocks,
    world: &mut W,
    sea: i32,
    at: [i32; 3],
) -> Result<bool, W::Error> {
    if !basalt_air_or_lava_ocean(b, world, sea, at)? {
        return Ok(false);
    }
    let below = world
        .block(step(at, Direction::Down))
        .map_err(world_error)?;
    Ok(!b.is_air(below) && !b.basalt_cannot_place_on.contains(&below))
}
fn basalt_find_air<W: FeatureWorld + PlacementContext>(
    b: &Blocks,
    world: &mut W,
    mut at: [i32; 3],
    mut distance: i32,
) -> Result<Option<[i32; 3]>, W::Error> {
    let max_y = world.max_y().map_err(FeatureExecutionError::Query)?;
    while at[1] <= max_y && distance > 0 {
        distance -= 1;
        let state = world.block(at).map_err(world_error)?;
        if b.basalt_cannot_place_on.contains(&state) {
            return Ok(None);
        }
        if b.is_air(state) {
            return Ok(Some(at));
        }
        at = step(at, Direction::Up);
    }
    Ok(None)
}
fn basalt_air_or_lava_ocean<W: FeatureWorld + PlacementContext>(
    b: &Blocks,
    world: &mut W,
    sea: i32,
    at: [i32; 3],
) -> Result<bool, W::Error> {
    let state = world.block(at).map_err(world_error)?;
    Ok(b.is_air(state) || b.lava.contains(&state) && at[1] <= sea)
}

/// BasaltPillarFeature.
fn basalt_pillar<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    origin: [i32; 3],
) -> Result<bool, W::Error> {
    if !b.is_air(world.block(origin).map_err(world_error)?)
        || b.is_air(
            world
                .block(step(origin, Direction::Up))
                .map_err(world_error)?,
        )
    {
        return Ok(false);
    }
    let mut at = origin;
    let mut hangs = [true; 4];
    // North, south, west, east, in that order.
    let sides = [
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];
    while b.is_air(world.block(at).map_err(world_error)?) {
        if world
            .outside_build_height(at[1])
            .map_err(FeatureExecutionError::Query)?
        {
            return Ok(true);
        }
        world
            .set_block(at, b.basalt_default, 2)
            .map_err(world_error)?;
        for (hang, side) in hangs.iter_mut().zip(sides) {
            // `hang && placeHangOff(..)`: no draw once a side stopped.
            if *hang {
                if random.next_int_bound(10)? != 0 {
                    world
                        .set_block(step(at, side), b.basalt_default, 2)
                        .map_err(world_error)?;
                } else {
                    *hang = false;
                }
            }
        }
        at = step(at, Direction::Down);
    }
    at = step(at, Direction::Up);
    for side in sides {
        if random.next_boolean() {
            world
                .set_block(step(at, side), b.basalt_default, 2)
                .map_err(world_error)?;
        }
    }
    at = step(at, Direction::Down);
    for dx in -3i32..4 {
        for dz in -3i32..4 {
            let weight = dx.abs() * dz.abs();
            if random.next_int_bound(10)? < 10 - weight {
                let mut cursor = add(at, [dx, 0, dz]);
                let mut budget = 3;
                while b.is_air(
                    world
                        .block(step(cursor, Direction::Down))
                        .map_err(world_error)?,
                ) {
                    cursor = step(cursor, Direction::Down);
                    budget -= 1;
                    if budget <= 0 {
                        break;
                    }
                }
                if !b.is_air(
                    world
                        .block(step(cursor, Direction::Down))
                        .map_err(world_error)?,
                ) {
                    world
                        .set_block(cursor, b.basalt_default, 2)
                        .map_err(world_error)?;
                }
            }
        }
    }
    Ok(true)
}

/// DesertWellFeature.
fn desert_well<W: FeatureWorld + PlacementContext, R: RandomSource>(
    b: &Blocks,
    world: &mut W,
    random: &mut R,
    origin: [i32; 3],
) -> Result<bool, W::Error> {
    let min_y = world.min_y().map_err(FeatureExecutionError::Query)?;
    let mut at = step(origin, Direction::Up);
    while b.is_air(world.block(at).map_err(world_error)?) && at[1] > min_y + 2 {
        at = step(at, Direction::Down);
    }
    if !b.sand.contains(&world.block(at).map_err(world_error)?) {
        return Ok(false);
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            if b.is_air(world.block(add(at, [dx, -1, dz])).map_err(world_error)?)
                && b.is_air(world.block(add(at, [dx, -2, dz])).map_err(world_error)?)
            {
                return Ok(false);
            }
        }
    }
    let set = |world: &mut W, p: [i32; 3], state: BlockStateId| {
        world
            .set_block(p, state, 2)
            .map(|_| ())
            .map_err(world_error)
    };
    for dy in -2..=0 {
        for dx in -2..=2 {
            for dz in -2..=2 {
                set(world, add(at, [dx, dy, dz]), b.sandstone)?;
            }
        }
    }
    set(world, at, b.water_source)?;
    for direction in HORIZONTAL {
        set(world, step(at, direction), b.water_source)?;
    }
    let below = step(at, Direction::Down);
    set(world, below, b.sand_default)?;
    for direction in HORIZONTAL {
        set(world, step(below, direction), b.sand_default)?;
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            if dx == -2 || dx == 2 || dz == -2 || dz == 2 {
                set(world, add(at, [dx, 1, dz]), b.sandstone)?;
            }
        }
    }
    for offset in [[2, 1, 0], [-2, 1, 0], [0, 1, 2], [0, 1, -2]] {
        set(world, add(at, offset), b.sandstone_slab)?;
    }
    for dx in -1..=1 {
        for dz in -1..=1 {
            let state = if dx == 0 && dz == 0 {
                b.sandstone
            } else {
                b.sandstone_slab
            };
            set(world, add(at, [dx, 4, dz]), state)?;
        }
    }
    for dy in 1..=3 {
        for (dx, dz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            set(world, add(at, [dx, dy, dz]), b.sandstone)?;
        }
    }
    let wells = [
        at,
        step(at, Direction::East),
        step(at, Direction::South),
        step(at, Direction::West),
        step(at, Direction::North),
    ];
    for depth in [1, 2] {
        let pick = wells[random.next_int_bound(5)? as usize];
        let sus = add(pick, [0, -depth, 0]);
        world
            .set_block(sus, b.suspicious_sand, 3)
            .map_err(world_error)?;
        // BrushableBlockEntity.setLootTable(DESERT_WELL_ARCHAEOLOGY, pos.asLong())
        let mut nbt = crate::nbt::Compound::new();
        nbt.insert("id".into(), Tag::String("minecraft:brushable_block".into()));
        nbt.insert(
            "LootTable".into(),
            Tag::String("minecraft:archaeology/desert_well".into()),
        );
        nbt.insert("LootTableSeed".into(), Tag::Long(block_pos_long(sus)));
        world
            .set_block_entity(sus, nbt)
            .map_err(FeatureExecutionError::Query)?;
    }
    Ok(true)
}

/// BlockPos.asLong.
fn block_pos_long(p: [i32; 3]) -> i64 {
    ((p[0] as i64 & 0x3FF_FFFF) << 38) | ((p[2] as i64 & 0x3FF_FFFF) << 12) | (p[1] as i64 & 0xFFF)
}

// ---- Raw 1.21.5 JSON to Horizon's prepared form ----
// Mirrors crates/horizon-prepare/src/worldgen1215/features.rs so probes and
// resource catalogs can decode the raw JAR/1.21.5 JSON as well as the
// prepared flat forms the game ships. Only syntax and renamed fields change.
use serde_json::{Map as JsonMap, Value as JsonValue};

fn json_object(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
    )
}
fn json_str(text: &str) -> JsonValue {
    JsonValue::String(text.to_owned())
}
fn json_tag_predicate(name: &str) -> JsonValue {
    json_object(vec![
        ("type", json_str("minecraft:matching_block_tag")),
        ("tag", json_str(name)),
    ])
}
fn json_blocks_predicate(names: &[&str]) -> JsonValue {
    json_object(vec![
        ("type", json_str("minecraft:matching_blocks")),
        (
            "blocks",
            JsonValue::Array(names.iter().map(|n| json_str(n)).collect()),
        ),
    ])
}
fn json_not(predicate: JsonValue) -> JsonValue {
    json_object(vec![
        ("type", json_str("minecraft:not")),
        ("predicate", predicate),
    ])
}
fn json_any_of(predicates: Vec<JsonValue>) -> JsonValue {
    json_object(vec![
        ("type", json_str("minecraft:any_of")),
        ("predicates", JsonValue::Array(predicates)),
    ])
}
fn json_all_of(predicates: Vec<JsonValue>) -> JsonValue {
    json_object(vec![
        ("type", json_str("minecraft:all_of")),
        ("predicates", JsonValue::Array(predicates)),
    ])
}
fn json_block_state(fields: &JsonMap<String, JsonValue>) -> Option<JsonValue> {
    if !fields.iter().all(|(k, _)| k == "Name" || k == "Properties") {
        return None;
    }
    let name = fields.get("Name")?.as_str()?;
    match fields.get("Properties") {
        Some(JsonValue::Object(properties)) if !properties.is_empty() => {
            Some(json_object(vec![
                ("id", json_str(name)),
                ("properties", JsonValue::Object(properties.clone())),
            ]))
        }
        _ => Some(json_object(vec![("id", json_str(name))])),
    }
}
fn rename_provider(fields: &mut JsonMap<String, JsonValue>) -> Option<JsonValue> {
    let kind = fields.get("type")?.as_str()?.to_owned();
    match kind.as_str() {
        "minecraft:simple_state_provider" => {
            if let Some(state) = fields.get("state") {
                return Some(state.clone());
            }
        }
        "minecraft:weighted_state_provider" => {
            fields.insert("type".into(), json_str("minecraft:weighted"));
        }
        "minecraft:noise_provider" => {
            fields.insert("type".into(), json_str("minecraft:noise"));
        }
        "minecraft:noise_threshold_provider" => {
            fields.insert("type".into(), json_str("minecraft:noise_threshold"));
        }
        "minecraft:dual_noise_provider" => {
            fields.insert("type".into(), json_str("minecraft:dual_noise"));
        }
        "minecraft:randomized_int_state_provider" => {
            fields.insert("type".into(), json_str("minecraft:randomized_int"));
        }
        "minecraft:rotated_block_provider" => {
            // RotatedBlockProvider keeps only the block and uses its default
            // state before setting the random axis.
            if let Some(JsonValue::Object(state)) = fields.get_mut("state") {
                state.remove("properties");
                state.remove("Properties");
            }
            // RotatedBlockProvider.CODEC has only `state`; other fields such as
            // a 26.3 `direction` are ignored by the codec.
            fields.remove("direction");
            fields.insert("type".into(), json_str("minecraft:rotated"));
        }
        "minecraft:random_offset" => {
            let xz = fields
                .get("xz_spread")
                .cloned()
                .unwrap_or_else(|| JsonValue::from(0));
            let y = fields
                .get("y_spread")
                .cloned()
                .unwrap_or_else(|| JsonValue::from(0));
            return Some(json_object(vec![
                ("type", json_str("minecraft:offset")),
                ("x", xz.clone()),
                ("y", y),
                ("z", xz),
            ]));
        }
        "minecraft:alter_ground" => {
            if let Some(provider) = fields.get("provider").cloned() {
                let already = provider
                    .as_object()
                    .and_then(|p| p.get("type"))
                    .and_then(JsonValue::as_str)
                    == Some("minecraft:rule_based");
                if !already {
                    fields.remove("provider");
                    let rule = json_object(vec![
                        ("type", json_str("minecraft:rule_based")),
                        (
                            "rules",
                            JsonValue::Array(vec![json_object(vec![
                                ("if_true", json_tag_predicate("minecraft:dirt")),
                                ("then", provider),
                            ])]),
                        ),
                    ]);
                    fields.insert("provider".into(), rule);
                }
            }
        }
        _ => {}
    }
    None
}
fn normalize_value(value: &mut JsonValue) {
    match value {
        JsonValue::Array(items) => items.iter_mut().for_each(normalize_value),
        JsonValue::Object(fields) => {
            for (_, field) in fields.iter_mut() {
                normalize_value(field);
            }
            if let Some(state) = json_block_state(fields) {
                *value = state;
                return;
            }
            if let Some(replacement) = rename_provider(fields) {
                *value = replacement;
            }
        }
        _ => {}
    }
}
fn take_field(fields: &mut JsonMap<String, JsonValue>, key: &str) -> Option<JsonValue> {
    fields.remove(key)
}
fn rename_field(fields: &mut JsonMap<String, JsonValue>, from: &str, to: &str) {
    if let Some(value) = fields.remove(from) {
        fields.insert(to.to_owned(), value);
    }
}
fn dripstone_blocks(fields: &mut JsonMap<String, JsonValue>) {
    fields.insert("base_block".into(), json_str("minecraft:dripstone_block"));
    fields.insert(
        "pointed_block".into(),
        json_str("minecraft:pointed_dripstone"),
    );
    fields.insert(
        "replaceable_blocks".into(),
        json_str("#minecraft:dripstone_replaceable_blocks"),
    );
}
fn feature_type(fields: &mut JsonMap<String, JsonValue>, kind: &str) {
    match kind {
        "minecraft:tree" if !fields.contains_key("below_trunk_provider") => {
            let dirt = take_field(fields, "dirt_provider")
                .unwrap_or_else(|| json_str("minecraft:dirt"));
            let force = matches!(
                take_field(fields, "force_dirt"),
                Some(JsonValue::Bool(true))
            );
            let below = if force {
                dirt
            } else {
                let kept = json_all_of(vec![
                    json_tag_predicate("minecraft:dirt"),
                    json_not(json_blocks_predicate(&[
                        "minecraft:grass_block",
                        "minecraft:mycelium",
                    ])),
                ]);
                json_object(vec![
                    ("type", json_str("minecraft:rule_based")),
                    (
                        "rules",
                        JsonValue::Array(vec![json_object(vec![
                            ("if_true", json_not(kept)),
                            ("then", dirt),
                        ])]),
                    ),
                ])
            };
            fields.insert("below_trunk_provider".into(), below);
        }
        "minecraft:lake" => {
            // 1.21.5's lake box starts at the configured origin; the prepared
            // 26.3-style implementation is centered 8 blocks back and the
            // prepare step compensates with an offset placement modifier. Raw
            // configured lakes carry no such modifier, so mark them to use the
            // unshifted 1.21.5 corner.
            if !fields.contains_key("can_place_feature") {
                fields.insert("raw_lake_origin".into(), JsonValue::Bool(true));
            }
            fields.insert(
                "can_place_feature".into(),
                json_object(vec![("type", json_str("minecraft:true"))]),
            );
            fields.insert(
                "can_replace_with_air_or_fluid".into(),
                json_not(json_tag_predicate("minecraft:features_cannot_replace")),
            );
            fields.insert(
                "can_replace_with_barrier".into(),
                json_not(json_tag_predicate("minecraft:lava_pool_stone_cannot_replace")),
            );
        }
        "minecraft:huge_red_mushroom" | "minecraft:huge_brown_mushroom" => {
            fields.insert(
                "can_place_on".into(),
                json_any_of(vec![
                    json_tag_predicate("minecraft:dirt"),
                    json_tag_predicate("minecraft:mushroom_grow_block"),
                ]),
            );
        }
        "minecraft:forest_rock" => {
            fields.insert("type".into(), json_str("minecraft:block_blob"));
            fields.insert(
                "can_place_on".into(),
                json_any_of(vec![
                    json_tag_predicate("minecraft:dirt"),
                    json_tag_predicate("minecraft:base_stone_overworld"),
                ]),
            );
        }
        "minecraft:ice_spike" => {
            fields.insert("type".into(), json_str("minecraft:spike"));
            fields.insert("state".into(), json_str("minecraft:packed_ice"));
            fields.insert(
                "can_place_on".into(),
                json_blocks_predicate(&["minecraft:snow_block"]),
            );
            fields.insert(
                "can_replace".into(),
                json_any_of(vec![
                    json_tag_predicate("minecraft:dirt"),
                    json_blocks_predicate(&["minecraft:snow_block", "minecraft:ice"]),
                ]),
            );
        }
        "minecraft:dripstone_cluster" => {
            fields.insert("type".into(), json_str("minecraft:speleothem_cluster"));
            dripstone_blocks(fields);
            rename_field(
                fields,
                "chance_of_dripstone_column_at_max_distance_from_center",
                "chance_of_speleothem_at_max_distance_from_center",
            );
            rename_field(
                fields,
                "max_distance_from_edge_affecting_chance_of_dripstone_column",
                "max_distance_from_edge_affecting_chance_of_speleothem",
            );
            rename_field(
                fields,
                "dripstone_block_layer_thickness",
                "speleothem_block_layer_thickness",
            );
        }
        "minecraft:pointed_dripstone" => {
            fields.insert("type".into(), json_str("minecraft:speleothem"));
            dripstone_blocks(fields);
            rename_field(
                fields,
                "chance_of_taller_dripstone",
                "chance_of_taller_generation",
            );
        }
        "minecraft:large_dripstone" => {
            fields.insert(
                "replaceable_blocks".into(),
                json_str("#minecraft:dripstone_replaceable_blocks"),
            );
        }
        "minecraft:root_system" => {
            fields.insert("level_test_distance".into(), JsonValue::from(0));
            fields.insert("max_level_deviation".into(), JsonValue::from(0));
        }
        "minecraft:disk" => {
            if let Some(JsonValue::Object(provider)) = fields.get_mut("state_provider") {
                if !provider.contains_key("type") {
                    provider.insert("type".into(), json_str("minecraft:rule_based"));
                }
            }
        }
        _ => {}
    }
}

/// Normalize one flattened configured feature object (already `{type, ..}`
/// with raw `config` unwrapped) to the prepared field/state/provider forms.
pub(crate) fn normalize_feature_value(
    value: &mut JsonValue,
    kind: &str,
) -> std::result::Result<(), DecodeError> {
    let JsonValue::Object(fields) = value else {
        return Err(DecodeError::Field("feature object"));
    };
    for (_, field) in fields.iter_mut() {
        normalize_value(field);
    }
    feature_type(fields, kind);
    Ok(())
}


/// Recursively normalize raw 1.21.5 feature/placed-feature resource trees to
/// the prepared flat form: configured-feature config envelopes become flat
/// feature objects, block states become `{id, properties}`, provider and
/// placement types get their prepared names, and feature-specific fields are
/// rewritten like horizon-prepare's worldgen1215 translation.
pub(crate) fn normalize_tree_value(
    value: &mut JsonValue,
) -> std::result::Result<(), DecodeError> {
    match value {
        JsonValue::Array(items) => {
            for item in items {
                normalize_tree_value(item)?;
            }
        }
        JsonValue::Object(fields) => {
            for (_, field) in fields.iter_mut() {
                normalize_tree_value(field)?;
            }
            if let Some(state) = json_block_state(fields) {
                *value = state;
                return Ok(());
            }
            let raw_feature = match (fields.get("type"), fields.get("config")) {
                (Some(JsonValue::String(kind)), Some(JsonValue::Object(config))) => {
                    Some((kind.clone(), config.clone()))
                }
                _ => None,
            };
            if let Some((kind, config)) = raw_feature {
                let mut flat = config;
                flat.insert("type".into(), JsonValue::String(kind.clone()));
                let kind = super::density::identifier(&kind)?;
                feature_type(&mut flat, &kind);
                *value = JsonValue::Object(flat);
                return Ok(());
            }
            if let Some(replacement) = rename_provider(fields) {
                *value = replacement;
            }
        }
        _ => {}
    }
    Ok(())
}
