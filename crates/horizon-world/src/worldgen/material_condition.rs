//! Numeric material conditions and their column/block evaluation caches.
//!
//! This worker owns its condition caches so they cannot be reused accidentally
//! against a different column context.
mod codec;
mod density;
mod library;
mod noise;
mod rule;
use super::{
    DecodeError,
    anchor::{VerticalAnchor, WorldGenerationContext},
    material_surface::MaterialSurface,
};
use crate::registry::BlockStateId;
pub use codec::{MaterialBiomeTag, MaterialConditionReference, MaterialConditionRegistry};
pub use density::MaterialDensitySources;
use horizon_core::{
    position::BlockPos,
    random::{PositionalRandom, RandomSource},
};
pub use library::MaterialRuleLibrary;
pub use noise::MaterialNoiseSources;
use rule::CompiledRule;
pub use rule::{CompiledSurfaceRule, SurfaceVariants};
pub use rule::{MaterialRule, MaterialRuleError};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Surface inputs come from the material system. Implementations should keep
/// world configuration fixed for the lifetime of a condition worker.
pub trait MaterialSurfaceQueries {
    /// Bind a compiled density root, optionally sampling the expected chunk now.
    fn bind_density(
        &mut self,
        _sampler: Arc<dyn horizon_core::density::DensitySampler>,
        _eager: bool,
    ) -> Result<usize, DecodeError> {
        Err(DecodeError::Field("missing material density provider"))
    }
    fn density(&mut self, _index: usize, _position: BlockPos) -> Result<f64, MaterialRuleError> {
        Err(MaterialRuleError::MissingDensityProvider)
    }
    /// 1.21.5 `NoiseChunk.preliminarySurfaceLevel(blockX, blockZ)` at a
    /// 16-block surface-rule corner (the caller truncates the height to `i32`
    /// with `Mth.floor`). The position's `y` is always 0; providers are
    /// expected to return an integral preliminary level (or `i32::MAX`).
    fn preliminary_surface(&mut self, _position: BlockPos) -> Result<f64, MaterialRuleError> {
        Err(MaterialRuleError::MissingDensityProvider)
    }
    fn possible_biomes(&self) -> Option<BTreeSet<String>> {
        None
    }
    fn biome(&mut self, _position: BlockPos) -> Result<Option<Arc<str>>, MaterialRuleError> {
        Err(MaterialRuleError::MissingBiomeProvider)
    }
    /// `biome` as the index `biome_index` gives its name, for queries that
    /// number their biomes: biome conditions then compare numbers.
    fn biome_id(&mut self, _position: BlockPos) -> Result<Option<u32>, MaterialRuleError> {
        Err(MaterialRuleError::MissingBiomeProvider)
    }
    /// `Some` when `biome_id` answers: the index of the biome `name` (`None`
    /// inside when no biome has that name).
    fn biome_index(&self, _name: &str) -> Option<Option<u32>> {
        None
    }
    fn melts_frozen_ocean(
        &mut self,
        _biome: &str,
        _position: BlockPos,
        _sea_level: i32,
    ) -> Result<bool, MaterialRuleError> {
        Err(MaterialRuleError::MissingBiomeProvider)
    }
    fn cold_enough_to_snow(
        &mut self,
        _biome: &str,
        _position: BlockPos,
        _sea_level: i32,
    ) -> Result<bool, MaterialRuleError> {
        Err(MaterialRuleError::MissingBiomeProvider)
    }
    fn bind_noise(
        &mut self,
        _name: &str,
    ) -> Result<Arc<dyn horizon_core::density::NoiseSource>, DecodeError> {
        Err(DecodeError::Field("missing material noise provider"))
    }
    fn surface_depth(&mut self, x: i32, z: i32) -> i32;
    fn surface_secondary(&mut self, x: i32, z: i32) -> f64;
    fn band(&mut self, _position: BlockPos) -> Result<BlockStateId, MaterialRuleError> {
        Err(MaterialRuleError::MissingBandProvider)
    }
}
impl<T: MaterialSurfaceQueries + ?Sized> MaterialSurfaceQueries for &mut T {
    fn bind_density(
        &mut self,
        sampler: Arc<dyn horizon_core::density::DensitySampler>,
        eager: bool,
    ) -> Result<usize, DecodeError> {
        (**self).bind_density(sampler, eager)
    }
    fn density(&mut self, index: usize, position: BlockPos) -> Result<f64, MaterialRuleError> {
        (**self).density(index, position)
    }
    fn preliminary_surface(&mut self, position: BlockPos) -> Result<f64, MaterialRuleError> {
        (**self).preliminary_surface(position)
    }
    fn possible_biomes(&self) -> Option<BTreeSet<String>> {
        (**self).possible_biomes()
    }
    fn biome(&mut self, position: BlockPos) -> Result<Option<Arc<str>>, MaterialRuleError> {
        (**self).biome(position)
    }
    fn biome_id(&mut self, position: BlockPos) -> Result<Option<u32>, MaterialRuleError> {
        (**self).biome_id(position)
    }
    fn biome_index(&self, name: &str) -> Option<Option<u32>> {
        (**self).biome_index(name)
    }
    fn cold_enough_to_snow(
        &mut self,
        biome: &str,
        position: BlockPos,
        sea: i32,
    ) -> Result<bool, MaterialRuleError> {
        (**self).cold_enough_to_snow(biome, position, sea)
    }
    fn melts_frozen_ocean(
        &mut self,
        biome: &str,
        position: BlockPos,
        sea: i32,
    ) -> Result<bool, MaterialRuleError> {
        (**self).melts_frozen_ocean(biome, position, sea)
    }
    fn bind_noise(
        &mut self,
        name: &str,
    ) -> Result<Arc<dyn horizon_core::density::NoiseSource>, DecodeError> {
        (**self).bind_noise(name)
    }
    fn surface_depth(&mut self, x: i32, z: i32) -> i32 {
        (**self).surface_depth(x, z)
    }
    fn surface_secondary(&mut self, x: i32, z: i32) -> f64 {
        (**self).surface_secondary(x, z)
    }
    fn band(&mut self, position: BlockPos) -> Result<BlockStateId, MaterialRuleError> {
        (**self).band(position)
    }
}
impl<P: PositionalRandom> MaterialSurfaceQueries for MaterialSurface<P> {
    fn band(&mut self, position: BlockPos) -> Result<BlockStateId, MaterialRuleError> {
        MaterialSurface::band(self, [position.x, position.y, position.z])
            .ok_or(MaterialRuleError::InvalidBandIndex)
    }
    fn surface_depth(&mut self, x: i32, z: i32) -> i32 {
        MaterialSurface::surface_depth(self, x, z)
    }
    fn surface_secondary(&mut self, x: i32, z: i32) -> f64 {
        MaterialSurface::surface_secondary(self, x, z)
    }
}

