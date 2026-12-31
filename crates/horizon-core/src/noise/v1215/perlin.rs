//! Port of 1.21.5 `net.minecraft.world.level.levelgen.synth.PerlinNoise`.
use super::error::NoiseError;
use super::improved::ImprovedNoise;
use super::math::{power_of_two, wrap};
use crate::random::{PositionalRandom, RandomSource};
use std::collections::BTreeSet;

/// Allocation/work bound kept from the previous port for the legacy
/// constructor's `for (i = -firstOctave - 1; i >= 0; i--)` loop. 1.21.5 would
/// run ~2^31 iterations for such inputs; rejecting them before drawing keeps
/// the oracle from hanging. Normal legacy data stays far below this bound.
const LEGACY_WORK_LIMIT: i32 = 4096;

#[derive(Clone, Debug)]
pub struct PerlinNoise {
    noise_levels: Vec<Option<ImprovedNoise>>,
    first_octave: i32,
    amplitudes: Vec<f64>,
    lowest_freq_value_factor: f64,
    lowest_freq_input_factor: f64,
    max_value: f64,
}

impl PerlinNoise {
    /// 1.21.5 `create(RandomSource, List<Integer>)`: deduplicate and sort the
    /// octaves, derive amplitudes of 1.0, then build with positional forks.
    pub fn create(
        random: &mut impl RandomSource,
        octaves: impl IntoIterator<Item = i32>,
    ) -> Result<Self, NoiseError> {
        let set: BTreeSet<i32> = octaves.into_iter().collect();
        let (first_octave, amplitudes) = make_amplitudes(&set)?;
        Ok(Self::new_modern(random, first_octave, amplitudes))
    }

    /// 1.21.5 `create(RandomSource, int firstOctave, DoubleList amplitudes)`.
    pub fn create_with_amplitudes(
        random: &mut impl RandomSource,
        first_octave: i32,
        amplitudes: Vec<f64>,
    ) -> Self {
        Self::new_modern(random, first_octave, amplitudes)
    }

    /// 1.21.5 `createLegacyForBlendedNoise(RandomSource, IntStream)`.
    pub fn create_legacy_for_blended_noise(
        random: &mut impl RandomSource,
        octaves: impl IntoIterator<Item = i32>,
    ) -> Result<Self, NoiseError> {
        let set: BTreeSet<i32> = octaves.into_iter().collect();
        let (first_octave, amplitudes) = make_amplitudes(&set)?;
        Self::new_legacy(random, first_octave, amplitudes)
    }

    /// 1.21.5 `createLegacyForLegacyNetherBiome(RandomSource, int, DoubleList)`.
    pub fn create_legacy_for_legacy_nether_biome(
        random: &mut impl RandomSource,
        first_octave: i32,
        amplitudes: &[f64],
    ) -> Result<Self, NoiseError> {
        Self::new_legacy(random, first_octave, amplitudes.to_vec())
    }

    fn new_modern(random: &mut impl RandomSource, first_octave: i32, amplitudes: Vec<f64>) -> Self {
        let count = amplitudes.len();
        let mut noise_levels: Vec<Option<ImprovedNoise>> = (0..count).map(|_| None).collect();
        let fork = random.fork_positional();
        for (index, amplitude) in amplitudes.iter().enumerate() {
            if *amplitude != 0.0 {
                let octave = first_octave.wrapping_add(index as i32);
                let name = format!("octave_{octave}");
                let mut level_random = fork.from_hash_of(&name);
                noise_levels[index] = Some(ImprovedNoise::new(&mut level_random));
            }
        }
        Self::finish(first_octave, amplitudes, noise_levels)
    }

    fn new_legacy(
        random: &mut impl RandomSource,
        first_octave: i32,
        amplitudes: Vec<f64>,
    ) -> Result<Self, NoiseError> {
        let count = amplitudes.len() as i32;
        let zero_index = first_octave.wrapping_neg();
        // 1.21.5 loops `for (int i = zeroIndex - 1; i >= 0; i--)`; refuse paths
        // that would iterate astronomically (see LEGACY_WORK_LIMIT).
        if zero_index.wrapping_sub(1) >= LEGACY_WORK_LIMIT {
            return Err(NoiseError::LegacyWorkLimit);
        }
        let mut noise_levels: Vec<Option<ImprovedNoise>> =
            (0..amplitudes.len()).map(|_| None).collect();
        let zero_noise = ImprovedNoise::new(random);
        if zero_index >= 0 && zero_index < count && amplitudes[zero_index as usize] != 0.0 {
            noise_levels[zero_index as usize] = Some(zero_noise);
        }
        for index in (0..zero_index).rev() {
            if index < count {
                if amplitudes[index as usize] != 0.0 {
                    noise_levels[index as usize] = Some(ImprovedNoise::new(random));
                } else {
                    random.consume_count(262);
                }
            } else {
                random.consume_count(262);
            }
        }
        let created = noise_levels.iter().filter(|level| level.is_some()).count();
        let nonzero = amplitudes.iter().filter(|value| **value != 0.0).count();
        if created != nonzero {
            return Err(NoiseError::MissingNoiseLevels);
        }
        if zero_index < count.wrapping_sub(1) {
            return Err(NoiseError::PositiveLegacyOctaves);
        }
        Ok(Self::finish(first_octave, amplitudes, noise_levels))
    }

