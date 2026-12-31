//! Test transport for registry-backed noise-stage filling against vanilla doFill.
use crate::support::common::tag;
use horizon_core::{
    density::{
        Beardifier, DensitySampler, JigsawJunction, RigidPiece, SampleError, SamplerContext,
        StructureBounds, TerrainAdjustment, WorldField, WorldFields, graph::DensityCompiler,
    },
    noise::DensityVolume,
    position::ChunkPos,
    random::{LegacyRandom, PositionalRandom, RandomSource, XoroshiroRandom},
};
use horizon_world::{
    DATA_VERSION,
    heightmap::{HeightmapState, HeightmapType},
    nbt::Tag,
    registry::{BlockRegistry, BlockStateId},
    worldgen::{
        aquifer::{
            AquiferConfig, AquiferField, AquiferSamplers, DisabledAquifer, GlobalFluidPicker,
            NoiseBasedAquifer, RegistryAquiferBlockStates,
        },
        density::DensityRegistry,
        ore_veinifier::{OreVeinifier, VeinBlocks},
        overrides::adapt_native_settings,
        router::{NoiseRouter, RouterField},
        tags::TagDefinitions,
        terrain::{
            TerrainAquifer, TerrainBlockStates, TerrainChunk, TerrainVeinifier,
            fill_noise_cells_with_veinifier,
        },
    },
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::{self, Write},
    path::Path,
    sync::{Arc, Mutex},
};
#[derive(Clone, Copy)]
struct State {
    air: bool,
    air_block: bool,
    fluid: bool,
    motion: bool,
    no_leaves: bool,
}
impl HeightmapState for State {
    fn is_air(self) -> bool {
        self.air
    }
    fn is_air_block(self) -> bool {
        self.air_block
    }
    fn has_fluid(self) -> bool {
        self.fluid
    }
    fn blocks_motion_in_heightmap(self) -> bool {
        self.motion
    }
    fn blocks_motion_in_heightmap_no_leaves(self) -> bool {
        self.no_leaves
    }
}
struct Properties<'a>(&'a [State]);
impl TerrainBlockStates for Properties<'_> {
    type State = State;
    fn heightmap_state(&self, id: BlockStateId) -> State {
        self.0[id.0 as usize]
    }
}
fn n(v: &Value) -> i32 {
    v.as_i64().unwrap() as i32
}
fn structure(v: &Value) -> Beardifier {
    let bounds = |v: &Value| {
        StructureBounds::new(
            std::array::from_fn(|i| n(&v[i])),
            std::array::from_fn(|i| n(&v[i + 3])),
        )
        .unwrap()
    };
    let pieces = v["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| RigidPiece {
            bounds: bounds(&a[0]),
            ground_level_delta: n(&a[2]),
            adjustment: match a[1].as_str().unwrap() {
                "NONE" => TerrainAdjustment::None,
                "BURY" => TerrainAdjustment::Bury,
                "BEARD_THIN" => TerrainAdjustment::BeardThin,
                "BEARD_BOX" => TerrainAdjustment::BeardBox,
                "ENCAPSULATE" => TerrainAdjustment::Encapsulate,
                _ => panic!("unknown adjustment"),
            },
        })
        .collect();
    let junctions = v["junctions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| JigsawJunction {
            source_x: n(&a[0]),
            source_ground_y: n(&a[1]),
            source_z: n(&a[2]),
        })
        .collect();
    Beardifier::new(pieces, junctions, Some(bounds(&v["affected"])))
}
#[derive(Debug)]
struct ScanPreliminary {
    density: Arc<dyn DensitySampler>,
    min_y: i32,
    height: i32,
    cell_height: i32,
    cache: Mutex<HashMap<(i32, i32), i32>>,
}
impl ScanPreliminary {
    fn new(density: Arc<dyn DensitySampler>, min_y: i32, height: i32, cell_height: i32) -> Self {
        Self {
            density,
            min_y,
            height,
            cell_height,
            cache: Mutex::new(HashMap::new()),
        }
    }
}
impl DensitySampler for ScanPreliminary {
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f64, SampleError> {
        // 1.21.5 NoiseChunk.preliminarySurfaceLevel: quart-column cache then a
        // cell-height scan for the first density > 0.390625.
        let x = (position[0] >> 2) << 2;
        let z = (position[2] >> 2) << 2;
        if let Some(level) = self.cache.lock().unwrap().get(&(x, z)).copied() {
            return Ok(f64::from(level));
        }
        let mut y = self.min_y.wrapping_add(self.height);
        let mut level = i32::MAX;
        while y >= self.min_y {
            if self.density.sample_value(context, [x, y, z])? > 0.390625 {
                level = y;
                break;
            }
            y = y.wrapping_sub(self.cell_height);
            if self.cell_height <= 0 {
                break;
            }
        }
        self.cache.lock().unwrap().insert((x, z), level);
        Ok(f64::from(level))
    }
}
fn fixture<R: RandomSource + 'static>(
    f: Value,
    registry: &BlockRegistry,
    states: &[State],
    bundle: &Value,
    mut random: R,
    out: &mut impl Write,
) -> Result<(), Box<dyn std::error::Error>>
where
    R::Positional: Clone + Send + Sync,
{
    let root = random.fork_positional();
    let min = n(&f["min"]);
    let height = n(&f["height"]);
    let noise_min = n(&f["noise_min"]);
    let noise_height = n(&f["noise_height"]);
    let cx = n(&f["cx"]);
    let cz = n(&f["cz"]);
    let seed = f["seed"].as_i64().unwrap();
    let legacy = f["legacy"].as_bool().unwrap();
    let size_h = f
        .get("noise_size_horizontal")
        .and_then(Value::as_i64)
        .unwrap_or(1) as i32;
    let size_v = f
        .get("noise_size_vertical")
        .and_then(Value::as_i64)
        .unwrap_or(2) as i32;
    let cell_width = size_h.wrapping_mul(4);
    let cell_height = size_v.wrapping_mul(4);
    let volume = DensityVolume::new(
        [16, noise_height, 16],
        [cx.wrapping_shl(4), noise_min, cz.wrapping_shl(4)],
        [1; 3],
    )?;
    let mut chunk = TerrainChunk::new(
        ChunkPos { x: cx, z: cz },
        min,
        height,
        registry,
        Properties(states),
    )?;
    for a in f["initial"].as_array().unwrap() {
        chunk.set_block_raw(n(&a[0]), n(&a[1]), n(&a[2]), BlockStateId(n(&a[3]) as u32))?;
    }
    let noises: BTreeMap<String, String> = serde_json::from_value(bundle["noises"].clone())?;
    let densities: BTreeMap<String, String> = serde_json::from_value(bundle["densities"].clone())?;
    let fixture_settings = serde_json::json!({
        "aquifers_enabled": !f["aquifers"].is_null(),
        "ore_veins_enabled": f
            .get("ore_veins_enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        "noise": {
            "min_y": noise_min,
            "height": noise_height,
            "size_horizontal": size_h,
            "size_vertical": size_v,
        },
        "noise_router": f["router"].clone(),
        "surface_rule": {
            "type": "minecraft:block",
            "result_state": {"Name": "minecraft:stone"},
        },
    });
    let mut settings = BTreeMap::new();
    settings.insert("minecraft:fixture".to_owned(), fixture_settings.to_string());
    let mut rules = BTreeMap::new();
    adapt_native_settings(&mut settings, &mut rules)?;
    let adapted: Value = serde_json::from_str(&settings["minecraft:fixture"])?;
    let mut definitions = DensityRegistry::from_json(&noises, &densities)?;
    let router = NoiseRouter::from_json(&adapted["noise_router"].to_string(), &mut definitions)?;
    let aquifer_config = adapted
        .get("aquifers")
        .filter(|v| !v.is_null())
        .map(|v| AquiferConfig::from_json(&v.to_string(), &mut definitions))
        .transpose()?;
    let ore_veins = adapted
        .get("ore_veins_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let vein_roots = if ore_veins {
        let router_json = &adapted["noise_router"];
        let mut roots = Vec::with_capacity(3);
        for field in ["vein_toggle", "vein_ridged", "vein_gap"] {
            let value = router_json
                .get(field)
                .ok_or_else(|| format!("noise_router.{field}"))?;
            roots.push(value.to_string());
        }
        let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
        let ids = definitions.decode_functions(&roots)?;
        Some([ids[0], ids[1], ids[2]])
    } else {
        None
    };
    if cell_width <= 0 || cell_height <= 0 {
        return Err("noise cell size".into());
    }
    definitions.resolve_interpolated_markers(cell_width, cell_height);
    let mut compiler = DensityCompiler::new_seeded(definitions.into_graph(), seed, legacy);
    let router_samplers = router.compile(&mut compiler)?;
    let density = router_samplers.get(RouterField::FinalDensity).clone();
    let preliminary_density = router_samplers.get(RouterField::ChunkSurfaceLevel).clone();
    let preliminary: Arc<dyn DensitySampler> = Arc::new(ScanPreliminary::new(
        preliminary_density,
        noise_min,
        noise_height,
        cell_height,
    ));
    let air = registry.default_state("minecraft:air").unwrap();
    let picker = GlobalFluidPicker::new(
        n(&f["sea"]),
        BlockStateId(n(&f["fluid"]) as u32),
        registry.default_state("minecraft:lava").unwrap(),
        air,
    );
    let mut aquifer: Box<dyn TerrainAquifer> = if let Some(config) = aquifer_config {
        let samplers = config.compile(&mut compiler)?;
        let mut fields: [Arc<dyn DensitySampler>; 6] =
            std::array::from_fn(|i| samplers.get(AquiferField::ALL[i]).clone());
        fields[AquiferField::SurfaceLevel as usize] = preliminary.clone();
        Box::new(NoiseBasedAquifer::new_chunk(
            AquiferSamplers::new(fields),
            picker,
            root.from_hash_of("minecraft:aquifer").fork_positional(),
            RegistryAquiferBlockStates::new(registry)?,
            ChunkPos { x: cx, z: cz },
            noise_min,
            noise_height,
        )?)
    } else {
        Box::new(DisabledAquifer::new(picker, air))
    };
    let veinifier: Option<OreVeinifier<R::Positional>> = match vein_roots {
        Some([toggle, ridged, gap]) => {
            let toggle = compiler.get_sampler(toggle)?;
            let ridged = compiler.get_sampler(ridged)?;
            let gap = compiler.get_sampler(gap)?;
            let blocks = VeinBlocks::from_registry(registry)?;
            let mut ore_random = root.from_hash_of("minecraft:ore");
            Some(OreVeinifier::new(
                toggle,
                ridged,
                gap,
                ore_random.fork_positional(),
                blocks,
            ))
        }
        None => None,
    };
    let beard = match f.get("structure").filter(|v| !v.is_null()) {
        Some(source) => structure(source),
        None => Beardifier::new(Vec::new(), Vec::new(), None),
    };
    let mut context = SamplerContext::cached();
    context = context.with_world_fields(
        WorldFields::default().with_field(WorldField::Beardifier, Arc::new(beard)),
    );
    writeln!(out, "chunk {cx} {cz} {min} {height}")?;
    for repeat in 0..n(&f["repeats"]) {
        fill_noise_cells_with_veinifier(
            &mut chunk,
            volume,
            density.as_ref(),
            &mut context,
            aquifer.as_mut(),
            BlockStateId(n(&f["block"]) as u32),
            cell_width,
            cell_height,
            veinifier.as_ref().map(|v| v as &dyn TerrainVeinifier),
        )?;
        writeln!(
            out,
            "fill {repeat} {}",
            aquifer.should_schedule_fluid_update()
        )?;
        for section in 0..(height / 16) as usize {
            writeln!(out, "section {section}")?;
            for index in 0..4096 {
                writeln!(out, "{}", chunk.section(section).unwrap().get(index)?.0)?;
            }
        }
        for kind in [HeightmapType::OceanFloorWg, HeightmapType::WorldSurfaceWg] {
            writeln!(out, "heightmap {}", kind.name())?;
            for word in chunk.heightmap(kind).unwrap().raw_data() {
                writeln!(out, "{word:x}")?;
            }
        }
        for (section, list) in chunk.postprocessing().iter().enumerate() {
            writeln!(out, "post {section} {}", list.len())?;
            for offset in list {
                writeln!(out, "{offset}")?;
            }
        }
    }
    Ok(())
}
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = crate::args().nth(1).expect("private fixture directory");
    let dir = Path::new(&arg);
    let facts: Value = serde_json::from_str(&fs::read_to_string(dir.join("facts-server.json"))?)?;
    let bundle: Value = serde_json::from_str(&fs::read_to_string(dir.join("registries.json"))?)?;
    let registry = BlockRegistry::from_nbt(&Tag::compound([
        ("DataVersion", Tag::Int(DATA_VERSION)),
        (
            "states",
            Tag::List(
                facts["states"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| tag(&s[4]))
                    .collect(),
            ),
        ),
        ("defaults", tag(&facts["defaults"])),
    ]))?;
    let mut definitions = TagDefinitions::default();
    for (name, text) in bundle["tags"].as_object().unwrap() {
        definitions.apply_json(name, "vanilla", text.as_str().unwrap())?;
    }
    let built = definitions.build(|id, _| facts["defaults"].get(id).map(|_| id.to_owned()))?;
    assert!(built.missing.is_empty());
    let motion_tag: BTreeSet<&str> = built
        .tags
        .get("minecraft:blocks_motion_in_heightmap")
        .map(|values| values.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let no_leaves_tag: BTreeSet<&str> = built
        .tags
        .get("minecraft:blocks_motion_in_heightmap_no_leaves")
        .map(|values| values.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let states: Vec<_> = facts["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            let fields = a.as_array().unwrap();
            let name = fields[0].as_str().unwrap();
            let motion = if fields.len() >= 7 {
                fields[5].as_bool().unwrap()
            } else {
                motion_tag.contains(name)
            };
            let no_leaves = if fields.len() >= 7 {
                fields[6].as_bool().unwrap()
            } else {
                no_leaves_tag.contains(name)
            };
            State {
                air: fields[1].as_bool().unwrap(),
                air_block: name == "minecraft:air",
                fluid: fields[2].as_bool().unwrap(),
                motion,
                no_leaves,
            }
        })
        .collect();
    let mut out = io::BufWriter::new(fs::File::create(dir.join("rust.txt"))?);
    for line in fs::read_to_string(dir.join("inputs.txt"))?.lines() {
        let f: Value = serde_json::from_str(line)?;
        let seed = f["seed"].as_i64().unwrap();
        if f["legacy"].as_bool().unwrap() {
            fixture(
                f,
                &registry,
                &states,
                &bundle,
                LegacyRandom::new(seed),
                &mut out,
            )?;
        } else {
            fixture(
                f,
                &registry,
                &states,
                &bundle,
                XoroshiroRandom::new(seed),
                &mut out,
            )?;
        }
    }
    out.flush()?;
    Ok(())
}