#[derive(Clone, Debug)]
pub enum MaterialCondition {
    Hole,
    Steep,
    Biome(Vec<String>),
    BiomeTag(MaterialBiomeTag),
    Temperature,
    AbovePreliminarySurface,
    NoiseThreshold {
        noise: String,
        min: f64,
        max: f64,
        is_3d: bool,
    },
    YAbove {
        anchor: VerticalAnchor,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        ceiling: bool,
    },
    VerticalGradient {
        random_name: String,
        true_at_and_below: VerticalAnchor,
        false_at_and_above: VerticalAnchor,
    },
    Not(Box<MaterialCondition>),
    Reference(MaterialConditionReference),
}

struct Context<S> {
    surface: S,
    generation: WorldGenerationContext,
    column_revision: i64,
    block_revision: i64,
    position: BlockPos,
    gradient: [i32; 2],
    depth: i32,
    water_height: i32,
    stone_above: i32,
    stone_below: i32,
    secondary_revision: i64,
    secondary: f64,
    minimum_revision: i64,
    minimum: i32,
    temperature_revision: i64,
    temperature_result: Option<bool>,
    /// The 16-block surface cell whose four preliminary-surface corners
    /// `preliminary_levels` holds (`SurfaceRules.Context.lastPreliminarySurfaceCellOrigin`).
    preliminary_cell: Option<(i32, i32)>,
    preliminary_levels: [i32; 4],
    noises: Vec<CachedNoise>,
    noise_indices: BTreeMap<(String, bool), usize>,
    possible_biomes: Option<BTreeSet<String>>,
    biome: Option<Arc<str>>,
    biome_ready: bool,
    biome_loaded: bool,
    biome_id: Option<u32>,
}
struct CachedNoise {
    sampler: Arc<dyn horizon_core::density::NoiseSource>,
    is_3d: bool,
}
impl<S: MaterialSurfaceQueries> Context<S> {
    fn minimum_surface_level(&mut self) -> Result<i32, MaterialRuleError> {
        if self.minimum_revision != self.column_revision {
            // Vanilla stamps before sampling, including when sampling fails.
            self.minimum_revision = self.column_revision;
            let cell_x = self.position.x >> 4;
            let cell_z = self.position.z >> 4;
            if self.preliminary_cell != Some((cell_x, cell_z)) {
                // 1.21.5 SurfaceRules.Context.getMinSurfaceLevel caches four
                // 16-block-cell corner preliminary-surface levels (each the
                // quart-snapped scan of NoiseChunk.preliminarySurfaceLevel).
                // The origin is recorded before sampling so a failed corner
                // leaves the partial cache as vanilla does.
                self.preliminary_cell = Some((cell_x, cell_z));
                let x0 = cell_x.wrapping_shl(4);
                let z0 = cell_z.wrapping_shl(4);
                let x1 = cell_x.wrapping_add(1).wrapping_shl(4);
                let z1 = cell_z.wrapping_add(1).wrapping_shl(4);
                self.preliminary_levels[0] = horizon_core::noise::v1215::mth_floor(
                    self.surface.preliminary_surface(BlockPos::new(x0, 0, z0))?,
                );
                self.preliminary_levels[1] = horizon_core::noise::v1215::mth_floor(
                    self.surface.preliminary_surface(BlockPos::new(x1, 0, z0))?,
                );
                self.preliminary_levels[2] = horizon_core::noise::v1215::mth_floor(
                    self.surface.preliminary_surface(BlockPos::new(x0, 0, z1))?,
                );
                self.preliminary_levels[3] = horizon_core::noise::v1215::mth_floor(
                    self.surface.preliminary_surface(BlockPos::new(x1, 0, z1))?,
                );
            }
            // SurfaceRules.Context:
            //   Mth.floor(Mth.lerp2((blockX & 15) / 16.0F,
            //                       (blockZ & 15) / 16.0F,
            //                       cache[0], cache[1], cache[2], cache[3]))
            //   + surfaceDepth - 8   (Java int arithmetic)
            // Mth.lerp2(a, b, c0, c1, c2, c3) = lerp(b, lerp(a, c0, c1),
            // lerp(a, c2, c3)); k/16 is exact in both float and double.
            let alpha_x = f64::from((self.position.x & 15) as f32 / 16.0);
            let alpha_z = f64::from((self.position.z & 15) as f32 / 16.0);
            let [c0, c1, c2, c3] = self.preliminary_levels.map(f64::from);
            let value = horizon_core::noise::v1215::lerp2(alpha_x, alpha_z, c0, c1, c2, c3);
            let floor = horizon_core::noise::v1215::mth_floor(value);
            self.minimum = floor.wrapping_add(self.depth).wrapping_sub(8);
        }
        Ok(self.minimum)
    }
    fn biome(&mut self) -> Result<Option<Arc<str>>, MaterialRuleError> {
        // 1.21.5 `SurfaceRules.Context.updateY` assigns a `Suppliers.memoize`
        // supplier: before any updateY the field is null (a condition test
        // throws), and afterwards the first query's result (including null) is
        // cached for the Y revision, while a thrown lookup is not cached.
        if !self.biome_ready {
            return Err(MaterialRuleError::MissingBiome);
        }
        if !self.biome_loaded {
            self.biome = self.surface.biome(self.position)?;
            self.biome_loaded = true;
        }
        Ok(self.biome.clone())
    }
    /// 1.21.5 `SurfaceRules.Context.temperature`: one `LazyYCondition` per
    /// context, shared by every condition tree. A failed compute stamps the
    /// Y revision and leaves the previous result (if any) in place, exactly as
    /// `SurfaceRules.LazyCondition.test` does.
    fn temperature(&mut self) -> Result<bool, MaterialRuleError> {
        let revision = self.block_revision;
        if self.temperature_revision == revision {
            return self
                .temperature_result
                .ok_or(MaterialRuleError::CachedConditionUnavailable);
        }
        self.temperature_revision = revision;
        let biome = self.biome()?;
        let result = match biome {
            Some(biome) => self.surface.cold_enough_to_snow(
                &biome,
                self.position,
                self.generation.sea_level,
            ),
            None => Err(MaterialRuleError::MissingBiome),
        }?;
        self.temperature_result = Some(result);
        Ok(result)
    }
    fn biome_id(&mut self) -> Result<Option<u32>, MaterialRuleError> {
        if self.biome_id.is_none() {
            self.biome_id = self.surface.biome_id(self.position)?;
        }
        Ok(self.biome_id)
    }
    fn bind_noise(&mut self, name: &str, is_3d: bool) -> Result<usize, DecodeError> {
        let key = (name.to_owned(), is_3d);
        if let Some(index) = self.noise_indices.get(&key) {
            return Ok(*index);
        }
        let sampler = self.surface.bind_noise(name)?;
        let index = self.noises.len();
        self.noises.push(CachedNoise { sampler, is_3d });
        self.noise_indices.insert(key, index);
        Ok(index)
    }
    fn secondary(&mut self) -> f64 {
        if self.secondary_revision != self.column_revision {
            self.secondary_revision = self.column_revision;
            self.secondary = self
                .surface
                .surface_secondary(self.position.x, self.position.z);
        }
        self.secondary
    }
}
struct Compiled<R: RandomSource> {
    kind: Kind<R>,
    revision: i64,
    result: Option<bool>,
}
enum Kind<R: RandomSource> {
    Simple(MaterialCondition),
    Biome(BTreeSet<String>),
    /// `Biome` for queries that number their biomes: a bit per index.
    BiomeIds(Vec<u64>),
    Constant(bool),
    Noise {
        sampler: usize,
        min: f64,
        max: f64,
    },
    Gradient {
        low: i32,
        high: i32,
        random: R::Positional,
    },
    Not(Box<Compiled<R>>),
}
/// What a specialised rule may assume about every position it is applied to
/// (`CompiledRule::specialize`): its y lies in `low..=high`, and whether it is
/// at or above the column's preliminary surface level, when known.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub low: i32,
    pub high: i32,
    pub above_surface: Option<bool>,
}
impl<R: RandomSource> Clone for Kind<R>
where
    R::Positional: Clone,
{
    fn clone(&self) -> Self {
        match self {
            Self::Simple(condition) => Self::Simple(condition.clone()),
            Self::Biome(names) => Self::Biome(names.clone()),
            Self::BiomeIds(bits) => Self::BiomeIds(bits.clone()),
            Self::Constant(value) => Self::Constant(*value),
            Self::Noise { sampler, min, max } => Self::Noise {
                sampler: *sampler,
                min: *min,
                max: *max,
            },
            Self::Gradient { low, high, random } => Self::Gradient {
                low: *low,
                high: *high,
                random: random.clone(),
            },
            Self::Not(child) => Self::Not(child.clone()),
        }
    }
}
impl<R: RandomSource> Clone for Compiled<R>
where
    R::Positional: Clone,
{
    fn clone(&self) -> Self {
        Self {
            kind: self.kind.clone(),
            revision: self.revision,
            result: self.result,
        }
    }
}
/// A chunk's possible biomes, by name and, where the surface numbers its
/// biomes, as a bit per index (`Kind::BiomeIds`).
struct PossibleBiomes<'a> {
    names: &'a BTreeSet<String>,
    ids: Vec<u64>,
}
impl<R: RandomSource> Compiled<R>
where
    R::Positional: Clone,
{
    /// This condition as `compile` makes it for a chunk with `possible`
    /// biomes: a biome condition none of them, or all of them, meet is
    /// constant.
    fn fold_biomes(&self, possible: &PossibleBiomes) -> Self {
        let decided = match &self.kind {
            Kind::Biome(names) if names.is_disjoint(possible.names) => Some(false),
            Kind::Biome(names) if possible.names.is_subset(names) => Some(true),
            Kind::BiomeIds(bits) => {
                let bit = |ids: &[u64], i: usize| ids.get(i).copied().unwrap_or(0);
                let mut words = 0..possible.ids.len().max(bits.len());
                if words
                    .clone()
                    .all(|i| bit(bits, i) & bit(&possible.ids, i) == 0)
                {
                    Some(false)
                } else if words.all(|i| bit(&possible.ids, i) & !bit(bits, i) == 0) {
                    Some(true)
                } else {
                    None
                }
            }
            Kind::Not(child) => {
                return Self {
                    kind: Kind::Not(Box::new(child.fold_biomes(possible))),
                    revision: self.revision,
                    result: self.result,
                };
            }
            _ => None,
        };
        match decided {
            Some(value) => Self {
                kind: Kind::Constant(value),
                revision: self.revision,
                result: self.result,
            },
            None => self.clone(),
        }
    }
}
impl<R: RandomSource> Compiled<R> {
    /// The value `facts` decide for this condition at every position they
    /// cover. Conditions read the position and the world, never change them,
    /// so one decided in advance gives what testing it would.
    fn decided(&self, facts: Facts) -> Option<bool> {
        match &self.kind {
            Kind::Constant(value) => Some(*value),
            Kind::Simple(MaterialCondition::AbovePreliminarySurface) => facts.above_surface,
            Kind::Gradient { low, high, .. } => {
                if facts.high <= *low {
                    Some(true)
                } else if facts.low >= *high {
                    Some(false)
                } else {
                    None
                }
            }
            Kind::Not(child) => child.decided(facts).map(|value| !value),
            _ => None,
        }
    }
    /// The first y of each band its vertical gradients decide differently
    /// from the band below, and whether the preliminary surface is asked for.
    fn inputs(&self, starts: &mut Vec<i32>, surface: &mut bool) {
        match &self.kind {
            // True at and below `low`, random between, false at and above
            // `high`: decided within each band these bound.
            Kind::Gradient { low, high, .. } => starts.extend([low.saturating_add(1), *high]),
            Kind::Simple(MaterialCondition::AbovePreliminarySurface) => *surface = true,
            Kind::Not(child) => child.inputs(starts, surface),
            _ => {}
        }
    }
    fn constant_result(&self) -> Option<bool> {
        match &self.kind {
            Kind::Constant(value) => Some(*value),
            Kind::Not(child) => child.constant_result().map(|value| !value),
            _ => None,
        }
    }

