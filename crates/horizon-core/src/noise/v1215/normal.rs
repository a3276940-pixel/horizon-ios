//! Port of 1.21.5 `net.minecraft.world.level.levelgen.synth.NormalNoise`.
use super::error::NoiseError;
use super::perlin::PerlinNoise;
use crate::random::RandomSource;

#[derive(Clone, Debug)]
pub struct NoiseParameters {
    pub first_octave: i32,
    pub amplitudes: Vec<f64>,
}

impl NoiseParameters {
    pub fn new(first_octave: i32, amplitudes: Vec<f64>) -> Self {
        Self {
            first_octave,
            amplitudes,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NormalNoise {
    value_factor: f64,
    first: PerlinNoise,
    second: PerlinNoise,
    max_value: f64,
    parameters: NoiseParameters,
}

impl NormalNoise {
    const INPUT_FACTOR: f64 = 1.0181268882175227;

    pub fn create(random: &mut impl RandomSource, parameters: NoiseParameters) -> Self {
        let first = PerlinNoise::create_with_amplitudes(
            random,
            parameters.first_octave,
            parameters.amplitudes.clone(),
        );
        let second = PerlinNoise::create_with_amplitudes(
            random,
            parameters.first_octave,
            parameters.amplitudes.clone(),
        );
        Self::from_parts(first, second, parameters)
    }

    pub fn create_legacy_nether_biome(
        random: &mut impl RandomSource,
        parameters: NoiseParameters,
    ) -> Result<Self, NoiseError> {
        let first = PerlinNoise::create_legacy_for_legacy_nether_biome(
            random,
            parameters.first_octave,
            &parameters.amplitudes,
        )?;
        let second = PerlinNoise::create_legacy_for_legacy_nether_biome(
            random,
            parameters.first_octave,
            &parameters.amplitudes,
        )?;
        Ok(Self::from_parts(first, second, parameters))
    }

    fn from_parts(first: PerlinNoise, second: PerlinNoise, parameters: NoiseParameters) -> Self {
        let mut min_index = i32::MAX;
        let mut max_index = i32::MIN;
        for (index, amplitude) in parameters.amplitudes.iter().enumerate() {
            if *amplitude != 0.0 {
                let index = index as i32;
                min_index = min_index.min(index);
                max_index = max_index.max(index);
            }
        }
        let span = max_index.wrapping_sub(min_index);
        let value_factor = 0.16666666666666666 / expected_deviation(span);
        let max_value = (first.max_value() + second.max_value()) * value_factor;
        Self {
            value_factor,
            first,
            second,
            max_value,
            parameters,
        }
    }

    pub fn max_value(&self) -> f64 {
        self.max_value
    }

    pub fn get_value(&self, x: f64, y: f64, z: f64) -> f64 {
        let scaled_x = x * Self::INPUT_FACTOR;
        let scaled_y = y * Self::INPUT_FACTOR;
        let scaled_z = z * Self::INPUT_FACTOR;
        (self.first.get_value(x, y, z) + self.second.get_value(scaled_x, scaled_y, scaled_z))
            * self.value_factor
    }

    pub fn parameters(&self) -> &NoiseParameters {
        &self.parameters
    }

    pub fn first(&self) -> &PerlinNoise {
        &self.first
    }

    pub fn second(&self) -> &PerlinNoise {
        &self.second
    }

    pub fn value_factor(&self) -> f64 {
        self.value_factor
    }
}

fn expected_deviation(span: i32) -> f64 {
    0.1 * (1.0 + 1.0 / span.wrapping_add(1) as f64)
}
