//! Port of 1.21.5 `net.minecraft.world.level.levelgen.synth.ImprovedNoise`.
use super::math::{
    GRADIENTS, gradient_dot, lerp2, lerp3, mth_floor, smoothstep, smoothstep_derivative,
};
use crate::random::RandomSource;

/// `1.0E-7F` in 1.21.5, promoted to double in `noise(x, y, z, yScale, yFreq)`.
const SHIFT_UP_EPSILON: f64 = 1.0e-7_f32 as f64;

#[derive(Clone, Debug)]
pub struct ImprovedNoise {
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
    p: [u8; 256],
}

impl ImprovedNoise {
    pub fn new(random: &mut impl RandomSource) -> Self {
        let xo = random.next_double() * 256.0;
        let yo = random.next_double() * 256.0;
        let zo = random.next_double() * 256.0;
        let mut p = std::array::from_fn(|i| i as u8);
        for i in 0..256 {
            let bound = (256 - i) as i32;
            let j = random.next_int_bound(bound).unwrap() as usize;
            p.swap(i, i + j);
        }
        Self { xo, yo, zo, p }
    }

    pub fn permutation(&self) -> &[u8; 256] {
        &self.p
    }

    fn perm(&self, index: i32) -> i32 {
        i32::from(self.p[(index & 0xFF) as usize])
    }

    fn grad_dot(index: i32, x: f64, y: f64, z: f64) -> f64 {
        gradient_dot(&GRADIENTS[(index & 15) as usize], x, y, z)
    }

    pub fn noise(&self, x: f64, y: f64, z: f64) -> f64 {
        self.noise_with_scale(x, y, z, 0.0, 0.0)
    }

    /// 1.21.5 `noise(double x, double y, double z, double yScale, double yFreq)`.
    pub fn noise_with_scale(&self, x: f64, y: f64, z: f64, y_scale: f64, y_freq: f64) -> f64 {
        let shifted_x = x + self.xo;
        let shifted_y = y + self.yo;
        let shifted_z = z + self.zo;
        let cell_x = mth_floor(shifted_x);
        let cell_y = mth_floor(shifted_y);
        let cell_z = mth_floor(shifted_z);
        let dx = shifted_x - cell_x as f64;
        let dy = shifted_y - cell_y as f64;
        let dz = shifted_z - cell_z as f64;
        let y_offset = if y_scale != 0.0 {
            let limited = if y_freq >= 0.0 && y_freq < dy {
                y_freq
            } else {
                dy
            };
            mth_floor(limited / y_scale + SHIFT_UP_EPSILON) as f64 * y_scale
        } else {
            0.0
        };
        self.sample_and_lerp(cell_x, cell_y, cell_z, dx, dy - y_offset, dz, dy)
    }

    /// 1.21.5 `sampleAndLerp`: the final `dy` parameter is the raw fractional Y
    /// used for the fade, while corner gradients use the y-fudged `dy - yOffset`.
    #[allow(clippy::too_many_arguments)]
    fn sample_and_lerp(
        &self,
        cell_x: i32,
        cell_y: i32,
        cell_z: i32,
        dx: f64,
        dy: f64,
        dz: f64,
        raw_dy: f64,
    ) -> f64 {
        let px0 = self.perm(cell_x);
        let px1 = self.perm(cell_x.wrapping_add(1));
        let pxy00 = self.perm(px0.wrapping_add(cell_y));
        let pxy01 = self.perm(px0.wrapping_add(cell_y).wrapping_add(1));
        let pxy10 = self.perm(px1.wrapping_add(cell_y));
        let pxy11 = self.perm(px1.wrapping_add(cell_y).wrapping_add(1));
        let v0 = Self::grad_dot(self.perm(pxy00.wrapping_add(cell_z)), dx, dy, dz);
        let v1 = Self::grad_dot(self.perm(pxy10.wrapping_add(cell_z)), dx - 1.0, dy, dz);
        let v2 = Self::grad_dot(self.perm(pxy01.wrapping_add(cell_z)), dx, dy - 1.0, dz);
        let v3 = Self::grad_dot(
            self.perm(pxy11.wrapping_add(cell_z)),
            dx - 1.0,
            dy - 1.0,
            dz,
        );
        let v4 = Self::grad_dot(
            self.perm(pxy00.wrapping_add(cell_z).wrapping_add(1)),
            dx,
            dy,
            dz - 1.0,
        );
        let v5 = Self::grad_dot(
            self.perm(pxy10.wrapping_add(cell_z).wrapping_add(1)),
            dx - 1.0,
            dy,
            dz - 1.0,
        );
        let v6 = Self::grad_dot(
            self.perm(pxy01.wrapping_add(cell_z).wrapping_add(1)),
            dx,
            dy - 1.0,
            dz - 1.0,
        );
        let v7 = Self::grad_dot(
            self.perm(pxy11.wrapping_add(cell_z).wrapping_add(1)),
            dx - 1.0,
            dy - 1.0,
            dz - 1.0,
        );
        let fade_x = smoothstep(dx);
        let fade_y = smoothstep(raw_dy);
        let fade_z = smoothstep(dz);
        lerp3(fade_x, fade_y, fade_z, v0, v1, v2, v3, v4, v5, v6, v7)
    }