    fn compile<S: MaterialSurfaceQueries>(
        condition: MaterialCondition,
        root: &R::Positional,
        context: &mut Context<S>,
        depth: usize,
    ) -> Result<Self, DecodeError> {
        if depth >= 256 {
            return Err(DecodeError::Field("material condition depth"));
        }
        let column = matches!(
            condition,
            MaterialCondition::Hole
                | MaterialCondition::Steep
                | MaterialCondition::NoiseThreshold { .. }
        );
        let kind = match condition {
            MaterialCondition::BiomeTag(tag) => {
                return Self::compile(
                    MaterialCondition::Biome(tag.members().to_vec()),
                    root,
                    context,
                    depth + 1,
                );
            }
            MaterialCondition::Biome(names) => {
                if names.len() > 8192 {
                    return Err(DecodeError::Field("biome condition size"));
                }
                let names = names
                    .iter()
                    .map(|name| codec::identifier(name))
                    .collect::<Result<BTreeSet<_>, _>>()?;
                match &context.possible_biomes {
                    Some(possible) if names.is_disjoint(possible) => Kind::Constant(false),
                    Some(possible) if possible.is_subset(&names) => Kind::Constant(true),
                    // An empty list would not ask whether the surface numbers
                    // its biomes.
                    _ if names.is_empty() => Kind::Biome(names),
                    _ => match names
                        .iter()
                        .map(|name| context.surface.biome_index(name))
                        .collect::<Option<Vec<_>>>()
                    {
                        // Names no biome has never match the block's biome.
                        Some(ids) => {
                            let mut bits = Vec::new();
                            for id in ids.into_iter().flatten() {
                                let word = id as usize / 64;
                                if bits.len() <= word {
                                    bits.resize(word + 1, 0);
                                }
                                bits[word] |= 1 << (id % 64);
                            }
                            Kind::BiomeIds(bits)
                        }
                        None => Kind::Biome(names),
                    },
                }
            }
            MaterialCondition::NoiseThreshold {
                noise,
                min,
                max,
                is_3d,
            } => Kind::Noise {
                sampler: context.bind_noise(&codec::identifier(&noise)?, is_3d)?,
                min,
                max,
            },
            MaterialCondition::Reference(reference) => {
                return Self::compile(reference.value().clone(), root, context, depth + 1);
            }
            MaterialCondition::Not(child) => {
                Kind::Not(Box::new(Self::compile(*child, root, context, depth + 1)?))
            }
            MaterialCondition::VerticalGradient {
                random_name,
                true_at_and_below,
                false_at_and_above,
            } => {
                let random_name = codec::identifier(&random_name)?;
                Kind::Gradient {
                    low: true_at_and_below.resolve(context.generation),
                    high: false_at_and_above.resolve(context.generation),
                    random: root.from_hash_of(&random_name).fork_positional(),
                }
            }
            other => Kind::Simple(other),
        };
        Ok(Self {
            kind,
            revision: if column {
                context.column_revision
            } else {
                context.block_revision
            }
            .wrapping_sub(1),
            result: None,
        })
    }
    fn test<S: MaterialSurfaceQueries>(
        &mut self,
        context: &mut Context<S>,
    ) -> Result<bool, MaterialRuleError> {
        if let Kind::Constant(value) = self.kind {
            return Ok(value);
        }
        if matches!(
            self.kind,
            Kind::Simple(MaterialCondition::AbovePreliminarySurface)
        ) {
            return Ok(context.position.y >= context.minimum_surface_level()?);
        }
        if matches!(self.kind, Kind::Simple(MaterialCondition::Temperature)) {
            return context.temperature();
        }
        if let Kind::Not(child) = &mut self.kind {
            return child.test(context).map(|value| !value);
        }
        let column = matches!(
            self.kind,
            Kind::Simple(MaterialCondition::Hole | MaterialCondition::Steep) | Kind::Noise { .. }
        );
        let revision = if column {
            context.column_revision
        } else {
            context.block_revision
        };
        if self.revision == revision {
            return self
                .result
                .ok_or(MaterialRuleError::CachedConditionUnavailable);
        }
        self.revision = revision;
        let result = match &self.kind {
            // 1.21.5 `NoiseThresholdCondition` is a `LazyXZCondition`: each
            // compiled condition caches one sample per XZ revision and there is
            // no per-context value cache shared between conditions.
            Kind::Noise { sampler, min, max } => {
                let noise = &context.noises[*sampler];
                let value = noise.sampler.get_value(
                    f64::from(context.position.x),
                    if noise.is_3d {
                        f64::from(context.position.y)
                    } else {
                        0.0
                    },
                    f64::from(context.position.z),
                );
                value >= *min && value <= *max
            }
            Kind::Biome(names) => names.contains(
                context
                    .biome()?
                    .ok_or(MaterialRuleError::MissingBiome)?
                    .as_ref(),
            ),
            Kind::BiomeIds(bits) => {
                let id = context.biome_id()?.ok_or(MaterialRuleError::MissingBiome)?;
                bits.get(id as usize / 64)
                    .is_some_and(|word| word >> (id % 64) & 1 == 1)
            }
            Kind::Simple(MaterialCondition::Hole) => context.depth <= 0,
            Kind::Simple(MaterialCondition::Steep) => {
                context.gradient[0] <= -4 || context.gradient[1] >= 4
            }
            Kind::Simple(MaterialCondition::YAbove {
                anchor,
                surface_depth_multiplier,
                add_stone_depth,
            }) => {
                let y = context.position.y.wrapping_add(if *add_stone_depth {
                    context.stone_above
                } else {
                    0
                });
                y >= anchor
                    .resolve(context.generation)
                    .wrapping_add(context.depth.wrapping_mul(*surface_depth_multiplier))
            }
            Kind::Simple(MaterialCondition::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            }) => {
                context.water_height == i32::MIN
                    || context.position.y.wrapping_add(if *add_stone_depth {
                        context.stone_above
                    } else {
                        0
                    }) >= context
                        .water_height
                        .wrapping_add(*offset)
                        .wrapping_add(context.depth.wrapping_mul(*surface_depth_multiplier))
            }
            Kind::Simple(MaterialCondition::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                ceiling,
            }) => {
                let stone = if *ceiling {
                    context.stone_below
                } else {
                    context.stone_above
                };
                let surface = if *add_surface_depth { context.depth } else { 0 };
                let secondary = if *secondary_depth_range == 0 {
                    0
                } else {
                    (0.0 + ((context.secondary() - -1.0) / (1.0 - -1.0))
                        * (f64::from(*secondary_depth_range) - 0.0)) as i32
                };
                stone
                    <= 1i32
                        .wrapping_add(*offset)
                        .wrapping_add(surface)
                        .wrapping_add(secondary)
            }
            Kind::Gradient { low, high, random } => {
                let y = context.position.y;
                if y <= *low {
                    true
                } else if y >= *high {
                    false
                } else {
                    let probability = 1.0
                        + ((f64::from(y) - f64::from(*low)) / (f64::from(*high) - f64::from(*low)))
                            * (0.0 - 1.0);
                    f64::from(random.at(context.position).next_float()) < probability
                }
            }
            _ => unreachable!("all recursive and gradient definitions are compiled"),
        };
        self.result = Some(result);
        Ok(result)
    }
}

