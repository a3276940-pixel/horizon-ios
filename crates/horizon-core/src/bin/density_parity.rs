//! 1.21.5 density differential transport over the f64 density core.
use horizon_core::{
    density::{
        Beardifier, BlendedNoise, CubicSpline, DensitySampler, EmptyBlender, EndIslandMode,
        JigsawJunction, NoiseSampler, RigidPiece, SamplerContext, SpaghettiRarity, SplinePoint,
        StructureBounds, TerrainAdjustment, TilingMode, WorldField, WorldFields,
        graph::{
            DensityCompiler, DensityGraph, FunctionId, GraphBinary, GraphNode, GraphUnary,
            MarkerKind, NoiseId,
        },
    },
    geometry::Axis,
    noise::{
        DensityVolume,
        v1215::{NoiseParameters, NormalNoise},
    },
    random::{LegacyRandom, RandomSource, XoroshiroRandom},
};
use std::error::Error;
use std::{
    io::{self, BufRead, BufWriter, Write},
    sync::Arc,
};

type DynError = Box<dyn Error>;

fn read<T: std::str::FromStr>(args: &mut std::str::SplitWhitespace<'_>) -> Result<T, DynError> {
    args.next()
        .ok_or("missing argument")?
        .parse()
        .map_err(|_| "invalid argument".into())
}

fn float32(args: &mut std::str::SplitWhitespace<'_>) -> Result<f32, DynError> {
    Ok(f32::from_bits(u32::from_str_radix(
        args.next().ok_or("missing float")?,
        16,
    )?))
}

fn double(args: &mut std::str::SplitWhitespace<'_>) -> Result<f64, DynError> {
    Ok(f64::from_bits(u64::from_str_radix(
        args.next().ok_or("missing double")?,
        16,
    )?))
}

fn bits(value: f64) -> u64 {
    if value.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        value.to_bits()
    }
}

enum Node {
    Graph {
        id: FunctionId,
    },
    Direct {
        sampler: Arc<dyn DensitySampler>,
        info: Option<(f64, f64)>,
    },
}

enum Target {
    Graph(FunctionId),
    Direct(Arc<dyn DensitySampler>),
}

struct State {
    compiler: DensityCompiler,
    nodes: Vec<Node>,
    splines: Vec<CubicSpline<FunctionId>>,
    noise_ids: Vec<NoiseId>,
    context: SamplerContext,
}

impl State {
    fn new(seed: i64, legacy: bool) -> Self {
        Self {
            compiler: DensityCompiler::new_seeded(DensityGraph::new(), seed, legacy),
            nodes: Vec::new(),
            splines: Vec::new(),
            noise_ids: Vec::new(),
            context: SamplerContext::default(),
        }
    }

    fn graph_id(&self, index: usize) -> Result<FunctionId, DynError> {
        match self.nodes.get(index) {
            Some(Node::Graph { id }) => Ok(*id),
            Some(Node::Direct { .. }) => Err("direct node has no graph id".into()),
            None => Err("unknown node id".into()),
        }
    }

    fn push_graph(&mut self, node: GraphNode) -> Result<usize, DynError> {
        let id = self.compiler.graph_mut().insert(node)?;
        self.nodes.push(Node::Graph { id });
        Ok(self.nodes.len() - 1)
    }

    fn push_direct(&mut self, sampler: Arc<dyn DensitySampler>, info: Option<(f64, f64)>) -> usize {
        self.nodes.push(Node::Direct { sampler, info });
        self.nodes.len() - 1
    }

    fn zero_const(&mut self) -> Result<FunctionId, DynError> {
        Ok(self.compiler.graph_mut().insert(GraphNode::Constant(0.0))?)
    }

    fn target(&self, index: usize) -> Result<Target, DynError> {
        match self.nodes.get(index) {
            Some(Node::Graph { id }) => Ok(Target::Graph(*id)),
            Some(Node::Direct { sampler, .. }) => Ok(Target::Direct(sampler.clone())),
            None => Err("unknown node id".into()),
        }
    }
}

