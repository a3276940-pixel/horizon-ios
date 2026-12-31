//! Immutable density definitions and the first integrated compiler operations.
//! Seeded noise registration is supported; serialized codecs and remaining
//! function kinds are pending.
use super::arithmetic::{java_max, java_min};
use super::*;
use std::collections::{BTreeSet, HashMap};
mod compiler;
mod seeded;
#[cfg(test)]
mod tests;
pub use compiler::DensityCompiler;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FunctionId(usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoiseId(usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HolderId(usize);

#[derive(Clone, Copy, Debug)]
pub enum GraphUnary {
    Abs,
    Square,
    Cube,
    HalfNegative,
    QuarterNegative,
    Reciprocal,
    Negate,
    Squeeze,
    Sign,
    Log,
    Sqrt,
}
impl GraphUnary {
    fn operation(self) -> UnaryOp {
        match self {
            Self::Abs => UnaryOp::Abs,
            Self::Square => UnaryOp::Square,
            Self::Cube => UnaryOp::Cube,
            Self::HalfNegative => UnaryOp::LeakyRelu(0.5),
            Self::QuarterNegative => UnaryOp::LeakyRelu(0.25),
            Self::Reciprocal => UnaryOp::Reciprocal,
            Self::Negate => UnaryOp::Negate,
            Self::Squeeze => UnaryOp::Squeeze,
            Self::Sign => UnaryOp::Sign,
            Self::Log => UnaryOp::Log,
            Self::Sqrt => UnaryOp::Sqrt,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphBinary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Minimum,
    Maximum,
}

/// References belong to the graph that creates them. New nodes may refer only
/// to existing immutable nodes, keeping the definition graph acyclic.
#[derive(Clone, Debug)]
pub enum GraphNode {
    Constant(f64),
    Spline(CubicSpline<FunctionId>),
    Noise {
        noise: NoiseId,
        xz_scale: f64,
        y_scale: f64,
        shift_x: FunctionId,
        shift_y: FunctionId,
        shift_z: FunctionId,
    },
    OffsetNoise {
        noise: NoiseId,
        kind: ShiftNoiseKind,
    },
    BlendedNoise(BlendedNoise),
    EndIslands(EndIslandMode),
    WorldField(WorldField),
    BlendDensity(FunctionId),
    /// A direct holder compares by value; a registry holder by identity.
    Reference {
        input: FunctionId,
        holder: Option<HolderId>,
    },
    Gradient {
        axis: Axis,
        tiling: TilingMode,
        from: i32,
        to: i32,
        low: f64,
        high: f64,
    },
    Unary {
        kind: GraphUnary,
        input: FunctionId,
    },
    Binary {
        kind: GraphBinary,
        left: FunctionId,
        right: FunctionId,
    },
    Round {
        mode: RoundMode,
        input: FunctionId,
        multiple: FunctionId,
    },
    Power {
        base: FunctionId,
        exponent: FunctionId,
    },
    Clamp {
        input: FunctionId,
        min: f64,
        max: f64,
    },
    Choice {
        input: FunctionId,
        min: f64,
        max: f64,
        inside: FunctionId,
        outside: FunctionId,
    },
    Lerp {
        alpha: FunctionId,
        first: FunctionId,
        second: FunctionId,
    },
    Slice {
        axis: Axis,
        coordinate: i32,
        input: FunctionId,
    },
    Cache(FunctionId),
    Interpolated {
        input: FunctionId,
        xz: i32,
        y: i32,
    },
    Surface {
        density: FunctionId,
        upper: FunctionId,
        lower: i32,
        height: i32,
    },
    IntervalSelect {
        input: FunctionId,
        thresholds: Arc<[f64]>,
        branches: Vec<FunctionId>,
    },
    DistanceToPoint {
        point: [i32; 3],
        metric: DistanceMetric,
    },
    WeirdScaledSampler {
        input: FunctionId,
        noise: NoiseId,
        mapper: SpaghettiRarity,
    },
    Marker {
        kind: MarkerKind,
        input: FunctionId,
    },
}

/// 1.21.5 `DensityFunctions.Marker.Type`: marker wrappers are transparent to
/// direct scalar evaluation and differ only in NoiseChunk cache lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkerKind {
    Interpolated,
    FlatCache,
    Cache2D,
    CacheOnce,
    CacheAllInCell,
}
impl GraphNode {
    fn children_mut(&mut self) -> Vec<&mut FunctionId> {
        match self {
            Self::Spline(spline) => spline.coordinates_mut(),
            Self::Constant(_)
            | Self::Gradient { .. }
            | Self::DistanceToPoint { .. }
            | Self::OffsetNoise { .. }
            | Self::BlendedNoise(_)
            | Self::EndIslands(_)
            | Self::WorldField(_) => vec![],
            Self::Noise {
                shift_x,
                shift_y,
                shift_z,
                ..
            } => vec![shift_x, shift_y, shift_z],
            Self::Reference { input, .. }
            | Self::Unary { input, .. }
            | Self::Clamp { input, .. }
            | Self::Slice { input, .. }
            | Self::Cache(input)
            | Self::BlendDensity(input)
            | Self::WeirdScaledSampler { input, .. }
            | Self::Marker { input, .. }
            | Self::Interpolated { input, .. } => vec![input],
            Self::Binary { left, right, .. } => vec![left, right],
            Self::Round {
                input, multiple, ..
            } => vec![input, multiple],
            Self::Power { base, exponent } => vec![base, exponent],
            Self::Choice {
                input,
                inside,
                outside,
                ..
            } => vec![input, inside, outside],
            Self::Lerp {
                alpha,
                first,
                second,
            } => vec![alpha, first, second],
            Self::Surface { density, upper, .. } => vec![density, upper],
            Self::IntervalSelect {
                input, branches, ..
            } => std::iter::once(input).chain(branches.iter_mut()).collect(),
        }
    }
    fn key(&self) -> Vec<u64> {
        let i = |v: i32| u64::from(v as u32);
        let d = |v: f64| {
            if v.is_nan() {
                0x7ff8_0000_0000_0000
            } else {
                v.to_bits()
            }
        };
        let id = |v: FunctionId| v.0 as u64;
        match *self {
            Self::Reference { input, holder } => match holder {
                Some(holder) => vec![22, 1, holder.0 as u64],
                None => vec![22, 0, id(input)],
            },
            Self::EndIslands(mode) => vec![17, mode as u64],
            Self::WorldField(field) => vec![20, field as u64],
            Self::BlendDensity(input) => vec![21, id(input)],
            Self::Power { base, exponent } => vec![19, id(base), id(exponent)],
            Self::Round {
                mode,
                input,
                multiple,
            } => vec![18, mode as u64, id(input), id(multiple)],
            Self::Noise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => vec![
                14,
                noise.0 as u64,
                d(xz_scale),
                d(y_scale),
                id(shift_x),
                id(shift_y),
                id(shift_z),
            ],
            Self::OffsetNoise { noise, kind } => vec![15, noise.0 as u64, kind as u64],
            Self::BlendedNoise(v) => vec![
                16,
                d(v.xz_scale),
                d(v.y_scale),
                d(v.xz_factor),
                d(v.y_factor),
                d(v.smear_scale_multiplier),
            ],
            Self::Spline(ref spline) => {
                fn append(spline: &CubicSpline<FunctionId>, key: &mut Vec<u64>) {
                    let bits =
                        |v: f32| u64::from(if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() });
                    match spline {
                        CubicSpline::Constant(value) => key.extend([0, bits(*value)]),
                        CubicSpline::Multipoint(node) => {
                            key.extend([1, node.coordinate.0 as u64, node.points.len() as u64]);
                            for point in &node.points {
                                key.extend([bits(point.location), bits(point.derivative)]);
                                append(&point.value, key);
                            }
                        }
                    }
                }
                let mut key = vec![13];
                append(spline, &mut key);
                key
            }
            Self::Constant(v) => vec![0, d(v)],
            Self::Gradient {
                axis,
                tiling,
                from,
                to,
                low,
                high,
            } => vec![
                1,
                axis as u64,
                tiling as u64,
                i(from),
                i(to),
                d(low),
                d(high),
            ],
            Self::Unary { kind, input } => vec![2, kind as u64, id(input)],
            Self::Binary { kind, left, right } => vec![3, kind as u64, id(left), id(right)],
            Self::Clamp { input, min, max } => vec![4, id(input), d(min), d(max)],
            Self::Choice {
                input,
                min,
                max,
                inside,
                outside,
            } => vec![5, id(input), d(min), d(max), id(inside), id(outside)],
            Self::Lerp {
                alpha,
                first,
                second,
            } => vec![6, id(alpha), id(first), id(second)],
            Self::Slice {
                axis,
                coordinate,
                input,
            } => vec![7, axis as u64, i(coordinate), id(input)],
            Self::Cache(input) => vec![8, id(input)],
            Self::Interpolated { input, xz, y } => vec![9, id(input), i(xz), i(y)],
            Self::Surface {
                density,
                upper,
                lower,
                height,
            } => vec![10, id(density), id(upper), i(lower), i(height)],
            Self::IntervalSelect {
                input,
                ref thresholds,
                ref branches,
            } => {
                let mut key = vec![11, id(input), thresholds.len() as u64];
                key.push(if thresholds.iter().any(|v| v.is_nan()) {
                    Arc::as_ptr(thresholds) as *const f64 as usize as u64
                } else {
                    0
                });
                key.extend(thresholds.iter().map(|v| if *v == 0.0 { 0 } else { d(*v) }));
                key.extend(branches.iter().copied().map(id));
                key
            }
            Self::DistanceToPoint { point, metric } => {
                vec![12, i(point[0]), i(point[1]), i(point[2]), metric as u64]
            }
            Self::WeirdScaledSampler {
                input,
                noise,
                mapper,
            } => vec![24, id(input), noise.0 as u64, mapper as u64],
            Self::Marker { kind, input } => vec![23, kind as u64, id(input)],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompileError {
    UnknownFunction,
    NestingTooDeep,
    InvalidAxes,
    UnpreparedCache,
    InvalidIntervals,
    UnknownNoise,
    DuplicateNoise,
    DuplicateFunction,
    UnknownHolder,
    MissingSeededContext,
    PoisonedNoiseCache,
    Noise(crate::noise::NoiseBuildError),
    Noise1215(crate::noise::v1215::NoiseError),
    Spline(SplineError),
    Range(IntervalError),
    Sample(SampleError),
}
impl From<IntervalError> for CompileError {
    fn from(e: IntervalError) -> Self {
        Self::Range(e)
    }
}
impl From<SampleError> for CompileError {
    fn from(e: SampleError) -> Self {
        Self::Sample(e)
    }
}
impl From<SplineError> for CompileError {
    fn from(e: SplineError) -> Self {
        Self::Spline(e)
    }
}
impl From<crate::noise::NoiseBuildError> for CompileError {
    fn from(e: crate::noise::NoiseBuildError) -> Self {
        Self::Noise(e)
    }
}
impl From<crate::noise::v1215::NoiseError> for CompileError {
    fn from(e: crate::noise::v1215::NoiseError) -> Self {
        Self::Noise1215(e)
    }
}
impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "density graph compilation failed: {self:?}")
    }
}
impl std::error::Error for CompileError {}

#[derive(Clone, Debug)]
enum Definition {
    Node(GraphNode),
    Bound {
        sampler: Arc<dyn DensitySampler>,
        range: Interval,
        axes: u8,
        declared_raw: (f64, f64),
        declared_mapped: (f64, f64),
    },
}
#[derive(Clone, Debug)]
struct Entry {
    definition: Definition,
    depth: usize,
    equality_id: FunctionId,
    hash_variant: bool,
}
#[derive(Clone, Debug, Default)]
pub struct DensityGraph {
    entries: Vec<Entry>,
    interned: HashMap<(Vec<u64>, bool), FunctionId>,
    equal: HashMap<Vec<u64>, FunctionId>,
    noises: Vec<seeded::NoiseEntry>,
    noise_names: HashMap<String, NoiseId>,
    holders: Vec<FunctionId>,
    function_names: HashMap<String, FunctionId>,
}
impl DensityGraph {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, node: GraphNode) -> Result<FunctionId, CompileError> {
        if let GraphNode::Reference {
            input,
            holder: Some(holder),
        } = node
        {
            if self.holders.get(holder.0) != Some(&input) {
                return Err(CompileError::UnknownHolder);
            }
        }
        if let GraphNode::Noise { noise, .. }
        | GraphNode::OffsetNoise { noise, .. }
        | GraphNode::WeirdScaledSampler { noise, .. } = node
        {
            self.noise_entry(noise)?;
        }
        if let GraphNode::IntervalSelect {
            thresholds,
            branches,
            ..
        } = &node
        {
            if branches.len() != thresholds.len().saturating_add(1) || branches.len() > 256 {
                return Err(CompileError::InvalidIntervals);
            }
        }
        // Fastutil threshold lists compare zeros numerically but hash their
        // signed bits. Among equal definitions, the only possible hash delta
        // is 0x80000000. Java record/list hashes use odd (31) multipliers, so
        // these deltas XOR through children and cancel in pairs. Keep equality
        // classes separate from this hash variant to reproduce Java map reuse,
        // including equal parents whose differing child hashes cancel.
        let mut hash_variant = match &node {
            GraphNode::IntervalSelect { thresholds, .. } => {
                thresholds
                    .iter()
                    .filter(|v| v.to_bits() == 0x8000_0000_0000_0000)
                    .count()
                    % 2
                    != 0
            }
            _ => false,
        };
        let mut canonical = node.clone();
        let mut depth = if let GraphNode::Spline(spline) = &node {
            fn spline_depth(
                spline: &CubicSpline<FunctionId>,
                graph: &DensityGraph,
            ) -> Result<usize, CompileError> {
                Ok(match spline {
                    CubicSpline::Constant(_) => 0,
                    CubicSpline::Multipoint(node) => {
                        let mut depth = graph.entry(node.coordinate)?.depth;
                        for point in &node.points {
                            depth = depth.max(spline_depth(&point.value, graph)?);
                        }
                        depth + 1
                    }
                })
            }
            spline_depth(spline, self)? + 1
        } else {
            1
        };
        for child in canonical.children_mut() {
            let entry = self.entry(*child)?;
            depth = depth.max(entry.depth + 1);
            // Registry references hash their holder identity, not its value.
            if !matches!(
                node,
                GraphNode::Reference {
                    holder: Some(_),
                    ..
                }
            ) {
                hash_variant ^= entry.hash_variant;
            }
            *child = entry.equality_id;
        }
        let key = canonical.key();
        if let Some(id) = self.interned.get(&(key.clone(), hash_variant)) {
            return Ok(*id);
        }
        if depth > 256 {
            return Err(CompileError::NestingTooDeep);
        }
        let id = FunctionId(self.entries.len());
        let equality_id = *self.equal.entry(key.clone()).or_insert(id);
        self.entries.push(Entry {
            definition: Definition::Node(node),
            depth,
            equality_id,
            hash_variant,
        });
        self.interned.insert((key, hash_variant), id);
        Ok(id)
    }
    /// Rewrites every pass-through 1.21.5 `interpolated` marker (`MarkerKind::Interpolated`)
    /// in place into an explicit `GraphNode::Interpolated` node with the given block cell
    /// sizes. Explicit `GraphNode::Interpolated` nodes and other marker kinds are unchanged.
    /// Returns the number of rewritten nodes. Callers must pass positive cell sizes.
    pub fn resolve_interpolated_markers(&mut self, cell_xz: i32, cell_y: i32) -> usize {
        let mut rewritten = 0;
        for entry in &mut self.entries {
            let replacement = match &entry.definition {
                Definition::Node(GraphNode::Marker {
                    kind: MarkerKind::Interpolated,
                    input,
                }) => Some(GraphNode::Interpolated {
                    input: *input,
                    xz: cell_xz,
                    y: cell_y,
                }),
                _ => None,
            };
            if let Some(node) = replacement {
                entry.definition = Definition::Node(node);
                rewritten += 1;
            }
        }
        // Rebuild interning and equality maps from the rewritten definitions so
        // stale marker keys disappear and later inserts canonicalize against
        // the current nodes while keeping the original entry metadata.
        self.interned.clear();
        self.equal.clear();
        for (index, entry) in self.entries.iter().enumerate() {
            let Definition::Node(node) = &entry.definition else {
                continue;
            };
            let mut canonical = node.clone();
            for child in canonical.children_mut() {
                if let Ok(child_entry) = self.entry(*child) {
                    *child = child_entry.equality_id;
                }
            }
            let key = canonical.key();
            let id = FunctionId(index);
            self.interned
                .entry((key.clone(), entry.hash_variant))
                .or_insert(id);
            self.equal.entry(key).or_insert(entry.equality_id);
        }
        rewritten
    }
    /// Bind a precompiled input with its declared range and axis dependency
    /// mask (X=1, Y=2, Z=4). Each binding has distinct function identity.
    pub fn bind(
        &mut self,
        sampler: Arc<dyn DensitySampler>,
        range: Interval,
        axes: u8,
    ) -> Result<FunctionId, CompileError> {
        let pair = (range.min(), range.max());
        self.bind_declared(sampler, range, axes, pair, pair)
    }
    /// Bind with separate raw and RandomState-mapped 1.21.5 min/max metadata.
    pub(crate) fn bind_declared(
        &mut self,
        sampler: Arc<dyn DensitySampler>,
        range: Interval,
        axes: u8,
        declared_raw: (f64, f64),
        declared_mapped: (f64, f64),
    ) -> Result<FunctionId, CompileError> {
        if axes & !7 != 0 {
            return Err(CompileError::InvalidAxes);
        }
        let id = FunctionId(self.entries.len());
        self.entries.push(Entry {
            definition: Definition::Bound {
                sampler,
                range,
                axes,
                declared_raw,
                declared_mapped,
            },
            depth: 1,
            equality_id: id,
            hash_variant: false,
        });
        Ok(id)
    }
    fn entry(&self, id: FunctionId) -> Result<&Entry, CompileError> {
        self.entries.get(id.0).ok_or(CompileError::UnknownFunction)
    }
    /// Register a noise under its canonical namespaced registry identifier.
    /// Definitions and names are immutable after registration.
    pub fn register_noise(
        &mut self,
        name: String,
        definition: crate::noise::v1215::NoiseParameters,
    ) -> Result<NoiseId, CompileError> {
        if self.noise_names.contains_key(&name) {
            return Err(CompileError::DuplicateNoise);
        }
        let id = NoiseId(self.noises.len());
        self.noise_names.insert(name.clone(), id);
        let max_value = seeded::noise_parameters_max_value(&definition);
        self.noises.push(seeded::NoiseEntry {
            name,
            definition,
            max_value,
        });
        Ok(id)
    }
    /// Register an inline 1.21.5 noise definition. Inline noise holders have no
    /// registry key, so RandomState wiring cannot instantiate them; they are
    /// accepted for codec decoding but cannot be executed by a seeded compile.
    pub fn register_anonymous_noise(
        &mut self,
        definition: crate::noise::v1215::NoiseParameters,
    ) -> NoiseId {
        let id = NoiseId(self.noises.len());
        let max_value = seeded::noise_parameters_max_value(&definition);
        self.noises.push(seeded::NoiseEntry {
            name: String::new(),
            definition,
            max_value,
        });
        id
    }
    /// Register an immutable named density value and return its holder wrapper.
    /// Names must already be canonical namespaced registry identifiers.
    pub fn register_function(
        &mut self,
        name: String,
        input: FunctionId,
    ) -> Result<FunctionId, CompileError> {
        if self.function_names.contains_key(&name) {
            return Err(CompileError::DuplicateFunction);
        }
        self.entry(input)?;
        let holder = HolderId(self.holders.len());
        self.holders.push(input);
        let result = self.insert(GraphNode::Reference {
            input,
            holder: Some(holder),
        });
        match result {
            Ok(id) => {
                self.function_names.insert(name, id);
                Ok(id)
            }
            Err(error) => {
                self.holders.pop();
                Err(error)
            }
        }
    }
    pub fn function(&self, name: &str) -> Option<FunctionId> {
        self.function_names.get(name).copied()
    }
    fn noise_entry(&self, id: NoiseId) -> Result<&seeded::NoiseEntry, CompileError> {
        self.noises.get(id.0).ok_or(CompileError::UnknownNoise)
    }
    /// Vanilla definition equality, separate from interned identity. Interval
    /// threshold lists can compare equal despite having different Java hashes.
    pub fn java_equals(&self, left: FunctionId, right: FunctionId) -> Result<bool, CompileError> {
        Ok(self.entry(left)?.equality_id == self.entry(right)?.equality_id)
    }
    pub fn domain_axes(&self, id: FunctionId) -> Result<u8, CompileError> {
        let mut node = match &self.entry(id)?.definition {
            Definition::Bound { axes, .. } => return Ok(*axes),
            Definition::Node(node) => node.clone(),
        };
        let mask = match node {
            GraphNode::EndIslands(_) => return Ok(5),
            GraphNode::WeirdScaledSampler { .. } => return Ok(7),
            GraphNode::WorldField(field) => return Ok(field.domain_axes()),
            GraphNode::OffsetNoise { kind, .. } => {
                return Ok(if kind == ShiftNoiseKind::Shift { 7 } else { 5 });
            }
            GraphNode::BlendedNoise(_) => return Ok(7),
            GraphNode::Noise {
                xz_scale, y_scale, ..
            } => {
                let mut axes = if xz_scale == 0.0 { 0 } else { 5 };
                if y_scale != 0.0 {
                    axes |= 2;
                }
                for child in node.children_mut() {
                    axes |= self.domain_axes(*child)?;
                }
                return Ok(axes);
            }
            GraphNode::Constant(_) => return Ok(0),
            GraphNode::Gradient { axis, .. } => return Ok(1 << axis as u8),
            GraphNode::DistanceToPoint { .. } => return Ok(7),
            GraphNode::Slice { axis, .. } => !(1 << axis as u8),
            GraphNode::Surface { .. } => !2,
            _ => 7,
        };
        let mut axes = 0;
        for child in node.children_mut() {
            axes |= self.domain_axes(*child)?;
        }
        Ok(axes & mask)
    }
    pub fn range(&self, id: FunctionId) -> Result<Interval, CompileError> {
        let node = match &self.entry(id)?.definition {
            Definition::Bound { range, .. } => return Ok(*range),
            Definition::Node(node) => node,
        };
        Ok(match *node {
            GraphNode::EndIslands(_) => Interval::new(-0.84375, 0.5625)?,
            GraphNode::WeirdScaledSampler { noise, mapper, .. } => {
                let max = mapper.max_rarity() * self.noise_entry(noise)?.max_value;
                Interval::new(0.0, max)?
            }
            GraphNode::WorldField(field) => field.range(),
            GraphNode::Noise { noise, .. } => {
                let max = self.noise_entry(noise)?.max_value;
                Interval::new(-max, max)?
            }
            GraphNode::OffsetNoise { noise, .. } => {
                let max = self.noise_entry(noise)?.max_value;
                Interval::new(-max, max)?.multiply_range(Interval::exact(4.0)?)
            }
            GraphNode::BlendedNoise(definition) => definition.range()?,
            GraphNode::Spline(ref spline) => spline.try_range(&mut |id| self.range(id))?,
            GraphNode::Constant(v) => Interval::exact(v)?,
            GraphNode::Gradient { low, high, .. } => Interval::encapsulating_values(low, high),
            GraphNode::DistanceToPoint { .. } => Interval::new(0.0, f64::INFINITY)?,
            GraphNode::IntervalSelect { ref branches, .. } => {
                let ranges = branches
                    .iter()
                    .map(|id| self.range(*id))
                    .collect::<Result<Vec<_>, _>>()?;
                Interval::encapsulating(&ranges)?
            }
            GraphNode::Unary { kind, input } => {
                let range = self.range(input)?;
                match kind {
                    GraphUnary::Abs => range.abs(),
                    GraphUnary::Square => range.square(),
                    GraphUnary::Reciprocal => range.reciprocal(),
                    GraphUnary::Sign => range.sign(),
                    GraphUnary::Negate => Interval::exact(0.0)?.subtract_range(range),
                    GraphUnary::Log => range.log()?,
                    GraphUnary::Sqrt => range.power(Interval::exact(0.5)?),
                    _ => range.map_monotonic(|v| kind.operation().apply(v))?,
                }
            }
            GraphNode::Binary { kind, left, right } => {
                let left = self.range(left)?;
                let right = self.range(right)?;
                match kind {
                    GraphBinary::Add => left.add_range(right),
                    GraphBinary::Subtract => left.subtract_range(right),
                    GraphBinary::Multiply => left.multiply_range(right),
                    GraphBinary::Divide => left.divide_range(right),
                    GraphBinary::Minimum => left.minimum(right),
                    GraphBinary::Maximum => left.maximum(right),
                }
            }
            GraphNode::Round {
                mode,
                input,
                multiple,
            } => {
                let multiple = self.range(multiple)?;
                self.range(input)?
                    .divide_range(multiple)
                    .map_monotonic(|v| mode.integer(v))?
                    .multiply_range(multiple)
            }
            GraphNode::Power { base, exponent } => self.range(base)?.power(self.range(exponent)?),
            GraphNode::Clamp { input, min, max } => self.range(input)?.clamp(min, max)?,
            GraphNode::Choice {
                inside, outside, ..
            } => Interval::encapsulating(&[self.range(inside)?, self.range(outside)?])?,
            GraphNode::Lerp {
                alpha,
                first,
                second,
            } => self
                .range(alpha)?
                .lerp_ranges(self.range(first)?, self.range(second)?),
            GraphNode::Slice { input, .. }
            | GraphNode::Cache(input)
            | GraphNode::BlendDensity(input)
            | GraphNode::Reference { input, .. }
            | GraphNode::Marker { input, .. }
            | GraphNode::Interpolated { input, .. } => self.range(input)?,
            GraphNode::Surface { upper, lower, .. } => Interval::new(
                f64::from(lower),
                super::arithmetic::java_max(f64::from(lower), self.range(upper)?.max()),
            )?,
        })
    }
    fn noise_declared_max(
        &self,
        id: NoiseId,
        legacy_max: &dyn Fn(NoiseId) -> Option<f64>,
    ) -> Result<f64, CompileError> {
        Ok(legacy_max(id).unwrap_or(self.noise_entry(id)?.max_value))
    }
    /// Whether RandomState's NoiseWiringHelper mapAll would visit this
    /// definition: trees containing a noise holder, blended noise, end
    /// islands or a weird scaled sampler are wired; pure subtrees are not.
    pub fn contains_wiring(&self, id: FunctionId) -> Result<bool, CompileError> {
        fn visit(
            graph: &DensityGraph,
            id: FunctionId,
            memo: &mut [Option<bool>],
        ) -> Result<bool, CompileError> {
            if let Some(value) = memo[id.0] {
                return Ok(value);
            }
            let node = match &graph.entry(id)?.definition {
                Definition::Bound { .. } => {
                    memo[id.0] = Some(false);
                    return Ok(false);
                }
                Definition::Node(node) => node,
            };
            let mut value = matches!(
                node,
                GraphNode::Noise { .. }
                    | GraphNode::OffsetNoise { .. }
                    | GraphNode::BlendedNoise(_)
                    | GraphNode::EndIslands(_)
                    | GraphNode::WeirdScaledSampler { .. }
            );
            let mut copy = node.clone();
            for child in copy.children_mut() {
                if visit(graph, *child, memo)? {
                    value = true;
                }
            }
            memo[id.0] = Some(value);
            Ok(value)
        }
        let mut memo = vec![None; self.entries.len()];
        visit(self, id, &mut memo)
    }
    fn direct_constant(&self, id: FunctionId) -> Option<f64> {
        match &self.entries.get(id.0)?.definition {
            Definition::Node(GraphNode::Constant(value)) => Some(*value),
            _ => None,
        }
    }
    /// 1.21.5 `DensityFunction.minValue()` / `maxValue()` pairs for declared
    /// metadata, preserving raw endpoints (including inverted clamp bounds,
    /// infinities, signed zeros and NaNs) that the interval wrapper
    /// canonicalizes or rejects. `legacy_max` supplies RandomState's legacy
    /// noise substitutions.
    pub fn declared_range(
        &self,
        id: FunctionId,
        legacy_max: &dyn Fn(NoiseId) -> Option<f64>,
    ) -> Result<(f64, f64), CompileError> {
        let mapped = self.contains_wiring(id)?;
        self.declared_range_with(id, legacy_max, mapped)
    }
    /// Declared min/max for one explicit mapAll view: `mapped` selects the
    /// bounds of RandomState.NoiseWiringHelper's mapAll rewrite (including
    /// MulOrAdd's argument-based range recalculation); `false` selects the
    /// raw constructors' stored bounds.
    pub fn declared_range_with(
        &self,
        id: FunctionId,
        legacy_max: &dyn Fn(NoiseId) -> Option<f64>,
        mapped: bool,
    ) -> Result<(f64, f64), CompileError> {
        let node = match &self.entry(id)?.definition {
            Definition::Bound {
                declared_raw,
                declared_mapped,
                ..
            } => {
                return Ok(if mapped {
                    *declared_mapped
                } else {
                    *declared_raw
                });
            }
            Definition::Node(node) => node,
        };
        let pair = |child: FunctionId| self.declared_range_with(child, legacy_max, mapped);
        let fallback = |id: FunctionId| self.range(id).map(|r| (r.min(), r.max()));
        fn clamp(value: f64, min: f64, max: f64) -> f64 {
            if value < min {
                min
            } else {
                java_min(value, max)
            }
        }
        fn half_negative(value: f64) -> f64 {
            if value > 0.0 { value } else { value * 0.5 }
        }
        fn quarter_negative(value: f64) -> f64 {
            if value > 0.0 { value } else { value * 0.25 }
        }
        fn squeeze(value: f64) -> f64 {
            let value = clamp(value, -1.0, 1.0);
            value / 2.0 - value * value * value / 24.0
        }
        Ok(match *node {
            GraphNode::Constant(value) => (value, value),
            GraphNode::Reference { input, .. }
            | GraphNode::Marker { input, .. }
            | GraphNode::Cache(input)
            | GraphNode::Interpolated { input, .. }
            | GraphNode::Slice { input, .. } => return pair(input),
            GraphNode::Gradient { low, high, .. } => (java_min(low, high), java_max(low, high)),
            GraphNode::EndIslands(_) => (-0.84375, 0.5625),
            GraphNode::WorldField(field) => match field {
                WorldField::BlendAlpha => (1.0, 1.0),
                WorldField::BlendOffset => (0.0, 0.0),
                WorldField::Beardifier => (0.0, 0.0),
            },
            GraphNode::BlendDensity(_) => (f64::NEG_INFINITY, f64::INFINITY),
            GraphNode::Noise { noise, .. } => {
                let max = self.noise_declared_max(noise, legacy_max)?;
                (-max, max)
            }
            GraphNode::OffsetNoise { noise, .. } => {
                let max = self.noise_declared_max(noise, legacy_max)? * 4.0;
                (-max, max)
            }
            GraphNode::BlendedNoise(definition) => {
                let max = definition.max_value();
                (-max, max)
            }
            GraphNode::WeirdScaledSampler { noise, mapper, .. } => {
                let max = mapper.max_rarity() * self.noise_declared_max(noise, legacy_max)?;
                (0.0, max)
            }
            GraphNode::Unary { kind, input } => {
                let (min, max) = pair(input)?;
                match kind {
                    GraphUnary::Abs => (java_max(0.0, min), java_max(min.abs(), max.abs())),
                    GraphUnary::Square => (java_max(0.0, min), java_max(min * min, max * max)),
                    GraphUnary::Cube => (min * min * min, max * max * max),
                    GraphUnary::HalfNegative => (half_negative(min), half_negative(max)),
                    GraphUnary::QuarterNegative => (quarter_negative(min), quarter_negative(max)),
                    GraphUnary::Squeeze => (squeeze(min), squeeze(max)),
                    _ => return fallback(id),
                }
            }
            GraphNode::Binary { kind, left, right } => {
                if matches!(kind, GraphBinary::Subtract | GraphBinary::Divide) {
                    return fallback(id);
                }
                // 1.21.5 MulOrAdd.mapAll recomputes ADD/MUL bounds from the
                // non-constant input and argument. Raw TwoArgumentSimpleFunction
                // creation always uses the general range formula.
                if mapped && matches!(kind, GraphBinary::Add | GraphBinary::Multiply) {
                    let argument = if let Some(value) = self.direct_constant(left) {
                        Some((value, right))
                    } else {
                        self.direct_constant(right).map(|value| (value, left))
                    };
                    if let Some((argument, input)) = argument {
                        let (input_min, input_max) = pair(input)?;
                        return Ok(match kind {
                            GraphBinary::Add => (input_min + argument, input_max + argument),
                            GraphBinary::Multiply => {
                                if argument >= 0.0 {
                                    (input_min * argument, input_max * argument)
                                } else {
                                    (input_max * argument, input_min * argument)
                                }
                            }
                            _ => unreachable!(),
                        });
                    }
                }
                let (left_min, left_max) = pair(left)?;
                let (right_min, right_max) = pair(right)?;
                match kind {
                    GraphBinary::Add => (left_min + right_min, left_max + right_max),
                    GraphBinary::Multiply => (
                        if left_min > 0.0 && right_min > 0.0 {
                            left_min * right_min
                        } else if left_max < 0.0 && right_max < 0.0 {
                            left_max * right_max
                        } else {
                            java_min(left_min * right_max, left_max * right_min)
                        },
                        if left_min > 0.0 && right_min > 0.0 {
                            left_max * right_max
                        } else if left_max < 0.0 && right_max < 0.0 {
                            left_min * right_min
                        } else {
                            java_max(left_min * right_min, left_max * right_max)
                        },
                    ),
                    GraphBinary::Minimum => {
                        (java_min(left_min, right_min), java_min(left_max, right_max))
                    }
                    GraphBinary::Maximum => {
                        (java_max(left_min, right_min), java_max(left_max, right_max))
                    }
                    GraphBinary::Subtract | GraphBinary::Divide => unreachable!(),
                }
            }
            GraphNode::Clamp { min, max, .. } => (min, max),
            GraphNode::Choice {
                inside, outside, ..
            } => {
                let (inside_min, inside_max) = pair(inside)?;
                let (outside_min, outside_max) = pair(outside)?;
                (
                    java_min(inside_min, outside_min),
                    java_max(inside_max, outside_max),
                )
            }
            GraphNode::Spline(ref spline) => {
                let (min, max) = spline.declared_range(&mut |child| {
                    let (low, high) = pair(child)?;
                    Ok::<(f32, f32), CompileError>((low as f32, high as f32))
                })?;
                (f64::from(min), f64::from(max))
            }
            GraphNode::IntervalSelect { .. }
            | GraphNode::DistanceToPoint { .. }
            | GraphNode::Lerp { .. }
            | GraphNode::Surface { .. }
            | GraphNode::Round { .. }
            | GraphNode::Power { .. } => return fallback(id),
        })
    }
    /// Distinct 1.21.5 `Marker` nodes reachable through one root, matching
    /// the oracle's per-root identity traversal of wired functions. When
    /// `legacy_noise` marks RandomState's per-visit substituted noises
    /// (temperature/vegetation/SHIFT), the newly created NormalNoise instances
    /// break record equality, so markers above such noises are counted per
    /// occurrence rather than collapsed to one canonical object.
    pub fn marker_count_with(
        &self,
        id: FunctionId,
        legacy_noise: &dyn Fn(NoiseId) -> bool,
    ) -> Result<usize, CompileError> {
        fn sensitive(
            graph: &DensityGraph,
            id: FunctionId,
            legacy_noise: &dyn Fn(NoiseId) -> bool,
            memo: &mut Vec<Option<bool>>,
        ) -> Result<bool, CompileError> {
            if let Some(value) = memo[id.0] {
                return Ok(value);
            }
            let node = match &graph.entry(id)?.definition {
                Definition::Bound { .. } => {
                    memo[id.0] = Some(false);
                    return Ok(false);
                }
                Definition::Node(node) => node,
            };
            let mut value = match node {
                GraphNode::Noise { noise, .. }
                | GraphNode::OffsetNoise { noise, .. }
                | GraphNode::WeirdScaledSampler { noise, .. } => legacy_noise(*noise),
                _ => false,
            };
            let mut copy = node.clone();
            for child in copy.children_mut() {
                if sensitive(graph, *child, legacy_noise, memo)? {
                    value = true;
                }
            }
            memo[id.0] = Some(value);
            Ok(value)
        }
        fn collect_unique(
            graph: &DensityGraph,
            id: FunctionId,
            sensitive: &[bool],
            seen: &mut BTreeSet<usize>,
        ) -> Result<usize, CompileError> {
            if !seen.insert(id.0) {
                return Ok(0);
            }
            let node = match &graph.entry(id)?.definition {
                Definition::Bound { .. } => return Ok(0),
                Definition::Node(node) => node,
            };
            let mut count =
                usize::from(matches!(node, GraphNode::Marker { .. }) && !sensitive[id.0]);
            let mut copy = node.clone();
            for child in copy.children_mut() {
                count += collect_unique(graph, *child, sensitive, seen)?;
            }
            Ok(count)
        }
        fn occurrences(
            graph: &DensityGraph,
            id: FunctionId,
            sensitive: &[bool],
            memo: &mut Vec<Option<usize>>,
        ) -> Result<usize, CompileError> {
            if !sensitive[id.0] {
                return Ok(0);
            }
            if let Some(value) = memo[id.0] {
                return Ok(value);
            }
            let node = match &graph.entry(id)?.definition {
                Definition::Bound { .. } => return Ok(0),
                Definition::Node(node) => node,
            };
            let mut count = usize::from(matches!(node, GraphNode::Marker { .. }));
            let mut copy = node.clone();
            for child in copy.children_mut() {
                count += occurrences(graph, *child, sensitive, memo)?;
            }
            memo[id.0] = Some(count);
            Ok(count)
        }
        let length = self.entries.len();
        let mut memo = vec![None; length];
        if sensitive(self, id, legacy_noise, &mut memo)? {
            let table: Vec<bool> = memo.iter().map(|value| value.unwrap_or(false)).collect();
            let unique = collect_unique(self, id, &table, &mut BTreeSet::new())?;
            let mut occ_memo = vec![None; length];
            let repeated = occurrences(self, id, &table, &mut occ_memo)?;
            Ok(unique + repeated)
        } else {
            collect_unique(self, id, &vec![false; length], &mut BTreeSet::new())
        }
    }
    pub fn marker_count(&self, id: FunctionId) -> Result<usize, CompileError> {
        self.marker_count_with(id, &|_| false)
    }
    /// Inclusive `y` bounds outside which `id` is never positive, at any x
    /// and z, read from its shape: through registry references, a range
    /// choice whose input is a clamped `y` gradient and whose out-of-range
    /// branch is a constant `<= 0` (as vanilla's ore vein densities are).
    /// A side the gradient stays in range on is unbounded (`i32::MIN` or
    /// `i32::MAX`); `low > high` when the input is never in range. `None` for
    /// any other shape.
    pub fn positive_y_bounds(&self, id: FunctionId) -> Result<Option<[i32; 2]>, CompileError> {
        let Some(&GraphNode::Choice {
            input,
            min,
            max,
            outside,
            ..
        }) = self.resolve_references(id)?
        else {
            return Ok(None);
        };
        if !matches!(self.resolve_references(outside)?, Some(&GraphNode::Constant(value)) if value <= 0.0)
        {
            return Ok(None);
        }
        let Some(&GraphNode::Gradient {
            axis: Axis::Y,
            tiling: TilingMode::ClampToEdge,
            from,
            to,
            low,
            high,
        }) = self.resolve_references(input)?
        else {
            return Ok(None);
        };
        let (first, last) = (from.min(to), from.max(to));
        if i64::from(last) - i64::from(first) > 1 << 16 {
            return Ok(None);
        }
        // The compiled sampler's own arithmetic, at every y it varies over;
        // beyond them the clamped value is that of the nearer end.
        let gradient = GradientSampler::new(Axis::Y, TilingMode::ClampToEdge, from, to, low, high);
        let inside = |y| -> Result<bool, CompileError> {
            let value = gradient.compute(y)?;
            Ok(value >= min && value < max)
        };
        let mut bounds = [i32::MAX, i32::MIN];
        for y in first..=last {
            if inside(y)? {
                bounds[0] = bounds[0].min(y);
                bounds[1] = y;
            }
        }
        if inside(first)? {
            bounds[0] = i32::MIN;
        }
        if inside(last)? {
            bounds[1] = i32::MAX;
        }
        Ok(Some(bounds))
    }
    /// The node `id` names, past registry and direct references; `None` for
    /// a bound sampler.
    fn resolve_references(&self, mut id: FunctionId) -> Result<Option<&GraphNode>, CompileError> {
        loop {
            match &self.entry(id)?.definition {
                Definition::Node(GraphNode::Reference { input, .. }) => id = *input,
                Definition::Node(node) => return Ok(Some(node)),
                Definition::Bound { .. } => return Ok(None),
            }
        }
    }
}
