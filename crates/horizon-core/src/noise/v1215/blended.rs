//! Port of 1.21.5 `net.minecraft.world.level.levelgen.synth.BlendedNoise`.
use super::math::{clamped_lerp, wrap};
use super::perlin::PerlinNoise;
use crate::random::{RandomSource, XoroshiroRandom};

#[derive(Clone, Debug)]
pub struct BlendedNoise {
    min_limit_noise: PerlinNoise,
    max_limit_noise: PerlinNoise,
    main_noise: PerlinNoise,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_factor: f64,
    y_factor: f64,
    smear_scale_multiplier: f64,
    max_value: f64,
    xz_scale: f64,
    y_scale: f64,
}

impl BlendedNoise {
    pub fn create_unseeded(
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Self {
        let mut random = XoroshiroRandom::new(0);
        Self::new(
            &mut random,
            xz_scale,
            y_scale,
            xz_factor,
            y_factor,
            smear_scale_multiplier,
        )
    }

    pub fn new(
        random: &mut impl RandomSource,
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Self {
        let min_limit_noise = PerlinNoise::create_legacy_for_blended_noise(random, -15..=0)
            .expect("rangeClosed(-15, 0) is valid");
        let max_limit_noise = PerlinNoise::create_legacy_for_blended_noise(random, -15..=0)
            .expect("rangeClosed(-15, 0) is valid");
        let main_noise = PerlinNoise::create_legacy_for_blended_noise(random, -7..=0)
            .expect("rangeClosed(-7, 0) is valid");
        Self::from_parts(
            min_limit_noise,
            max_limit_noise,
            main_noise,
            xz_scale,
            y_scale,
            xz_factor,
            y_factor,
            smear_scale_multiplier,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        min_limit_noise: PerlinNoise,
        max_limit_noise: PerlinNoise,
        main_noise: PerlinNoise,
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Self {
        let xz_multiplier = 684.412 * xz_scale;
        let y_multiplier = 684.412 * y_scale;
        let max_value = min_limit_noise.max_broken_value(y_multiplier);
        Self {
            min_limit_noise,
            max_limit_noise,
            main_noise,
            xz_multiplier,
            y_multiplier,
            xz_factor,
            y_factor,
            smear_scale_multiplier,
            max_value,
            xz_scale,
            y_scale,
        }
    }

    pub fn with_new_random(&self, random: &mut impl RandomSource) -> Self {
        Self::new(
            random,
            self.xz_scale,
            self.y_scale,
            self.xz_factor,
            self.y_factor,
            self.smear_scale_multiplier,
        )
    }

    /// 1.21.5 `compute(DensityFunction.FunctionContext)` for a block coordinate.
    pub fn compute(&self, block_x: i32, block_y: i32, block_z: i32) -> f64 {
        let x = block_x as f64 * self.xz_multiplier;
        let y = block_y as f64 * self.y_multiplier;
        let z = block_z as f64 * self.xz_multiplier;
        let x_div = x / self.xz_factor;
        let y_div = y / self.y_factor;
        let z_div = z / self.xz_factor;
        let smear = self.y_multiplier * self.smear_scale_multiplier;
        let main_smear = smear / self.y_factor;
        let mut main = 0.0;
        let mut min = 0.0;
        let mut max = 0.0;
        let mut factor = 1.0;
        for index in 0..8 {
            if let Some(noise) = self.main_noise.get_octave_noise(index) {
                main += noise.noise_with_scale(
                    wrap(x_div * factor),
                    wrap(y_div * factor),
                    wrap(z_div * factor),
                    main_smear * factor,
                    y_div * factor,
                ) / factor;
            }
            factor /= 2.0;
        }
        let choice = (main / 10.0 + 1.0) / 2.0;
        let high = choice >= 1.0;
        let low = choice <= 0.0;
        factor = 1.0;
        for index in 0..16 {
            let wrapped_x = wrap(x * factor);
            let wrapped_y = wrap(y * factor);
            let wrapped_z = wrap(z * factor);
            let octave_smear = smear * factor;
            if !high {
                if let Some(noise) = self.min_limit_noise.get_octave_noise(index) {
                    min += noise.noise_with_scale(
                        wrapped_x,
                        wrapped_y,
                        wrapped_z,
                        octave_smear,
                        y * factor,
                    ) / factor;
                }
            }
            if !low {
                if let Some(noise) = self.max_limit_noise.get_octave_noise(index) {
                    max += noise.noise_with_scale(
                        wrapped_x,
                        wrapped_y,
                        wrapped_z,
                        octave_smear,
                        y * factor,
                    ) / factor;
                }
            }
            factor /= 2.0;
        }
        clamped_lerp(min / 512.0, max / 512.0, choice) / 128.0
    }

    pub fn min_value(&self) -> f64 {
        -self.max_value
    }

    pub fn max_value(&self) -> f64 {
        self.max_value
    }

    pub fn min_limit_noise(&self) -> &PerlinNoise {
        &self.min_limit_noise
    }

    pub fn max_limit_noise(&self) -> &PerlinNoise {
        &self.max_limit_noise
    }

    pub fn main_noise(&self) -> &PerlinNoise {
        &self.main_noise
    }

    pub fn xz_scale(&self) -> f64 {
        self.xz_scale
    }

    pub fn y_scale(&self) -> f64 {
        self.y_scale
    }

    pub fn xz_factor(&self) -> f64 {
        self.xz_factor
    }

    pub fn y_factor(&self) -> f64 {
        self.y_factor
    }

    pub fn smear_scale_multiplier(&self) -> f64 {
        self.smear_scale_multiplier
    }

    pub fn xz_multiplier(&self) -> f64 {
        self.xz_multiplier
    }

    pub fn y_multiplier(&self) -> f64 {
        self.y_multiplier
    }
}
