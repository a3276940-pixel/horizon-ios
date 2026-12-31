//! Bounded decoding of density registries into the immutable core graph.
//! Named registry holders and raw numeric tokens preserve compilation behavior.
use super::*;
use horizon_core::{
    density::{
        BlendedNoise, CubicSpline, DistanceMetric, EndIslandMode, RoundMode, ShiftNoiseKind,
        SpaghettiRarity, SplinePoint, TilingMode, WorldField,
        graph::{DensityGraph, FunctionId, GraphBinary, GraphNode, GraphUnary, MarkerKind, NoiseId},
    },
    geometry::Axis,
};
use std::{collections::BTreeSet, sync::Arc};

pub(super) fn identifier(name: &str) -> Result<String, DecodeError> {
    let (namespace, path) = name.split_once(':').unwrap_or(("minecraft", name));
    let namespace = if namespace.is_empty() {
        "minecraft"
    } else {
        namespace
    };
    let valid = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c);
    if !namespace.bytes().all(valid)
        || !path.bytes().all(|c| valid(c) || c == b'/')
        || path.is_empty()
    {
        return Err(DecodeError::Registry(format!(
            "invalid registry identifier: {name}"
        )));
    }
    Ok(format!("{namespace}:{path}"))
}
fn string(raw: &RawValue) -> Result<String, DecodeError> {
    Ok(serde_json::from_str(raw.get())?)
}
fn float32(raw: &RawValue) -> Result<f32, DecodeError> {
    number_text(raw)?
        .parse()
        .map_err(|_| DecodeError::Field("float"))
}
fn noise_value(raw: &RawValue) -> Result<f64, DecodeError> {
    let value: f64 = number_text(raw)?
        .parse()
        .map_err(|_| DecodeError::Field("float"))?;
    if (-1e6..=1e6).contains(&value) {
        Ok(value)
    } else {
        Err(DecodeError::Field("density value"))
    }
}
fn axis(raw: &RawValue) -> Result<Axis, DecodeError> {
    match string(raw)?.as_str() {
        "x" => Ok(Axis::X),
        "y" => Ok(Axis::Y),
        "z" => Ok(Axis::Z),
        _ => Err(DecodeError::Field("axis")),
    }
}

fn has_field(object: &Object, name: &str) -> bool {
    optional(object, name).is_some()
}
fn required_alias_optional<'a>(object: &'a Object, names: &[&'static str]) -> Option<&'a RawValue> {
    names.iter().find_map(|name| optional(object, name))
}
fn required_alias<'a>(
    object: &'a Object,
    names: &[&'static str],
) -> Result<&'a RawValue, DecodeError> {
    for name in names {
        if let Some(raw) = optional(object, name) {
            return Ok(raw);
        }
    }
    Err(DecodeError::Field(names[0]))
}

