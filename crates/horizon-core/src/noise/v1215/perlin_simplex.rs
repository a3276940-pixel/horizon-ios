//! Port of 1.21.5 `net.minecraft.world.level.levelgen.synth.PerlinSimplexNoise`.
use super::error::NoiseError;
use super::math::power_of_two;
use super::simplex::SimplexNoise;
use crate::random::{LegacyRandom, RandomSource, WorldgenRandom};
use std::collections::BTreeSet;

/// `9.223372E18F` promoted to double in 1.21.5: exactly 2^63.
const NETHER_SEED_MULTIPLIER: f64 = 9.223_372e18_f32 as f64;

#[derive(Clone, Debug)]
pub struct PerlinSimplexNoise {
    noise_levels: Vec<Option<SimplexNoise>>,
    highest_freq_value_factor: f64,
    highest_freq_input_factor: f64,
}

impl PerlinSimplexNoise {
    /// 1.21.5 `PerlinSimplexNoise(RandomSource, List<Integer>)`.
    pub fn new(
        random: &mut impl RandomSource,
        octaves: impl IntoIterator<Item = i32>,
    ) -> Result<Self, NoiseError> {
        let set: BTreeSet<i32> = octaves.into_iter().collect();
        if set.is_empty() {
            return Err(NoiseError::NeedSomeOctaves);
        }
        let first = *set.iter().next().unwrap();
        let last = *set.iter().next_back().unwrap();
        let neg_first = first.wrapping_neg();
        let total = neg_first.wrapping_add(last).wrapping_add(1);
        if total < 1 {
            return Err(NoiseError::TotalOctavesNeedsAtLeastOne);
        }
        let base = SimplexNoise::new(random);
        let base_index = last;
        let mut noise_levels: Vec<Option<SimplexNoise>> =
            (0..total as usize).map(|_| None).collect();
        if base_index >= 0 && base_index < total && set.contains(&0) {
            noise_levels[base_index as usize] = Some(base.clone());
        }
        for index in last.wrapping_add(1)..total {
            if index >= 0 && set.contains(&last.wrapping_sub(index)) {
                noise_levels[index as usize] = Some(SimplexNoise::new(random));
            } else {
                random.consume_count(262);
            }
        }
        if last > 0 {
            let seed =
                (base.get_value_3d(base.xo, base.yo, base.zo) * NETHER_SEED_MULTIPLIER) as i64;
            let mut lower = WorldgenRandom::new(LegacyRandom::new(seed));
            for index in (0..last).rev() {
                if index < total && set.contains(&last.wrapping_sub(index)) {
                    noise_levels[index as usize] = Some(SimplexNoise::new(&mut lower));
                } else {
                    lower.consume_count(262);
                }
            }
        }
        let highest_freq_input_factor = power_of_two(last);
        let highest_freq_value_factor = 1.0 / (power_of_two(total) - 1.0);
        Ok(Self {
            noise_levels,
            highest_freq_value_factor,
            highest_freq_input_factor,
        })
    }

    /// 1.21.5 `getValue(double x, double z, boolean useOffset)`.
    pub fn get_value(&self, x: f64, z: f64, use_offset: bool) -> f64 {
        let mut sum = 0.0;
        let mut input_factor = self.highest_freq_input_factor;
        let mut value_factor = self.highest_freq_value_factor;
        for level in &self.noise_levels {
            if let Some(noise) = level {
                sum += noise.get_value_2d(
                    x * input_factor + if use_offset { noise.xo } else { 0.0 },
                    z * input_factor + if use_offset { noise.yo } else { 0.0 },
                ) * value_factor;
            }
            input_factor /= 2.0;
            value_factor *= 2.0;
        }
        sum
    }

    pub fn noise_levels(&self) -> &[Option<SimplexNoise>] {
        &self.noise_levels
    }

    pub fn highest_freq_input_factor(&self) -> f64 {
        self.highest_freq_input_factor
    }

    pub fn highest_freq_value_factor(&self) -> f64 {
        self.highest_freq_value_factor
    }
}
