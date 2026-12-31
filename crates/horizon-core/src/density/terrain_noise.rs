use super::*;
use crate::{
    noise::v1215::{self, NoiseError},
    random::{LegacyRandom, RandomSource},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftNoiseKind {
    Shift,
    ShiftA,
    ShiftB,
}

/// Compile the three offset-noise variants without changing their bulk paths.
pub fn compile_shift_noise(
    noise: Arc<dyn NoiseSource>,
    kind: ShiftNoiseKind,
) -> Arc<dyn DensitySampler> {
    match kind {
        ShiftNoiseKind::ShiftB => Arc::new(ShiftBSampler { noise }),
        // 1.21.5 ShiftA.compute passes the literal 0.0 as Y, not blockY * 0.25.
        ShiftNoiseKind::ShiftA => Arc::new(ShiftASampler { noise }),
        ShiftNoiseKind::Shift => Arc::new(UnarySampler {
            input: Arc::new(NoiseSampler {
                noise,
                xz_scale: 0.25,
                y_scale: 0.25,
            }),
            operation: UnaryOp::Multiply(4.0),
        }),
    }
}
#[derive(Clone, Debug)]
struct ShiftASampler {
    noise: Arc<dyn NoiseSource>,
}
impl DensitySampler for ShiftASampler {
    fn sample_value(
        &self,
        _: &mut SamplerContext,
        [x, _, z]: [i32; 3],
    ) -> Result<f64, SampleError> {
        Ok(self
            .noise
            .get_value(f64::from(x) * 0.25, 0.0, f64::from(z) * 0.25)
            * 4.0)
    }
    fn sample_volume(
        &self,
        _: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        let [sx, sy, sz] = volume.sizes();
        for z in 0..sz {
            let block_z = volume.block(Axis::Z, z).unwrap();
            for x in 0..sx {
                let block_x = volume.block(Axis::X, x).unwrap();
                let value =
                    self.noise
                        .get_value(f64::from(block_x) * 0.25, 0.0, f64::from(block_z) * 0.25)
                        * 4.0;
                let start = (x + z * sx) * sy;
                buffer[start..start + sy].fill(value);
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
struct ShiftBSampler {
    noise: Arc<dyn NoiseSource>,
}
impl DensitySampler for ShiftBSampler {
    fn sample_value(
        &self,
        _: &mut SamplerContext,
        [x, _, z]: [i32; 3],
    ) -> Result<f64, SampleError> {
        Ok(self
            .noise
            .get_value(f64::from(z) * 0.25, f64::from(x) * 0.25, 0.0)
            * 4.0)
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        let [sx, sy, sz] = volume.sizes();
        let [mx, _, mz] = volume.minimum();
        let [dx, _, dz] = volume.steps();
        let transposed = DensityVolume::new([sz as i32, sx as i32, 1], [mz, mx, 0], [dz, dx, 1])?;
        context.with_buffer(transposed.size(), |_, plane| {
            plane.fill(0.0);
            visit(transposed, |index, [x, y, _]| {
                // Transposed axes: x is the original z, y is the original x.
                plane[index] = self
                    .noise
                    .get_value(f64::from(x) * 0.25, f64::from(y) * 0.25, 0.0)
                    * 4.0;
                Ok(())
            })?;
            for z in 0..sz {
                for x in 0..sx {
                    let start = (x + z * sx) * sy;
                    buffer[start..start + sy].fill(plane[x + z * sx]);
                }
            }
            Ok(())
        })
    }
}

/// 1.21.5 `DensityFunctions.WeirdScaledSampler.RarityValueMapper`.
/// The 1.21.5 enum has two mappers, `type_1` (3D spaghetti rarity) and
/// `type_2` (2D spaghetti rarity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpaghettiRarity {
    Type1,
    Type2,
}
impl SpaghettiRarity {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "type_1" => Some(Self::Type1),
            "type_2" => Some(Self::Type2),
            _ => None,
        }
    }
    pub const fn max_rarity(self) -> f64 {
        match self {
            Self::Type1 => 2.0,
            Self::Type2 => 3.0,
        }
    }
    /// `NoiseRouterData.QuantizedSpaghettiRarity` quantized rarity scale.
    pub fn scale(self, value: f64) -> f64 {
        match self {
            Self::Type1 => {
                if value < -0.5 {
                    0.75
                } else if value < 0.0 {
                    1.0
                } else if value < 0.5 {
                    1.5
                } else {
                    2.0
                }
            }
            Self::Type2 => {
                if value < -0.75 {
                    0.5
                } else if value < -0.5 {
                    0.75
                } else if value < 0.5 {
                    1.0
                } else if value < 0.75 {
                    2.0
                } else {
                    3.0
                }
            }
        }
    }
}

/// 1.21.5 `DensityFunctions.WeirdScaledSampler`: maps the input through the
/// quantized rarity mapper, then scales the absolute noise sample.
#[derive(Clone, Debug)]
pub struct WeirdScaledSampler {
    input: Arc<dyn DensitySampler>,
    noise: Arc<dyn NoiseSource>,
    mapper: SpaghettiRarity,
}
impl WeirdScaledSampler {
    pub fn new(
        input: Arc<dyn DensitySampler>,
        noise: Arc<dyn NoiseSource>,
        mapper: SpaghettiRarity,
    ) -> Self {
        Self {
            input,
            noise,
            mapper,
        }
    }
    fn transform(&self, position: [i32; 3], value: f64) -> f64 {
        let rarity = self.mapper.scale(value);
        let noise = self.noise.get_value(
            f64::from(position[0]) / rarity,
            f64::from(position[1]) / rarity,
            f64::from(position[2]) / rarity,
        );
        rarity * noise.abs()
    }
}
impl DensitySampler for WeirdScaledSampler {
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f64, SampleError> {
        let value = self.input.sample_value(context, position)?;
        Ok(self.transform(position, value))
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        self.input.sample_volume(context, buffer, volume)?;
        for z in 0..volume.sizes()[2] {
            let block_z = volume.block(Axis::Z, z).unwrap();
            for x in 0..volume.sizes()[0] {
                let block_x = volume.block(Axis::X, x).unwrap();
                let start = (x + z * volume.sizes()[0]) * volume.sizes()[1];
                for y in 0..volume.sizes()[1] {
                    let position = [block_x, volume.block(Axis::Y, y).unwrap(), block_z];
                    let value = self.transform(position, buffer[start + y]);
                    buffer[start + y] = value;
                }
            }
        }
        Ok(())
    }
}

/// Parameters for vanilla's old blended terrain density function. Serialized
/// codec limits and compile-context seed lookup are separate integration work.
#[derive(Clone, Copy, Debug)]
pub struct BlendedNoise {
    pub xz_scale: f64,
    pub y_scale: f64,
    pub xz_factor: f64,
    pub y_factor: f64,
    pub smear_scale_multiplier: f64,
}
/// The compiled 1.21.5 double blended-noise sampler.
#[derive(Clone, Debug)]
pub struct BlendedNoiseSampler(v1215::BlendedNoise);
impl BlendedNoiseSampler {
    pub fn noise(&self) -> &v1215::BlendedNoise {
        &self.0
    }
}
impl DensitySampler for BlendedNoiseSampler {
    fn sample_value(
        &self,
        _: &mut SamplerContext,
        [x, y, z]: [i32; 3],
    ) -> Result<f64, SampleError> {
        Ok(self.0.compute(x, y, z))
    }
    fn sample_volume(
        &self,
        _: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        visit(volume, |index, [x, y, z]| {
            buffer[index] = self.0.compute(x, y, z);
            Ok(())
        })
    }
}
impl BlendedNoise {
    /// 1.21.5 `BlendedNoise.maxValue`: the minimum-limit Perlin noise's broken
    /// maximum at `684.412 * y_scale`. That bound depends only on the fixed
    /// legacy octave layout, not on the world seed.
    pub fn max_value(&self) -> f64 {
        let mut random = LegacyRandom::new(0);
        let min_limit = v1215::PerlinNoise::create_legacy_for_blended_noise(&mut random, -15..=0)
            .expect("-15..=0 is a valid legacy octave range");
        min_limit.max_broken_value(684.412 * self.y_scale)
    }
    pub fn range(&self) -> Result<Interval, IntervalError> {
        let max = self.max_value();
        Interval::new(-max, max)
    }
    pub fn compile(
        &self,
        random: &mut impl RandomSource,
    ) -> Result<Arc<dyn DensitySampler>, NoiseError> {
        let noise = v1215::BlendedNoise::new(
            random,
            self.xz_scale,
            self.y_scale,
            self.xz_factor,
            self.y_factor,
            self.smear_scale_multiplier,
        );
        Ok(Arc::new(BlendedNoiseSampler(noise)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistanceMetric {
    Euclidean,
    EuclideanSquared,
    Manhattan,
    Chebyshev,
}
impl DistanceMetric {
    pub fn compute2(self, x: f64, y: f64) -> f64 {
        match self {
            Self::Euclidean => (x * x + y * y).sqrt(),
            Self::EuclideanSquared => x * x + y * y,
            Self::Manhattan => x.abs() + y.abs(),
            Self::Chebyshev => arithmetic::java_max(x.abs(), y.abs()),
        }
    }
    pub fn compute3(self, x: f64, y: f64, z: f64) -> f64 {
        match self {
            Self::Euclidean => (x * x + y * y + z * z).sqrt(),
            Self::EuclideanSquared => x * x + y * y + z * z,
            Self::Manhattan => x.abs() + y.abs() + z.abs(),
            Self::Chebyshev => {
                arithmetic::java_max(arithmetic::java_max(x.abs(), y.abs()), z.abs())
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct DistanceToPointSampler {
    pub point: [i32; 3],
    pub metric: DistanceMetric,
}
impl DensitySampler for DistanceToPointSampler {
    fn sample_value(&self, _: &mut SamplerContext, position: [i32; 3]) -> Result<f64, SampleError> {
        let delta: [f64; 3] =
            std::array::from_fn(|i| self.point[i].wrapping_sub(position[i]) as f64);
        Ok(self.metric.compute3(delta[0], delta[1], delta[2]))
    }
}