    pub fn noise_with_derivative(&self, x: f64, y: f64, z: f64, derivative: &mut [f64; 3]) -> f64 {
        let shifted_x = x + self.xo;
        let shifted_y = y + self.yo;
        let shifted_z = z + self.zo;
        let cell_x = mth_floor(shifted_x);
        let cell_y = mth_floor(shifted_y);
        let cell_z = mth_floor(shifted_z);
        let dx = shifted_x - cell_x as f64;
        let dy = shifted_y - cell_y as f64;
        let dz = shifted_z - cell_z as f64;
        self.sample_with_derivative(cell_x, cell_y, cell_z, dx, dy, dz, derivative)
    }

    #[allow(clippy::too_many_arguments)]
    fn sample_with_derivative(
        &self,
        cell_x: i32,
        cell_y: i32,
        cell_z: i32,
        dx: f64,
        dy: f64,
        dz: f64,
        derivative: &mut [f64; 3],
    ) -> f64 {
        let px0 = self.perm(cell_x);
        let px1 = self.perm(cell_x.wrapping_add(1));
        let pxy00 = self.perm(px0.wrapping_add(cell_y));
        let pxy01 = self.perm(px0.wrapping_add(cell_y).wrapping_add(1));
        let pxy10 = self.perm(px1.wrapping_add(cell_y));
        let pxy11 = self.perm(px1.wrapping_add(cell_y).wrapping_add(1));
        let g0 = GRADIENTS[(self.perm(pxy00.wrapping_add(cell_z)) & 15) as usize];
        let g1 = GRADIENTS[(self.perm(pxy10.wrapping_add(cell_z)) & 15) as usize];
        let g2 = GRADIENTS[(self.perm(pxy01.wrapping_add(cell_z)) & 15) as usize];
        let g3 = GRADIENTS[(self.perm(pxy11.wrapping_add(cell_z)) & 15) as usize];
        let g4 = GRADIENTS[(self.perm(pxy00.wrapping_add(cell_z).wrapping_add(1)) & 15) as usize];
        let g5 = GRADIENTS[(self.perm(pxy10.wrapping_add(cell_z).wrapping_add(1)) & 15) as usize];
        let g6 = GRADIENTS[(self.perm(pxy01.wrapping_add(cell_z).wrapping_add(1)) & 15) as usize];
        let g7 = GRADIENTS[(self.perm(pxy11.wrapping_add(cell_z).wrapping_add(1)) & 15) as usize];
        let v0 = gradient_dot(&g0, dx, dy, dz);
        let v1 = gradient_dot(&g1, dx - 1.0, dy, dz);
        let v2 = gradient_dot(&g2, dx, dy - 1.0, dz);
        let v3 = gradient_dot(&g3, dx - 1.0, dy - 1.0, dz);
        let v4 = gradient_dot(&g4, dx, dy, dz - 1.0);
        let v5 = gradient_dot(&g5, dx - 1.0, dy, dz - 1.0);
        let v6 = gradient_dot(&g6, dx, dy - 1.0, dz - 1.0);
        let v7 = gradient_dot(&g7, dx - 1.0, dy - 1.0, dz - 1.0);

        let fade_x = smoothstep(dx);
        let fade_y = smoothstep(dy);
        let fade_z = smoothstep(dz);
        let grad_x = lerp3(
            fade_x,
            fade_y,
            fade_z,
            g0[0] as f64,
            g1[0] as f64,
            g2[0] as f64,
            g3[0] as f64,
            g4[0] as f64,
            g5[0] as f64,
            g6[0] as f64,
            g7[0] as f64,
        );
        let grad_y = lerp3(
            fade_x,
            fade_y,
            fade_z,
            g0[1] as f64,
            g1[1] as f64,
            g2[1] as f64,
            g3[1] as f64,
            g4[1] as f64,
            g5[1] as f64,
            g6[1] as f64,
            g7[1] as f64,
        );
        let grad_z = lerp3(
            fade_x,
            fade_y,
            fade_z,
            g0[2] as f64,
            g1[2] as f64,
            g2[2] as f64,
            g3[2] as f64,
            g4[2] as f64,
            g5[2] as f64,
            g6[2] as f64,
            g7[2] as f64,
        );
        let change_x = lerp2(fade_y, fade_z, v1 - v0, v3 - v2, v5 - v4, v7 - v6);
        let change_y = lerp2(fade_z, fade_x, v2 - v0, v6 - v4, v3 - v1, v7 - v5);
        let change_z = lerp2(fade_x, fade_y, v4 - v0, v5 - v1, v6 - v2, v7 - v3);
        let fade_dx = smoothstep_derivative(dx);
        let fade_dy = smoothstep_derivative(dy);
        let fade_dz = smoothstep_derivative(dz);
        let dx_delta = grad_x + fade_dx * change_x;
        let dy_delta = grad_y + fade_dy * change_y;
        let dz_delta = grad_z + fade_dz * change_z;
        derivative[0] += dx_delta;
        derivative[1] += dy_delta;
        derivative[2] += dz_delta;
        lerp3(fade_x, fade_y, fade_z, v0, v1, v2, v3, v4, v5, v6, v7)
    }
}