    fn finish(
        first_octave: i32,
        amplitudes: Vec<f64>,
        noise_levels: Vec<Option<ImprovedNoise>>,
    ) -> Self {
        let count = amplitudes.len() as i32;
        let zero_index = first_octave.wrapping_neg();
        let lowest_freq_input_factor = power_of_two(zero_index.wrapping_neg());
        let lowest_freq_value_factor =
            power_of_two(count.wrapping_sub(1)) / (power_of_two(count) - 1.0);
        let mut noise = Self {
            noise_levels,
            first_octave,
            amplitudes,
            lowest_freq_value_factor,
            lowest_freq_input_factor,
            max_value: 0.0,
        };
        noise.max_value = noise.edge_value(2.0);
        noise
    }

    pub fn max_value(&self) -> f64 {
        self.max_value
    }

    pub fn max_broken_value(&self, d: f64) -> f64 {
        self.edge_value(d + 2.0)
    }

    pub fn edge_value(&self, d: f64) -> f64 {
        let mut sum = 0.0;
        let mut value_factor = self.lowest_freq_value_factor;
        for index in 0..self.noise_levels.len() {
            if self.noise_levels[index].is_some() {
                sum += self.amplitudes[index] * d * value_factor;
            }
            value_factor /= 2.0;
        }
        sum
    }

    pub fn get_value(&self, x: f64, y: f64, z: f64) -> f64 {
        self.get_value_scaled(x, y, z, 0.0, 0.0, false)
    }

    /// 1.21.5 `getValue(double, double, double, double, double, boolean)`.
    pub fn get_value_scaled(
        &self,
        x: f64,
        y: f64,
        z: f64,
        y_scale: f64,
        y_freq: f64,
        fix_y: bool,
    ) -> f64 {
        let mut result = 0.0;
        let mut input_factor = self.lowest_freq_input_factor;
        let mut value_factor = self.lowest_freq_value_factor;
        for index in 0..self.noise_levels.len() {
            if let Some(noise) = &self.noise_levels[index] {
                let sample = noise.noise_with_scale(
                    wrap(x * input_factor),
                    if fix_y {
                        -noise.yo
                    } else {
                        wrap(y * input_factor)
                    },
                    wrap(z * input_factor),
                    y_scale * input_factor,
                    y_freq * input_factor,
                );
                result += self.amplitudes[index] * sample * value_factor;
            }
            input_factor *= 2.0;
            value_factor /= 2.0;
        }
        result
    }

    pub fn get_octave_noise(&self, index: i32) -> Option<&ImprovedNoise> {
        let length = self.noise_levels.len() as i32;
        let target = length.wrapping_sub(1).wrapping_sub(index);
        assert!(
            target >= 0 && (target as usize) < self.noise_levels.len(),
            "octave index out of bounds"
        );
        self.noise_levels[target as usize].as_ref()
    }

    pub fn first_octave(&self) -> i32 {
        self.first_octave
    }

    pub fn amplitudes(&self) -> &[f64] {
        &self.amplitudes
    }

    pub fn noise_levels(&self) -> &[Option<ImprovedNoise>] {
        &self.noise_levels
    }

    pub fn noise_level(&self, index: usize) -> Option<&ImprovedNoise> {
        self.noise_levels
            .get(index)
            .and_then(|level| level.as_ref())
    }

    pub fn lowest_freq_value_factor(&self) -> f64 {
        self.lowest_freq_value_factor
    }

    pub fn lowest_freq_input_factor(&self) -> f64 {
        self.lowest_freq_input_factor
    }
}

fn make_amplitudes(octaves: &BTreeSet<i32>) -> Result<(i32, Vec<f64>), NoiseError> {
    if octaves.is_empty() {
        return Err(NoiseError::NeedSomeOctaves);
    }
    let first_int = *octaves.iter().next().unwrap();
    let last_int = *octaves.iter().next_back().unwrap();
    let neg_first = first_int.wrapping_neg();
    let total = neg_first.wrapping_add(last_int).wrapping_add(1);
    if total < 1 {
        return Err(NoiseError::TotalOctavesNeedsAtLeastOne);
    }
    let mut amplitudes = vec![0.0; total as usize];
    for &octave in octaves {
        let index = octave.wrapping_add(neg_first);
        amplitudes[index as usize] = 1.0;
    }
    Ok((neg_first.wrapping_neg(), amplitudes))
}