fn main() -> Result<(), DynError> {
    let mut state = State::new(0, false);
    let mut out = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut args = line.split_whitespace();
        let command = args.next().ok_or("empty command")?;
        match command {
            "reset" => {
                let seed = read::<i64>(&mut args)?;
                let legacy = read::<u8>(&mut args)? != 0;
                state = State::new(seed, legacy);
                writeln!(out, "reset")?;
            }
            "noise_reg" => {
                let name = args.next().ok_or("missing noise name")?.to_owned();
                let first = read::<i32>(&mut args)?;
                let count = read::<usize>(&mut args)?;
                let mut amplitudes = Vec::with_capacity(count);
                for _ in 0..count {
                    amplitudes.push(double(&mut args)?);
                }
                let id = state
                    .compiler
                    .graph_mut()
                    .register_noise(name, NoiseParameters::new(first, amplitudes))?;
                state.noise_ids.push(id);
                writeln!(out, "noise-reg {}", state.noise_ids.len() - 1)?;
            }
            "const" => {
                let value = double(&mut args)?;
                let id = state.push_graph(GraphNode::Constant(value))?;
                writeln!(out, "create {id}")?;
            }
            "ygrad" => {
                let from = read::<i32>(&mut args)?;
                let to = read::<i32>(&mut args)?;
                let low = double(&mut args)?;
                let high = double(&mut args)?;
                let id = state.push_graph(GraphNode::Gradient {
                    axis: Axis::Y,
                    tiling: TilingMode::ClampToEdge,
                    from,
                    to,
                    low,
                    high,
                })?;
                writeln!(out, "create {id}")?;
            }
            "mapped" => {
                let kind = args.next().ok_or("missing mapped kind")?;
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let kind = match kind {
                    "abs" => GraphUnary::Abs,
                    "square" => GraphUnary::Square,
                    "cube" => GraphUnary::Cube,
                    "half_negative" => GraphUnary::HalfNegative,
                    "quarter_negative" => GraphUnary::QuarterNegative,
                    "squeeze" => GraphUnary::Squeeze,
                    _ => return Err("unknown mapped kind".into()),
                };
                let id = state.push_graph(GraphNode::Unary { kind, input })?;
                writeln!(out, "create {id}")?;
            }
            "clamp" => {
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let min = double(&mut args)?;
                let max = double(&mut args)?;
                let id = state.push_graph(GraphNode::Clamp { input, min, max })?;
                writeln!(out, "create {id}")?;
            }
            "binary" => {
                let kind = args.next().ok_or("missing binary kind")?;
                let left = state.graph_id(read::<usize>(&mut args)?)?;
                let right = state.graph_id(read::<usize>(&mut args)?)?;
                let kind = match kind {
                    "add" => GraphBinary::Add,
                    "mul" => GraphBinary::Multiply,
                    "min" => GraphBinary::Minimum,
                    "max" => GraphBinary::Maximum,
                    _ => return Err("unknown binary kind".into()),
                };
                let id = state.push_graph(GraphNode::Binary { kind, left, right })?;
                writeln!(out, "create {id}")?;
            }
            "choice" => {
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let min = double(&mut args)?;
                let max = double(&mut args)?;
                let inside = state.graph_id(read::<usize>(&mut args)?)?;
                let outside = state.graph_id(read::<usize>(&mut args)?)?;
                let id = state.push_graph(GraphNode::Choice {
                    input,
                    min,
                    max,
                    inside,
                    outside,
                })?;
                writeln!(out, "create {id}")?;
            }
            "spline_const" => {
                let value = float32(&mut args)?;
                state.splines.push(CubicSpline::Constant(value));
                writeln!(out, "spline {}", state.splines.len() - 1)?;
            }
            "spline_multi" => {
                let coord_index = read::<usize>(&mut args)?;
                let count = read::<usize>(&mut args)?;
                let coordinate = state.graph_id(coord_index)?;
                let mut points = Vec::with_capacity(count);
                for _ in 0..count {
                    let location = float32(&mut args)?;
                    let derivative = float32(&mut args)?;
                    let value_index = read::<usize>(&mut args)?;
                    let value = state
                        .splines
                        .get(value_index)
                        .ok_or("unknown spline id")?
                        .clone();
                    points.push(SplinePoint {
                        location,
                        derivative,
                        value,
                    });
                }
                match CubicSpline::multipoint(coordinate, points) {
                    Ok(spline) => {
                        state.splines.push(spline);
                        writeln!(out, "spline {}", state.splines.len() - 1)?;
                    }
                    Err(_) => writeln!(out, "spline error")?,
                }
            }
            "spline_node" => {
                let spline = state
                    .splines
                    .get(read::<usize>(&mut args)?)
                    .ok_or("unknown spline id")?
                    .clone();
                let id = state.push_graph(GraphNode::Spline(spline))?;
                writeln!(out, "create {id}")?;
            }
            "noise" => {
                let noise_index = read::<usize>(&mut args)?;
                let noise = *state.noise_ids.get(noise_index).ok_or("unknown noise id")?;
                let xz = double(&mut args)?;
                let y = double(&mut args)?;
                let zero = state.zero_const()?;
                let id = state.push_graph(GraphNode::Noise {
                    noise,
                    xz_scale: xz,
                    y_scale: y,
                    shift_x: zero,
                    shift_y: zero,
                    shift_z: zero,
                })?;
                writeln!(out, "create {id}")?;
            }
            "noise_direct" => {
                let stream = args.next().ok_or("missing stream")?;
                let seed = read::<i64>(&mut args)?;
                let first = read::<i32>(&mut args)?;
                let count = read::<usize>(&mut args)?;
                let mut amplitudes = Vec::with_capacity(count);
                for _ in 0..count {
                    amplitudes.push(double(&mut args)?);
                }
                let xz = double(&mut args)?;
                let y = double(&mut args)?;
                let parameters = NoiseParameters::new(first, amplitudes);
                let noise = if stream == "legacy" {
                    NormalNoise::create(&mut LegacyRandom::new(seed), parameters)
                } else {
                    NormalNoise::create(&mut XoroshiroRandom::new(seed), parameters)
                };
                let max = noise.max_value();
                let sampler = Arc::new(NoiseSampler {
                    noise: Arc::new(noise),
                    xz_scale: xz,
                    y_scale: y,
                });
                let id = state.push_direct(sampler, Some((-max, max)));
                writeln!(out, "create {id}")?;
            }
            "shift" | "shifta" | "shiftb" => {
                let noise_index = read::<usize>(&mut args)?;
                let noise = *state.noise_ids.get(noise_index).ok_or("unknown noise id")?;
                let kind = match command {
                    "shift" => horizon_core::density::ShiftNoiseKind::Shift,
                    "shifta" => horizon_core::density::ShiftNoiseKind::ShiftA,
                    _ => horizon_core::density::ShiftNoiseKind::ShiftB,
                };
                let id = state.push_graph(GraphNode::OffsetNoise { noise, kind })?;
                writeln!(out, "create {id}")?;
            }
            "shifted" => {
                let shift_x = state.graph_id(read::<usize>(&mut args)?)?;
                let shift_z = state.graph_id(read::<usize>(&mut args)?)?;
                let xz = double(&mut args)?;
                let noise_index = read::<usize>(&mut args)?;
                let noise = *state.noise_ids.get(noise_index).ok_or("unknown noise id")?;
                let zero = state.zero_const()?;
                let id = state.push_graph(GraphNode::Noise {
                    noise,
                    xz_scale: xz,
                    y_scale: 0.0,
                    shift_x,
                    shift_y: zero,
                    shift_z,
                })?;
                writeln!(out, "create {id}")?;
            }
            "shifted3" => {
                let shift_x = state.graph_id(read::<usize>(&mut args)?)?;
                let shift_y = state.graph_id(read::<usize>(&mut args)?)?;
                let shift_z = state.graph_id(read::<usize>(&mut args)?)?;
                let xz = double(&mut args)?;
                let y = double(&mut args)?;
                let noise_index = read::<usize>(&mut args)?;
                let noise = *state.noise_ids.get(noise_index).ok_or("unknown noise id")?;
                let id = state.push_graph(GraphNode::Noise {
                    noise,
                    xz_scale: xz,
                    y_scale: y,
                    shift_x,
                    shift_y,
                    shift_z,
                })?;
                writeln!(out, "create {id}")?;
            }
            "weird_scaled_sampler" => {
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let noise_index = read::<usize>(&mut args)?;
                let mapper = args.next().ok_or("missing rarity mapper")?;
                let mapper = SpaghettiRarity::parse(mapper).ok_or("unknown rarity mapper")?;
                let noise = *state.noise_ids.get(noise_index).ok_or("unknown noise id")?;
                let id = state.push_graph(GraphNode::WeirdScaledSampler {
                    input,
                    noise,
                    mapper,
                })?;
                writeln!(out, "create {id}")?;
            }
            "end_islands" => {
                let id = state.push_graph(GraphNode::EndIslands(EndIslandMode::Full))?;
                writeln!(out, "create {id}")?;
            }
            "blended" | "blended_unseeded" => {
                let xz_scale = double(&mut args)?;
                let y_scale = double(&mut args)?;
                let xz_factor = double(&mut args)?;
                let y_factor = double(&mut args)?;
                let smear = double(&mut args)?;
                let definition = BlendedNoise {
                    xz_scale,
                    y_scale,
                    xz_factor,
                    y_factor,
                    smear_scale_multiplier: smear,
                };
                if command == "blended" {
                    let id = state.push_graph(GraphNode::BlendedNoise(definition))?;
                    writeln!(out, "create {id}")?;
                } else {
                    let mut random = XoroshiroRandom::new(0);
                    let sampler = definition.compile(&mut random)?;
                    let max = definition.max_value();
                    let id = state.push_direct(sampler, Some((-max, max)));
                    writeln!(out, "create {id}")?;
                }
            }
            "blend_alpha" => {
                let id = state.push_graph(GraphNode::WorldField(WorldField::BlendAlpha))?;
                writeln!(out, "create {id}")?;
            }
            "blend_offset" => {
                let id = state.push_graph(GraphNode::WorldField(WorldField::BlendOffset))?;
                writeln!(out, "create {id}")?;
            }
            "beard_marker" => {
                let id = state.push_graph(GraphNode::WorldField(WorldField::Beardifier))?;
                writeln!(out, "create {id}")?;
            }
            "blend_density" => {
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let id = state.push_graph(GraphNode::BlendDensity(input))?;
                writeln!(out, "create {id}")?;
            }
            "beardifier" => {
                let piece_count = read::<usize>(&mut args)?;
                let mut pieces = Vec::with_capacity(piece_count);
                for _ in 0..piece_count {
                    let min = [
                        read::<i32>(&mut args)?,
                        read::<i32>(&mut args)?,
                        read::<i32>(&mut args)?,
                    ];
                    let max = [
                        read::<i32>(&mut args)?,
                        read::<i32>(&mut args)?,
                        read::<i32>(&mut args)?,
                    ];
                    let adjustment = match read::<usize>(&mut args)? {
                        0 => TerrainAdjustment::None,
                        1 => TerrainAdjustment::Bury,
                        2 => TerrainAdjustment::BeardThin,
                        3 => TerrainAdjustment::BeardBox,
                        4 => TerrainAdjustment::Encapsulate,
                        _ => return Err("invalid terrain adjustment".into()),
                    };
                    let ground_level_delta = read::<i32>(&mut args)?;
                    pieces.push(RigidPiece {
                        bounds: StructureBounds::new(min, max).ok_or("invalid bounds")?,
                        adjustment,
                        ground_level_delta,
                    });
                }
                let junction_count = read::<usize>(&mut args)?;
                let mut junctions = Vec::with_capacity(junction_count);
                for _ in 0..junction_count {
                    junctions.push(JigsawJunction {
                        source_x: read::<i32>(&mut args)?,
                        source_ground_y: read::<i32>(&mut args)?,
                        source_z: read::<i32>(&mut args)?,
                    });
                }
                // 1.21.5's Beardifier constructor has no affected-bounds box;
                // None matches vanilla and evaluates all supplied components.
                let beardifier = Beardifier::new(pieces, junctions, None);
                let id = state.push_direct(
                    Arc::new(beardifier),
                    Some((f64::NEG_INFINITY, f64::INFINITY)),
                );
                writeln!(out, "create {id}")?;
            }
            "cache_once" | "cache_2d" | "flat_cache" | "cache_all_in_cell" => {
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let kind = match command {
                    "cache_once" => MarkerKind::CacheOnce,
                    "cache_2d" => MarkerKind::Cache2D,
                    "flat_cache" => MarkerKind::FlatCache,
                    _ => MarkerKind::CacheAllInCell,
                };
                let id = state.push_graph(GraphNode::Marker { kind, input })?;
                writeln!(out, "create {id}")?;
            }
            "interpolated" => {
                let input = state.graph_id(read::<usize>(&mut args)?)?;
                let xz = read::<i32>(&mut args)?;
                let y = read::<i32>(&mut args)?;
                let id = state.push_graph(GraphNode::Interpolated { input, xz, y })?;
                writeln!(out, "create {id}")?;
            }
            "blender_empty" => {
                let empty = read::<u8>(&mut args)? != 0;
                state.context = if empty {
                    SamplerContext::default().with_world_fields(
                        WorldFields::default().with_blender(Arc::new(EmptyBlender)),
                    )
                } else {
                    SamplerContext::default()
                };
                writeln!(out, "blender")?;
            }
            "query" => {
                let index = read::<usize>(&mut args)?;
                let position = [
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                ];
                let result: Result<f64, ()> = match state.target(index)? {
                    Target::Graph(id) => match state.compiler.get_sampler(id) {
                        Ok(sampler) => sampler
                            .sample_value(&mut state.context, position)
                            .map_err(|_| ()),
                        Err(_) => Err(()),
                    },
                    Target::Direct(sampler) => sampler
                        .sample_value(&mut state.context, position)
                        .map_err(|_| ()),
                };
                match result {
                    Ok(value) => writeln!(out, "query {}", bits(value))?,
                    Err(()) => writeln!(out, "query error")?,
                }
            }
            "info" => {
                let index = read::<usize>(&mut args)?;
                let info = match state.nodes.get(index) {
                    Some(Node::Graph { id }) => state.compiler.declared_range(*id).ok(),
                    Some(Node::Direct { info, .. }) => *info,
                    None => None,
                };
                match info {
                    Some((min, max)) => writeln!(out, "info {} {}", bits(min), bits(max))?,
                    None => writeln!(out, "info error")?,
                }
            }
            "volume" => {
                let index = read::<usize>(&mut args)?;
                let sizes = [
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                ];
                let minimum = [
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                ];
                let steps = [
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                    read::<i32>(&mut args)?,
                ];
                let seed = read::<i64>(&mut args)?;
                let volume = DensityVolume::new(sizes, minimum, steps)?;
                let mut random = LegacyRandom::new(seed);
                let mut buffer: Vec<f64> = (0..volume.size())
                    .map(|_| f64::from(f32::from_bits(random.next_int() as u32)))
                    .collect();
                let ok = match state.target(index)? {
                    Target::Graph(id) => match state.compiler.get_sampler(id) {
                        Ok(sampler) => sampler
                            .sample_volume(&mut state.context, &mut buffer, volume)
                            .is_ok(),
                        Err(_) => false,
                    },
                    Target::Direct(sampler) => sampler
                        .sample_volume(&mut state.context, &mut buffer, volume)
                        .is_ok(),
                };
                writeln!(out, "volume {}", if ok { "ok" } else { "error" })?;
                for (i, value) in buffer.iter().enumerate() {
                    writeln!(out, "cell {i} {}", bits(*value))?;
                }
            }
            _ => return Err("unknown command".into()),
        }
        if args.next().is_some() {
            return Err("extra argument".into());
        }
    }
    out.flush()?;
    Ok(())
}
