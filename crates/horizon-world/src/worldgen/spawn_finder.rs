//! NoiseSpawnFinder: where a new world's spawn search starts.
//!
//! NoiseBasedChunkGenerator.getOrigin samples the noise settings'
//! `spawn_target` points (SpawnTargetPoint) around the world origin and keeps
//! the block whose climate fits them best, biased towards 0 0. The world spawn
//! search (MinecraftServer.setInitialSpawn) then spirals out from its chunk.
use super::climate::{Parameter, quantize};
use horizon_core::density::{DensitySampler, SampleError, SamplerContext};
use horizon_core::jmath;
use std::sync::Arc;

const MAX_RADIUS: f32 = 2048.0;

/// One `spawn_target` entry: climate intervals over named density functions.
#[derive(Clone, Debug)]
pub struct SpawnTargetPoint {
    /// Each (sampler, interval): `Some(sampler)` samples the position and
    /// quantizes f64 -> f32 -> climate long; `None` is the fixed target value
    /// 0 (1.21.5 forces `depth` to 0 in the spawn TargetPoint).
    pub parameters: Vec<(Option<Arc<dyn DensitySampler>>, Parameter)>,
    /// Quantized Climate.ParameterPoint.offset (Climate.quantizeCoord of the
    /// JSON float in [0,1]).
    pub offset: i64,
}
impl SpawnTargetPoint {
    /// SpawnTargetPoint.sampleFitness / Climate.ParameterPoint.fitness: the
    /// squared offset plus the summed squared distances of the quantized
    /// samples (or fixed 0 targets) to their intervals.
    pub fn sample_fitness(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<i64, SampleError> {
        let mut fitness = self.offset.wrapping_mul(self.offset);
        for (function, parameter) in &self.parameters {
            let value = match function {
                Some(function) => quantize(function.sample_value(context, position)? as f32),
                None => 0,
            };
            let distance = parameter.distance(value);
            fitness = fitness.wrapping_add(distance.wrapping_mul(distance));
        }
        Ok(fitness)
    }
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    x: i32,
    z: i32,
    fitness: i64,
}

/// NoiseSpawnFinder.findSpawnPosition: the best block column (x, z) of a
/// coarse then a fine radial search around the best of the two.
pub fn find_spawn_position(
    targets: &[SpawnTargetPoint],
    context: &mut SamplerContext,
) -> Result<[i32; 2], SampleError> {
    let mut best = fitness(targets, context, 0, 0)?;
    radial_search(targets, context, &mut best, MAX_RADIUS, 512.0)?;
    radial_search(targets, context, &mut best, 512.0, 32.0)?;
    Ok([best.x, best.z])
}

/// NoiseSpawnFinder.radialSearch: rings `increment` apart around the best
/// position so far, sampled every `increment` blocks along each ring.
fn radial_search(
    targets: &[SpawnTargetPoint],
    context: &mut SamplerContext,
    best: &mut Candidate,
    max_radius: f32,
    increment: f32,
) -> Result<(), SampleError> {
    let mut angle = 0f32;
    let mut radius = increment;
    let (origin_x, origin_z) = (best.x, best.z);
    while radius <= max_radius {
        let x = origin_x.wrapping_add((jmath::sin(f64::from(angle)) * f64::from(radius)) as i32);
        let z = origin_z.wrapping_add((jmath::cos(f64::from(angle)) * f64::from(radius)) as i32);
        let candidate = fitness(targets, context, x, z)?;
        if candidate.fitness < best.fitness {
            *best = candidate;
        }
        angle += increment / radius;
        if f64::from(angle) > std::f64::consts::PI * 2.0 {
            angle = 0.0;
            radius += increment;
        }
    }
    Ok(())
}

/// NoiseSpawnFinder.getSpawnPositionAndFitness: the best target's fitness at
/// the column's quart corner, scaled so the squared distance to 0 0 only
/// breaks ties between equally fitting columns.
fn fitness(
    targets: &[SpawnTargetPoint],
    context: &mut SamplerContext,
    x: i32,
    z: i32,
) -> Result<Candidate, SampleError> {
    let quart = [(x >> 2) << 2, 0, (z >> 2) << 2];
    let mut best = i64::MAX;
    for target in targets {
        best = best.min(target.sample_fitness(context, quart)?);
    }
    let bias = i64::from(x) * i64::from(x) + i64::from(z) * i64::from(z);
    Ok(Candidate {
        x,
        z,
        fitness: best.wrapping_mul(2048 * 2048).wrapping_add(bias),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Gradient;
    impl DensitySampler for Gradient {
        fn sample_value(&self, _: &mut SamplerContext, p: [i32; 3]) -> Result<f64, SampleError> {
            Ok(f64::from(p[0]) / 1000.0)
        }
    }

    #[derive(Debug)]
    struct Zero;
    impl DensitySampler for Zero {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            Ok(0.0)
        }
    }

    #[derive(Debug)]
    struct Half;
    impl DensitySampler for Half {
        fn sample_value(&self, _: &mut SamplerContext, _: [i32; 3]) -> Result<f64, SampleError> {
            Ok(0.5)
        }
    }

    #[test]
    fn the_closest_fitting_column_wins() {
        // x / 1000 must reach 0.1: every column from x = 100 on fits equally,
        // so the distance bias picks the fitting column nearest to 0 0.
        let targets = [SpawnTargetPoint {
            parameters: vec![(Some(Arc::new(Gradient)), Parameter::new(1000, 10_000))],
            offset: 0,
        }];
        let [x, z] = find_spawn_position(&targets, &mut SamplerContext::default()).unwrap();
        assert!(x >= 100, "{x} {z}");
        assert!(x * x + z * z < 160 * 160, "{x} {z}");
    }

    #[test]
    fn fitness_starts_with_the_wrapping_squared_offset() {
        let point = |offset: i64| SpawnTargetPoint {
            parameters: vec![(Some(Arc::new(Zero)), Parameter::new(0, 0))],
            offset,
        };
        let mut context = SamplerContext::default();
        assert_eq!(point(0).sample_fitness(&mut context, [0; 3]), Ok(0));
        assert_eq!(point(1).sample_fitness(&mut context, [0; 3]), Ok(1));
        assert_eq!(point(-1).sample_fitness(&mut context, [0; 3]), Ok(1));
        assert_eq!(
            point(100_000).sample_fitness(&mut context, [0; 3]),
            Ok(10_000_000_000)
        );
        // Java Mth.square(long) wraps: (2^63 - 1)^2 mod 2^64 is 1.
        assert_eq!(point(i64::MAX).sample_fitness(&mut context, [0; 3]), Ok(1));
    }

    #[test]
    fn fixed_zero_targets_and_sampled_targets_contribute_parameter_distances() {
        let mut context = SamplerContext::default();
        // None is the fixed target value 0, so [1000, 2000] is 1000 away.
        let fixed = SpawnTargetPoint {
            parameters: vec![(None, Parameter::new(1000, 2000))],
            offset: 0,
        };
        assert_eq!(
            fixed.sample_fitness(&mut context, [0; 3]),
            Ok(1_000 * 1_000)
        );
        // An interval containing 0 contributes no distance.
        let containing = SpawnTargetPoint {
            parameters: vec![(None, Parameter::new(-1000, 1000))],
            offset: 0,
        };
        assert_eq!(containing.sample_fitness(&mut context, [0; 3]), Ok(0));
        // 0.5 quantizes to 5000, which is 3000 above [1000, 2000].
        let sampled = SpawnTargetPoint {
            parameters: vec![(Some(Arc::new(Half)), Parameter::new(1000, 2000))],
            offset: 0,
        };
        assert_eq!(
            sampled.sample_fitness(&mut context, [0; 3]),
            Ok(3000 * 3000)
        );
        // Offset, fixed target and sampled target all add their squares.
        let combined = SpawnTargetPoint {
            parameters: vec![
                (None, Parameter::new(1000, 2000)),
                (Some(Arc::new(Half)), Parameter::new(0, 0)),
            ],
            offset: 2,
        };
        assert_eq!(
            combined.sample_fitness(&mut context, [0; 3]),
            Ok(4 + 1_000 * 1_000 + 5000 * 5000)
        );
    }
}