/// A thread-local material-condition worker. Surface state and evaluations are
/// owned together; updates invalidate exactly the corresponding vanilla caches.
pub struct MaterialConditions<R: RandomSource, S: MaterialSurfaceQueries> {
    root: R::Positional,
    context: Context<S>,
    conditions: Vec<Compiled<R>>,
    rules: Vec<CompiledRule<R>>,
}
impl<R: RandomSource, S: MaterialSurfaceQueries> MaterialConditions<R, S> {
    pub fn new(generation: WorldGenerationContext, root: R::Positional, surface: S) -> Self {
        let possible_biomes = surface.possible_biomes();
        Self::with_possible_biomes(generation, root, surface, possible_biomes)
    }
    pub(crate) fn with_possible_biomes(
        generation: WorldGenerationContext,
        root: R::Positional,
        surface: S,
        possible_biomes: Option<BTreeSet<String>>,
    ) -> Self {
        Self {
            root,
            context: Context {
                surface,
                generation,
                column_revision: i64::MIN + 1,
                block_revision: i64::MIN + 1,
                position: BlockPos::new(0, 0, 0),
                gradient: [0, 0],
                depth: 0,
                water_height: 0,
                stone_above: 0,
                stone_below: 0,
                secondary_revision: i64::MIN,
                secondary: 0.0,
                minimum_revision: i64::MIN,
                minimum: 0,
                temperature_revision: (i64::MIN + 1).wrapping_sub(1),
                temperature_result: None,
                preliminary_cell: None,
                preliminary_levels: [0; 4],
                noises: Vec::new(),
                noise_indices: BTreeMap::new(),
                possible_biomes,
                biome: None,
                biome_ready: false,
                biome_loaded: false,
                biome_id: None,
            },
            conditions: Vec::new(),
            rules: Vec::new(),
        }
    }
    /// Compile a condition at the current context revision. Gradient bounds and
    /// named random factories are bound now, before the first evaluation.
    pub fn add(&mut self, condition: MaterialCondition) -> Result<usize, DecodeError> {
        if self.conditions.len() >= 8192 {
            return Err(DecodeError::Field("material condition count"));
        }
        let compiled = Compiled::compile(condition, &self.root, &mut self.context, 0)?;
        let index = self.conditions.len();
        self.conditions.push(compiled);
        Ok(index)
    }
    pub fn update_xz(&mut self, x: i32, z: i32, gradient_x: i32, gradient_z: i32) {
        self.context.column_revision = self.context.column_revision.wrapping_add(1);
        self.context.block_revision = self.context.block_revision.wrapping_add(1);
        self.context.position.x = x;
        self.context.position.z = z;
        self.context.gradient = [gradient_x, gradient_z];
        self.context.depth = self.context.surface.surface_depth(x, z);
    }
    pub fn update_y(&mut self, stone_above: i32, stone_below: i32, water_height: i32, y: i32) {
        self.context.block_revision = self.context.block_revision.wrapping_add(1);
        self.context.biome = None;
        self.context.biome_ready = true;
        self.context.biome_loaded = false;
        self.context.biome_id = None;
        self.context.position.y = y;
        self.context.stone_above = stone_above;
        self.context.stone_below = stone_below;
        self.context.water_height = water_height;
    }
    pub fn test(&mut self, index: usize) -> Result<bool, MaterialRuleError> {
        self.conditions
            .get_mut(index)
            .ok_or(MaterialRuleError::UnknownCondition)?
            .test(&mut self.context)
    }
    /// Direct biome lookup for the outer column scan, independent of condition caching.
    pub fn biome_at(&mut self, position: BlockPos) -> Result<Option<Arc<str>>, MaterialRuleError> {
        self.context.surface.biome(position)
    }
    pub fn melts_frozen_ocean(
        &mut self,
        biome: &str,
        position: BlockPos,
        sea_level: i32,
    ) -> Result<bool, MaterialRuleError> {
        self.context
            .surface
            .melts_frozen_ocean(biome, position, sea_level)
    }
    pub fn minimum_surface_level(&mut self) -> Result<i32, MaterialRuleError> {
        self.context.minimum_surface_level()
    }
    pub fn into_surface(self) -> S {
        self.context.surface
    }
    pub fn surface_depth(&self) -> i32 {
        self.context.depth
    }
    pub fn surface_secondary(&mut self) -> f64 {
        self.context.secondary()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_core::random::{LegacyRandom, RandomSource};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicI32, Ordering},
    };

    #[derive(Debug)]
    struct MockSurface {
        calls: Arc<Mutex<Vec<(i32, i32)>>>,
        depth: Arc<AtomicI32>,
        max: bool,
        fail_at: Option<usize>,
    }
    impl MockSurface {
        fn new(depth: i32) -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                depth: Arc::new(AtomicI32::new(depth)),
                max: false,
                fail_at: None,
            }
        }
    }
    impl MaterialSurfaceQueries for MockSurface {
        fn preliminary_surface(&mut self, position: BlockPos) -> Result<f64, MaterialRuleError> {
            let mut calls = self.calls.lock().unwrap();
            calls.push((position.x, position.z));
            if self.fail_at == Some(calls.len()) {
                return Err(MaterialRuleError::MissingDensityProvider);
            }
            if self.max {
                return Ok(f64::from(i32::MAX));
            }
            let x = position.x >> 4;
            let z = position.z >> 4;
            Ok(f64::from(
                x.wrapping_mul(10).wrapping_add(z.wrapping_mul(20)),
            ))
        }
        fn surface_depth(&mut self, _: i32, _: i32) -> i32 {
            self.depth.load(Ordering::Relaxed)
        }
        fn surface_secondary(&mut self, _: i32, _: i32) -> f64 {
            0.0
        }
    }
    fn make_worker(surface: MockSurface) -> MaterialConditions<LegacyRandom, MockSurface> {
        MaterialConditions::new(
            WorldGenerationContext::new(-64, 384, 63),
            LegacyRandom::new(0).fork_positional(),
            surface,
        )
    }

    #[test]
    fn minimum_surface_level_interpolates_four_cell_corners_and_caches_them() {
        let mut worker = make_worker(MockSurface::new(0));
        worker.update_xz(5, 7, 0, 0);
        // fx=5/16, fz=7/16 over corner values 0, 10, 20, 30 -> 11.875 -> 11;
        // depth 0, minus 8 -> 3. The minimum is computed lazily on first use.
        assert_eq!(worker.minimum_surface_level().unwrap(), 3);
        // Corners at cell (0,0) -> (0,0), (16,0), (0,16), (16,16).
        assert_eq!(
            *worker.context.surface.calls.lock().unwrap(),
            vec![(0, 0), (16, 0), (0, 16), (16, 16)]
        );
        // Same surface cell: the corner cache is reused, the column is recomputed.
        worker.update_xz(8, 8, 0, 0);
        assert_eq!(worker.context.surface.calls.lock().unwrap().len(), 4);
        // fx=fz=0.5 -> 15, depth 0, minus 8.
        assert_eq!(worker.minimum_surface_level().unwrap(), 7);
        // depth is read on updateXZ and added with Java int wrapping.
        worker.context.surface.depth.store(5, Ordering::Relaxed);
        worker.update_xz(8, 8, 0, 0);
        assert_eq!(worker.minimum_surface_level().unwrap(), 12);
        // updateY does not invalidate the column minimum.
        worker.update_y(1, 1, 0, 20);
        assert_eq!(worker.minimum_surface_level().unwrap(), 12);
        // Next surface cell samples its own four corners.
        worker.update_xz(16, 0, 0, 0);
        // Cell (1,0) corners 10,20,30,40; fx=0,fz=0 -> floor(10)-8+5 = 7.
        assert_eq!(worker.minimum_surface_level().unwrap(), 7);
        assert_eq!(
            worker.context.surface.calls.lock().unwrap()[4..],
            [(16, 0), (32, 0), (16, 16), (32, 16)]
        );
    }

    #[test]
    fn minimum_surface_level_wraps_max_and_negative_cells_like_java() {
        let mut surface = MockSurface::new(0);
        surface.max = true;
        let mut worker = make_worker(surface);
        worker.update_xz(0, 0, 0, 0);
        assert_eq!(worker.minimum_surface_level().unwrap(), i32::MAX - 8);
        worker.context.surface.depth.store(12, Ordering::Relaxed);
        worker.update_xz(0, 0, 0, 0);
        assert_eq!(worker.minimum_surface_level().unwrap(), -2147483645);

        let mut worker = make_worker(MockSurface::new(0));
        // Negative cell (-1,-1): corners (-16,-16), (0,-16), (-16,0), (0,0).
        worker.update_xz(-1, -1, 0, 0);
        // Corner values c0=-30, c1=-20, c2=-10, c3=0.
        // fx=fz=15/16: lerp x = -20.625 and -0.625; lerp z = -1.875;
        // Mth.floor(-1.875) = -2, minus 8 = -10.
        assert_eq!(worker.minimum_surface_level().unwrap(), -10);
        assert_eq!(
            *worker.context.surface.calls.lock().unwrap(),
            vec![(-16, -16), (0, -16), (-16, 0), (0, 0)]
        );
    }

    #[test]
    fn minimum_surface_level_stamps_revisions_and_keeps_partial_corner_cache() {
        let mut surface = MockSurface::new(0);
        surface.fail_at = Some(2);
        let mut worker = make_worker(surface);
        worker.update_xz(5, 7, 0, 0);
        assert!(worker.minimum_surface_level().is_err());
        // The failed column was stamped: a retry returns the stale minimum.
        assert_eq!(worker.minimum_surface_level().unwrap(), 0);
        // A new column in the same 16-block cell reuses the partial cache: only
        // corner 0 was stored (0), the other three remain their initial 0, so
        // the minimum is 0 - 8 + depth.
        worker.context.surface.fail_at = None;
        worker.context.surface.depth.store(3, Ordering::Relaxed);
        worker.update_xz(6, 8, 0, 0);
        assert_eq!(worker.minimum_surface_level().unwrap(), -5);
        assert_eq!(worker.context.surface.calls.lock().unwrap().len(), 2);
        // A new cell samples fresh corners; the failed partial cell is gone.
        worker.update_xz(16, 0, 0, 0);
        assert!(worker.minimum_surface_level().unwrap() > 0);
        assert_eq!(worker.context.surface.calls.lock().unwrap().len(), 6);
    }
}