/// All entries are loaded atomically. Named child references resolve through
/// distinct registry holders; returned entry values are their direct graphs.
#[derive(Clone, Debug)]
pub struct DensityRegistry {
    graph: DensityGraph,
    values: BTreeMap<String, FunctionId>,
    noises: BTreeMap<String, NoiseId>,
}
impl DensityRegistry {
    /// Input keys are registry identifiers, and values contain original JSON.
    /// This API accepts acyclic registries, at most 256 nested graph levels and
    /// at most 256 interval branches. Inline noise holders are not yet supported.
    pub fn from_json(
        noises: &BTreeMap<String, String>,
        densities: &BTreeMap<String, String>,
    ) -> Result<Self, DecodeError> {
        let mut loader = Loader {
            graph: DensityGraph::new(),
            noises: BTreeMap::new(),
            definitions: BTreeMap::new(),
            values: BTreeMap::new(),
            active: BTreeSet::new(),
        };
        for (name, json) in noises {
            let name = identifier(name)?;
            let noise = loader
                .graph
                .register_noise(name.clone(), decode_noise(json)?)?;
            loader.noises.insert(name, noise);
        }
        for (name, json) in densities {
            let name = identifier(name)?;
            let raw: Box<RawValue> = serde_json::from_str(json)?;
            if loader.definitions.insert(name.clone(), raw).is_some() {
                return Err(DecodeError::Registry(format!(
                    "duplicate density identifier: {name}"
                )));
            }
        }
        let names: Vec<_> = loader.definitions.keys().cloned().collect();
        for name in names {
            loader.resolve(&name, 0)?;
        }
        Ok(Self {
            graph: loader.graph,
            values: loader.values,
            noises: loader.noises,
        })
    }
    pub fn graph(&self) -> &DensityGraph {
        &self.graph
    }
    pub fn into_graph(self) -> DensityGraph {
        self.graph
    }
    /// Rewrite 1.21.5 pass-through `interpolated` marker nodes in this registry's graph
    /// into explicit block-interpolation nodes with the settings' cell sizes.
    pub fn resolve_interpolated_markers(&mut self, cell_xz: i32, cell_y: i32) -> usize {
        self.graph.resolve_interpolated_markers(cell_xz, cell_y)
    }
    pub fn entries(&self) -> impl Iterator<Item = (&str, FunctionId)> {
        self.values.iter().map(|(name, id)| (name.as_str(), *id))
    }
    pub fn value(&self, name: &str) -> Option<FunctionId> {
        self.values.get(name).copied()
    }
    pub fn reference(&self, name: &str) -> Option<FunctionId> {
        self.graph.function(name)
    }
    /// Decode direct roots against this registry, retaining shared named holders.
    /// All roots are added atomically; a failure leaves existing IDs and graphs
    /// intact. Roots are not registered as additional named density entries.
    /// Decode one root with 1.21.5 `DensityFunctions.DIRECT_CODEC` rules
    /// (inline constant or object, never a registry string reference).
    pub fn decode_direct_root(&mut self, json: &str) -> Result<FunctionId, DecodeError> {
        let raw: Box<RawValue> = serde_json::from_str(json)?;
        if raw.get().trim_start().starts_with('"') {
            return Err(DecodeError::Field("direct density root"));
        }
        let mut loader = Loader {
            graph: self.graph.clone(),
            noises: self.noises.clone(),
            definitions: BTreeMap::new(),
            values: BTreeMap::new(),
            active: BTreeSet::new(),
        };
        let root = loader.decode(&raw, 0)?;
        self.graph = loader.graph;
        Ok(root)
    }
    pub fn decode_functions(&mut self, json: &[&str]) -> Result<Vec<FunctionId>, DecodeError> {
        let mut loader = Loader {
            graph: self.graph.clone(),
            noises: self.noises.clone(),
            definitions: BTreeMap::new(),
            values: BTreeMap::new(),
            active: BTreeSet::new(),
        };
        let roots = json
            .iter()
            .map(|json| {
                let raw: Box<RawValue> = serde_json::from_str(json)?;
                loader.decode(&raw, 0)
            })
            .collect::<Result<_, _>>()?;
        self.graph = loader.graph;
        Ok(roots)
    }
}
struct Loader {
    graph: DensityGraph,
    noises: BTreeMap<String, NoiseId>,
    definitions: BTreeMap<String, Box<RawValue>>,
    values: BTreeMap<String, FunctionId>,
    active: BTreeSet<String>,
}
impl Loader {
    fn resolve(&mut self, name: &str, depth: usize) -> Result<FunctionId, DecodeError> {
        if let Some(id) = self.graph.function(name) {
            return Ok(id);
        }
        if depth > 256 {
            return Err(DecodeError::Field("density nesting"));
        }
        if !self.active.insert(name.to_owned()) {
            return Err(DecodeError::Registry(format!(
                "cyclic density reference: {name}"
            )));
        }
        let raw = self
            .definitions
            .get(name)
            .ok_or_else(|| DecodeError::Registry(format!("unknown density reference: {name}")))?
            .clone();
        let value = self.decode(&raw, depth + 1)?;
        let reference = self.graph.register_function(name.to_owned(), value)?;
        self.values.insert(name.to_owned(), value);
        self.active.remove(name);
        Ok(reference)
    }
    fn input(
        &mut self,
        object: &Object,
        name: &'static str,
        depth: usize,
    ) -> Result<FunctionId, DecodeError> {
        self.decode(required(object, name)?, depth + 1)
    }
    fn input_alias(
        &mut self,
        object: &Object,
        names: &[&'static str],
        depth: usize,
    ) -> Result<FunctionId, DecodeError> {
        self.decode(required_alias(object, names)?, depth + 1)
    }
    /// 1.21.5 `DensityFunction.DIRECT_CODEC`: inline constant or object only,
    /// no registry string reference (used by `clamp.input`).
    fn direct_input(&mut self, object: &Object, name: &'static str, depth: usize) -> Result<FunctionId, DecodeError> {
        let raw = required(object, name)?;
        if raw.get().trim_start().starts_with('"') {
            return Err(DecodeError::Field("direct density input"));
        }
        self.decode(raw, depth + 1)
    }
    fn optional_input_alias(
        &mut self,
        object: &Object,
        names: &[&'static str],
        fallback: f64,
        depth: usize,
    ) -> Result<FunctionId, DecodeError> {
        match required_alias_optional(object, names) {
            Some(raw) => self.decode(raw, depth + 1),
            None => Ok(self.graph.insert(GraphNode::Constant(fallback))?),
        }
    }
    fn optional_input(
        &mut self,
        object: &Object,
        name: &'static str,
        fallback: f64,
        depth: usize,
    ) -> Result<FunctionId, DecodeError> {
        match optional(object, name) {
            Some(raw) => self.decode(raw, depth + 1),
            None => Ok(self.graph.insert(GraphNode::Constant(fallback))?),
        }
    }
    fn noise(&mut self, object: &Object, names: &[&'static str]) -> Result<NoiseId, DecodeError> {
        let raw = required_alias(object, names)?;
        let text = raw.get().trim_start();
        if text.starts_with('{') {
            let parameters = decode_noise(text)?;
            return Ok(self.graph.register_anonymous_noise(parameters));
        }
        if !text.starts_with('"') {
            return Err(DecodeError::Field("noise holder"));
        }
        let name = identifier(&string(raw)?)?;
        self.noises
            .get(&name)
            .copied()
            .ok_or_else(|| DecodeError::Registry(format!("unknown noise reference: {name}")))
    }
    fn decode(&mut self, raw: &RawValue, depth: usize) -> Result<FunctionId, DecodeError> {
        if depth > 256 {
            return Err(DecodeError::Field("density nesting"));
        }
        let text = raw.get().trim_start();
        if text.starts_with('"') {
            return self.resolve(&identifier(&string(raw)?)?, depth);
        }
        if !text.starts_with('{') {
            return Ok(self.graph.insert(GraphNode::Constant(noise_value(raw)?))?);
        }
        let object: Object = serde_json::from_str(raw.get())?;
        let kind = identifier(&string(required(&object, "type")?)?)?;
        let unary = match kind.as_str() {
            "minecraft:abs" => Some(GraphUnary::Abs),
            "minecraft:square" => Some(GraphUnary::Square),
            "minecraft:cube" => Some(GraphUnary::Cube),
            "minecraft:sqrt" => Some(GraphUnary::Sqrt),
            "minecraft:half_negative" => Some(GraphUnary::HalfNegative),
            "minecraft:quarter_negative" => Some(GraphUnary::QuarterNegative),
            "minecraft:reciprocal" => Some(GraphUnary::Reciprocal),
            "minecraft:negate" => Some(GraphUnary::Negate),
            "minecraft:squeeze" => Some(GraphUnary::Squeeze),
            "minecraft:log" => Some(GraphUnary::Log),
            "minecraft:sign" => Some(GraphUnary::Sign),
            _ => None,
        };
        let binary = match kind.as_str() {
            "minecraft:add" => Some(GraphBinary::Add),
            "minecraft:sub" => Some(GraphBinary::Subtract),
            "minecraft:mul" => Some(GraphBinary::Multiply),
            "minecraft:div" => Some(GraphBinary::Divide),
            "minecraft:min" => Some(GraphBinary::Minimum),
            "minecraft:max" => Some(GraphBinary::Maximum),
            _ => None,
        };
        let node = if let Some(kind) = unary {
            GraphNode::Unary {
                kind,
                input: self.input_alias(&object, &["input", "argument"], depth)?,
            }
        } else if let Some(kind) = binary {
            GraphNode::Binary {
                kind,
                left: self.input_alias(&object, &["left", "argument1"], depth)?,
                right: self.input_alias(&object, &["right", "argument2"], depth)?,
            }
        } else {
            match kind.as_str() {
                "minecraft:constant" => {
                    GraphNode::Constant(noise_value(required_alias(&object, &["value", "argument"])?)?)
                }
                "minecraft:blend_alpha" => GraphNode::WorldField(WorldField::BlendAlpha),
                "minecraft:blend_offset" => GraphNode::WorldField(WorldField::BlendOffset),
                "minecraft:beardifier" => GraphNode::WorldField(WorldField::Beardifier),
                "minecraft:end_islands" => GraphNode::EndIslands(EndIslandMode::Full),
                "minecraft:end_outer_islands" => GraphNode::EndIslands(EndIslandMode::OuterOnly),
                "minecraft:cache" => GraphNode::Cache(self.input(&object, "input", depth)?),
                "minecraft:cache_once" => GraphNode::Marker {
                    kind: MarkerKind::CacheOnce,
                    input: self.input_alias(&object, &["argument"], depth)?,
                },
                "minecraft:cache_2d" => GraphNode::Marker {
                    kind: MarkerKind::Cache2D,
                    input: self.input_alias(&object, &["argument"], depth)?,
                },
                "minecraft:flat_cache" => GraphNode::Marker {
                    kind: MarkerKind::FlatCache,
                    input: self.input_alias(&object, &["argument"], depth)?,
                },
                "minecraft:cache_all_in_cell" => GraphNode::Marker {
                    kind: MarkerKind::CacheAllInCell,
                    input: self.input_alias(&object, &["argument"], depth)?,
                },
                "minecraft:blend_density" => GraphNode::BlendDensity(
                    self.input_alias(&object, &["input", "argument"], depth)?,
                ),
                "minecraft:pow" => GraphNode::Power {
                    base: self.input(&object, "base", depth)?,
                    exponent: self.input(&object, "exponent", depth)?,
                },
                "minecraft:floor" | "minecraft:round" | "minecraft:ceil" | "minecraft:truncate" => {
                    GraphNode::Round {
                        mode: match kind.as_str() {
                            "minecraft:floor" => RoundMode::Floor,
                            "minecraft:round" => RoundMode::Round,
                            "minecraft:ceil" => RoundMode::Ceil,
                            _ => RoundMode::Truncate,
                        },
                        input: self.input_alias(&object, &["input", "argument"], depth)?,
                        multiple: self.optional_input(&object, "multiple", 1.0, depth)?,
                    }
                }
                "minecraft:gradient" => {
                    let from = integer(required(&object, "from_coordinate")?)?;
                    let to = integer(required(&object, "to_coordinate")?)?;
                    if from == to {
                        return Err(DecodeError::Field("gradient coordinates"));
                    }
                    GraphNode::Gradient {
                        axis: axis(required(&object, "axis")?)?,
                        tiling: match optional(&object, "tiling")
                            .map(string)
                            .transpose()?
                            .as_deref()
                            .unwrap_or("clamp_to_edge")
                        {
                            "clamp_to_edge" => TilingMode::ClampToEdge,
                            "repeat" => TilingMode::Repeat,
                            "mirrored_repeat" => TilingMode::MirroredRepeat,
                            _ => return Err(DecodeError::Field("tiling")),
                        },
                        from,
                        to,
                        low: noise_value(required(&object, "from_value")?)?,
                        high: noise_value(required(&object, "to_value")?)?,
                    }
                }
                "minecraft:y_clamped_gradient" => {
                    let from = int_range(required(&object, "from_y")?, "from_y", -4064, 4062)?;
                    let to = int_range(required(&object, "to_y")?, "to_y", -4064, 4062)?;
                    GraphNode::Gradient {
                        axis: Axis::Y,
                        tiling: TilingMode::ClampToEdge,
                        from,
                        to,
                        low: noise_value(required(&object, "from_value")?)?,
                        high: noise_value(required(&object, "to_value")?)?,
                    }
                }
                "minecraft:noise" => GraphNode::Noise {
                    noise: self.noise(&object, &["noise"])?,
                    xz_scale: double(required(&object, "xz_scale")?)?,
                    y_scale: double(required(&object, "y_scale")?)?,
                    shift_x: self.optional_input_alias(&object, &["shift_x"], 0.0, depth)?,
                    shift_y: self.optional_input_alias(&object, &["shift_y"], 0.0, depth)?,
                    shift_z: self.optional_input_alias(&object, &["shift_z"], 0.0, depth)?,
                },
                "minecraft:shifted_noise" => GraphNode::Noise {
                    noise: self.noise(&object, &["noise"])?,
                    xz_scale: double(required(&object, "xz_scale")?)?,
                    y_scale: double(required(&object, "y_scale")?)?,
                    shift_x: self.input(&object, "shift_x", depth)?,
                    shift_y: self.input(&object, "shift_y", depth)?,
                    shift_z: self.input(&object, "shift_z", depth)?,
                },
                "minecraft:shift" | "minecraft:shift_a" | "minecraft:shift_b" => {
                    GraphNode::OffsetNoise {
                        noise: self.noise(&object, &["argument", "noise"])?,
                        kind: match kind.as_str() {
                            "minecraft:shift" => ShiftNoiseKind::Shift,
                            "minecraft:shift_a" => ShiftNoiseKind::ShiftA,
                            _ => ShiftNoiseKind::ShiftB,
                        },
                    }
                }
                "minecraft:old_blended_noise" => GraphNode::BlendedNoise(BlendedNoise {
                    xz_scale: double_range(
                        required(&object, "xz_scale")?,
                        "xz_scale",
                        0.001,
                        1000.0,
                    )?,
                    y_scale: double_range(required(&object, "y_scale")?, "y_scale", 0.001, 1000.0)?,
                    xz_factor: double_range(
                        required(&object, "xz_factor")?,
                        "xz_factor",
                        0.001,
                        1000.0,
                    )?,
                    y_factor: double_range(
                        required(&object, "y_factor")?,
                        "y_factor",
                        0.001,
                        1000.0,
                    )?,
                    smear_scale_multiplier: double_range(
                        required(&object, "smear_scale_multiplier")?,
                        "smear_scale_multiplier",
                        1.0,
                        8.0,
                    )?,
                }),
                "minecraft:slice" => GraphNode::Slice {
                    axis: axis(required(&object, "axis")?)?,
                    coordinate: integer(required(&object, "coordinate")?)?,
                    input: self.input(&object, "input", depth)?,
                },
                "minecraft:interpolated" => {
                    if has_field(&object, "argument") {
                        GraphNode::Marker {
                            kind: MarkerKind::Interpolated,
                            input: self.input_alias(&object, &["argument"], depth)?,
                        }
                    } else {
                        GraphNode::Interpolated {
                            input: self.input(&object, "input", depth)?,
                            xz: int_range(
                                required(&object, "cell_size_xz")?,
                                "cell_size_xz",
                                1,
                                i32::MAX,
                            )?,
                            y: int_range(
                                required(&object, "cell_size_y")?,
                                "cell_size_y",
                                1,
                                i32::MAX,
                            )?,
                        }
                    }
                }
                "minecraft:find_top_surface" => GraphNode::Surface {
                    density: self.input(&object, "density", depth)?,
                    upper: self.input(&object, "upper_bound", depth)?,
                    lower: int_range(
                        required(&object, "lower_bound")?,
                        "lower_bound",
                        -4064,
                        4062,
                    )?,
                    height: int_range(
                        required(&object, "cell_height")?,
                        "cell_height",
                        1,
                        i32::MAX,
                    )?,
                },
                "minecraft:clamp" => {
                    let min = noise_value(required(&object, "min")?)?;
                    let max = noise_value(required(&object, "max")?)?;
                    GraphNode::Clamp {
                        input: self.direct_input(&object, "input", depth)?,
                        min,
                        max,
                    }
                }
                "minecraft:range_choice" => GraphNode::Choice {
                    input: self.input(&object, "input", depth)?,
                    min: noise_value(required(&object, "min_inclusive")?)?,
                    max: noise_value(required(&object, "max_exclusive")?)?,
                    inside: self.input(&object, "when_in_range", depth)?,
                    outside: self.input(&object, "when_out_of_range", depth)?,
                },
                "minecraft:weird_scaled_sampler" => {
                    let input = self.input(&object, "input", depth)?;
                    let noise = self.noise(&object, &["noise"])?;
                    let mapper = string(required(&object, "rarity_value_mapper")?)?;
                    let mapper = SpaghettiRarity::parse(&mapper)
                        .ok_or(DecodeError::Field("rarity_value_mapper"))?;
                    GraphNode::WeirdScaledSampler {
                        input,
                        noise,
                        mapper,
                    }
                }
                "minecraft:lerp" => GraphNode::Lerp {
                    alpha: self.input(&object, "alpha", depth)?,
                    first: self.input(&object, "first", depth)?,
                    second: self.input(&object, "second", depth)?,
                },
                "minecraft:interval_select" => {
                    let thresholds: Vec<Box<RawValue>> =
                        serde_json::from_str(required(&object, "thresholds")?.get())?;
                    let thresholds: Vec<f64> = thresholds
                        .iter()
                        .map(|raw| noise_value(raw))
                        .collect::<Result<_, _>>()?;
                    let functions: Vec<Box<RawValue>> =
                        serde_json::from_str(required(&object, "functions")?.get())?;
                    if functions.len() < 2
                        || functions.len() > 256
                        || functions.len() != thresholds.len() + 1
                        || thresholds
                            .windows(2)
                            .any(|pair| pair[0].total_cmp(&pair[1]).is_gt())
                    {
                        return Err(DecodeError::Field("interval selection"));
                    }
                    let input = self.input(&object, "input", depth)?;
                    let branches = functions
                        .iter()
                        .map(|raw| self.decode(raw, depth + 1))
                        .collect::<Result<_, _>>()?;
                    GraphNode::IntervalSelect {
                        input,
                        thresholds: Arc::from(thresholds),
                        branches,
                    }
                }
                "minecraft:distance_to_point" => {
                    let raw: Vec<Box<RawValue>> =
                        serde_json::from_str(required(&object, "point")?.get())?;
                    if raw.len() != 3 {
                        return Err(DecodeError::Field("point"));
                    }
                    let point = [integer(&raw[0])?, integer(&raw[1])?, integer(&raw[2])?];
                    let metric = match string(required(&object, "metric")?)?.as_str() {
                        "euclidean" => DistanceMetric::Euclidean,
                        "euclidean_squared" => DistanceMetric::EuclideanSquared,
                        "manhattan" => DistanceMetric::Manhattan,
                        "chebyshev" => DistanceMetric::Chebyshev,
                        _ => return Err(DecodeError::Field("metric")),
                    };
                    GraphNode::DistanceToPoint { point, metric }
                }
                "minecraft:spline" => {
                    GraphNode::Spline(self.spline(required(&object, "spline")?, depth + 1)?)
                }
                _ => {
                    return Err(DecodeError::Registry(format!(
                        "unknown density type: {kind}"
                    )));
                }
            }
        };
        Ok(self.graph.insert(node)?)
    }
    fn spline(
        &mut self,
        raw: &RawValue,
        depth: usize,
    ) -> Result<CubicSpline<FunctionId>, DecodeError> {
        if depth > 256 {
            return Err(DecodeError::Field("spline nesting"));
        }
        if !raw.get().trim_start().starts_with('{') {
            return Ok(CubicSpline::Constant(float32(raw)?));
        }
        let object: Object = serde_json::from_str(raw.get())?;
        let coordinate = self.input(&object, "coordinate", depth)?;
        let points: Vec<Box<RawValue>> = serde_json::from_str(required(&object, "points")?.get())?;
        let points = points
            .iter()
            .map(|raw| {
                let point: Object = serde_json::from_str(raw.get())?;
                Ok(SplinePoint {
                    location: float32(required(&point, "location")?)?,
                    derivative: float32(required(&point, "derivative")?)?,
                    value: self.spline(required(&point, "value")?, depth + 1)?,
                })
            })
            .collect::<Result<_, DecodeError>>()?;
        CubicSpline::multipoint(coordinate, points)
            .map_err(|error| DecodeError::Graph(error.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_core::density::{SamplerContext, graph::DensityCompiler};
    #[test]
    fn numeric_tokens_keep_negative_zero_and_avoid_double_rounding() {
        let densities = BTreeMap::from([
            ("minecraft:negative_zero".into(), "-0".into()),
            (
                "minecraft:rounded".into(),
                "1.0000000596046447753906250000000001".into(),
            ),
        ]);
        let registry = DensityRegistry::from_json(&BTreeMap::new(), &densities).unwrap();
        let zero = registry.value("minecraft:negative_zero").unwrap();
        let rounded = registry.value("minecraft:rounded").unwrap();
        let compiler = DensityCompiler::new(registry.into_graph());
        let mut context = SamplerContext::default();
        assert_eq!(
            compiler
                .compile_raw(zero)
                .unwrap()
                .sample_value(&mut context, [0; 3])
                .unwrap()
                .to_bits(),
            0x8000_0000_0000_0000
        );
        assert_eq!(
            compiler
                .compile_raw(rounded)
                .unwrap()
                .sample_value(&mut context, [0; 3])
                .unwrap()
                .to_bits(),
            0x3ff0_0000_1000_0000
        );
    }
    #[test]
    fn forward_references_share_named_holders_and_reject_cycles_or_missing_values() {
        let mut densities = BTreeMap::from([
            (
                "minecraft:a".into(),
                r#"{"type":"add","left":"z","right":"minecraft:z"}"#.into(),
            ),
            ("minecraft:z".into(), "0.5".into()),
        ]);
        let registry = DensityRegistry::from_json(&BTreeMap::new(), &densities).unwrap();
        let root = registry.value("minecraft:a").unwrap();
        let compiler = DensityCompiler::new(registry.into_graph());
        assert_eq!(
            compiler
                .compile_raw(root)
                .unwrap()
                .sample_value(&mut SamplerContext::default(), [0; 3])
                .unwrap(),
            1.0
        );
        densities.insert("minecraft:z".into(), r#""a""#.into());
        assert!(DensityRegistry::from_json(&BTreeMap::new(), &densities).is_err());
        densities.remove("minecraft:z");
        assert!(DensityRegistry::from_json(&BTreeMap::new(), &densities).is_err());
    }
    #[test]
    fn codec_validation_rejects_invalid_gradients_intervals_and_splines() {
        for json in [
            r#"{"type":"gradient","axis":"y","from_coordinate":0,"to_coordinate":0,"from_value":0,"to_value":1}"#,
            r#"{"type":"interval_select","input":0,"thresholds":[0,-0],"functions":[0,1,2]}"#,
            r#"{"type":"interpolated","input":0,"cell_size_xz":0,"cell_size_y":8}"#,
            r#"{"type":"spline","spline":{"coordinate":0,"points":[]}}"#,
        ] {
            assert!(
                DensityRegistry::from_json(
                    &BTreeMap::new(),
                    &BTreeMap::from([("minecraft:a".into(), json.into())])
                )
                .is_err(),
                "{json}"
            );
        }
        // 1.21.5 clamp bounds are not validated by the codec (Mth.clamp takes
        // them verbatim), and y_clamped_gradient permits from_y == to_y.
        let registry = DensityRegistry::from_json(
            &BTreeMap::new(),
            &BTreeMap::from([
                (
                    "minecraft:clamp".into(),
                    r#"{"type":"clamp","input":0,"min":1,"max":-1}"#.into(),
                ),
                (
                    "minecraft:y".into(),
                    r#"{"type":"y_clamped_gradient","from_y":0,"to_y":0,"from_value":-1,"to_value":1}"#.into(),
                ),
            ]),
        );
        assert!(registry.is_ok());
    }
    #[test]
    fn native_1215_field_aliases_markers_and_types_decode() {
        let noises = BTreeMap::from([
            (
                "minecraft:noise_a".into(),
                r#"{"firstOctave":-3,"amplitudes":[1.0,0.5,0.0]}"#.into(),
            ),
            (
                "minecraft:noise_b".into(),
                r#"{"firstOctave":-7,"amplitudes":[1.0,1.0]}"#.into(),
            ),
        ]);
        let densities = BTreeMap::from([
            ("minecraft:ref".into(), r#"{"type":"constant","argument":0.5}"#.into()),
            (
                "minecraft:arg".into(),
                r#"{"type":"add","argument1":{"type":"abs","argument":"minecraft:ref"},"argument2":0.25}"#.into(),
            ),
            (
                "minecraft:y".into(),
                r#"{"type":"y_clamped_gradient","from_y":-64,"to_y":320,"from_value":1.5,"to_value":-1.5}"#.into(),
            ),
            (
                "minecraft:shifted".into(),
                r#"{"type":"shifted_noise","shift_x":"minecraft:ref","shift_y":0.0,"shift_z":"minecraft:ref","xz_scale":0.25,"y_scale":0.0,"noise":"minecraft:noise_a"}"#.into(),
            ),
            (
                "minecraft:shift_a".into(),
                r#"{"type":"shift_a","argument":"minecraft:noise_b"}"#.into(),
            ),
            (
                "minecraft:weird".into(),
                r#"{"type":"weird_scaled_sampler","input":0.4,"noise":"minecraft:noise_a","rarity_value_mapper":"type_2"}"#.into(),
            ),
            ("minecraft:end".into(), r#"{"type":"end_islands"}"#.into()),
            (
                "minecraft:marker".into(),
                r#"{"type":"cache_once","argument":{"type":"flat_cache","argument":{"type":"interpolated","argument":{"type":"noise","noise":"minecraft:noise_a","xz_scale":0.5,"y_scale":0.25}}}}"#.into(),
            ),
            (
                "minecraft:inline".into(),
                r#"{"type":"noise","noise":{"firstOctave":-3,"amplitudes":[1.0]},"xz_scale":1.0,"y_scale":1.0}"#.into(),
            ),
            (
                "minecraft:blended".into(),
                r#"{"type":"old_blended_noise","xz_scale":0.5,"y_scale":1.0,"xz_factor":2.0,"y_factor":3.0,"smear_scale_multiplier":4.0}"#.into(),
            ),
        ]);
        let registry = DensityRegistry::from_json(&noises, &densities).unwrap();
        assert_eq!(registry.entries().count(), densities.len());
        for name in densities.keys() {
            assert!(registry.value(name).is_some(), "{name}");
        }
        // Clamp input uses DIRECT_CODEC and rejects a string reference.
        let mut registry = DensityRegistry::from_json(&noises, &densities).unwrap();
        assert!(registry
            .decode_direct_root(r#"{"type":"minecraft:abs","argument":"minecraft:ref"}"#)
            .is_ok());
        assert!(registry
            .decode_direct_root(r#"{"type":"clamp","input":"minecraft:ref","min":-1,"max":1}"#)
            .is_err());
        assert!(registry
            .decode_direct_root(r#""minecraft:ref""#)
            .is_err());
        // Marker counts suppress structural duplicates while preserving distinct kinds.
        let graded = DensityRegistry::from_json(
            &noises,
            &BTreeMap::from([(
                "minecraft:markers".into(),
                r#"{"type":"add","argument1":{"type":"cache_once","argument":{"type":"constant","argument":1.0}},"argument2":{"type":"cache_once","argument":{"type":"constant","argument":1.0}}}"#.into(),
            )]),
        )
        .unwrap();
        let root = graded.value("minecraft:markers").unwrap();
        assert_eq!(graded.graph().marker_count(root).unwrap(), 1);
    }
    #[test]
    fn resolving_interpolated_markers_matches_explicit_block_interpolation() {
        let densities = BTreeMap::from([
            (
                "minecraft:marker".into(),
                r#"{"type":"interpolated","argument":{"type":"square","argument":{"type":"y_clamped_gradient","from_y":0,"to_y":8,"from_value":0,"to_value":8}}}"#.into(),
            ),
            (
                "minecraft:explicit".into(),
                r#"{"type":"interpolated","input":{"type":"square","argument":{"type":"y_clamped_gradient","from_y":0,"to_y":8,"from_value":0,"to_value":8}},"cell_size_xz":2,"cell_size_y":2}"#.into(),
            ),
        ]);
        let mut registry = DensityRegistry::from_json(&BTreeMap::new(), &densities).unwrap();
        let marker = registry.value("minecraft:marker").unwrap();
        let explicit = registry.value("minecraft:explicit").unwrap();
        let before = DensityCompiler::new(registry.graph().clone());
        let mut context = SamplerContext::default();
        // The 1.21.5 marker is a pass-through: square(4) is 16 at y = 4.
        assert_eq!(
            before
                .compile_raw(marker)
                .unwrap()
                .sample_value(&mut context, [0, 4, 0])
                .unwrap(),
            16.0
        );
        // The explicit 2-block cell interpolates square(0) = 0 and square(2) = 4.
        assert_eq!(
            before
                .compile_raw(explicit)
                .unwrap()
                .sample_value(&mut context, [0, 1, 0])
                .unwrap(),
            2.0
        );
        assert_eq!(registry.resolve_interpolated_markers(4, 8), 1);
        let after = DensityCompiler::new(registry.into_graph());
        let mut context = SamplerContext::default();
        // Interpolating the square over [0, 8] gives (0 + 64) / 2 at y = 4.
        assert_eq!(
            after
                .compile_raw(marker)
                .unwrap()
                .sample_value(&mut context, [0, 4, 0])
                .unwrap(),
            32.0
        );
        // The explicit node keeps its own cell sizes and interpolation behavior.
        assert_eq!(
            after
                .compile_raw(explicit)
                .unwrap()
                .sample_value(&mut context, [0, 1, 0])
                .unwrap(),
            2.0
        );
        assert_eq!(
            after
                .compile_raw(explicit)
                .unwrap()
                .sample_value(&mut context, [0, 4, 0])
                .unwrap(),
            16.0
        );
    }
}
