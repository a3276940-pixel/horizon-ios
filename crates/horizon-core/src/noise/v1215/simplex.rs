//! Port of 1.21.5 `net.minecraft.world.level.levelgen.synth.SimplexNoise`.
use super::math::{GRADIENTS, gradient_dot, mth_floor};
use crate::random::RandomSource;

const SQRT_3: f64 = f64::from_bits(0x3ffb_b67a_e858_4caa); // Math.sqrt(3.0)
const F2: f64 = 0.5 * (SQRT_3 - 1.0);
const G2: f64 = (3.0 - SQRT_3) / 6.0;

#[derive(Clone, Debug)]
pub struct SimplexNoise {
    p: [i32; 512],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

impl SimplexNoise {
    pub fn new(random: &mut impl RandomSource) -> Self {
        let xo = random.next_double() * 256.0;
        let yo = random.next_double() * 256.0;
        let zo = random.next_double() * 256.0;
        let mut p = [0i32; 512];
        let mut i = 0;
        while i < 256 {
            p[i] = i as i32;
            i += 1;
        }
        for i in 0..256 {
            let bound = (256 - i) as i32;
            let j = random.next_int_bound(bound).unwrap() as usize;
            p.swap(i, i + j);
        }
        Self { p, xo, yo, zo }
    }

    /// The first 256 entries of the permutation array (`p[0..256]`).
    pub fn permutation(&self) -> &[i32] {
        &self.p[..256]
    }

    fn perm(&self, index: i32) -> i32 {
        self.p[(index & 0xFF) as usize]
    }

    fn get_corner_noise_3d(&self, index: i32, x: f64, y: f64, z: f64, radius: f64) -> f64 {
        let mut att = radius - x * x - y * y - z * z;
        if att < 0.0 {
            0.0
        } else {
            att *= att;
            att * att * gradient_dot(&GRADIENTS[index as usize], x, y, z)
        }
    }

    pub fn get_value_2d(&self, x: f64, y: f64) -> f64 {
        let s = (x + y) * F2;
        let i = mth_floor(x + s);
        let j = mth_floor(y + s);
        // Java adds the two ints before widening: overflow wraps like int.
        let t = i.wrapping_add(j) as f64 * G2;
        let x0 = i as f64 - t;
        let y0 = j as f64 - t;
        let dx0 = x - x0;
        let dy0 = y - y0;
        let (i1, j1) = if dx0 > dy0 { (1, 0) } else { (0, 1) };
        let dx1 = dx0 - i1 as f64 + G2;
        let dy1 = dy0 - j1 as f64 + G2;
        let dx2 = dx0 - 1.0 + 2.0 * G2;
        let dy2 = dy0 - 1.0 + 2.0 * G2;
        let ci = i & 0xFF;
        let cj = j & 0xFF;
        let g0 = self.perm(ci.wrapping_add(self.perm(cj))) % 12;
        let g1 = self.perm(
            ci.wrapping_add(i1)
                .wrapping_add(self.perm(cj.wrapping_add(j1))),
        ) % 12;
        let g2 = self.perm(
            ci.wrapping_add(1)
                .wrapping_add(self.perm(cj.wrapping_add(1))),
        ) % 12;
        let n0 = self.get_corner_noise_3d(g0, dx0, dy0, 0.0, 0.5);
        let n1 = self.get_corner_noise_3d(g1, dx1, dy1, 0.0, 0.5);
        let n2 = self.get_corner_noise_3d(g2, dx2, dy2, 0.0, 0.5);
        70.0 * (n0 + n1 + n2)
    }

    pub fn get_value_3d(&self, x: f64, y: f64, z: f64) -> f64 {
        let s = (x + y + z) * 0.3333333333333333;
        let i = mth_floor(x + s);
        let j = mth_floor(y + s);
        let k = mth_floor(z + s);
        let t = i.wrapping_add(j).wrapping_add(k) as f64 * 0.16666666666666666;
        let x0 = i as f64 - t;
        let y0 = j as f64 - t;
        let z0 = k as f64 - t;
        let dx0 = x - x0;
        let dy0 = y - y0;
        let dz0 = z - z0;
        let (i1, j1, k1, i2, j2, k2) = if dx0 >= dy0 {
            if dy0 >= dz0 {
                (1, 0, 0, 1, 1, 0)
            } else if dx0 >= dz0 {
                (1, 0, 0, 1, 0, 1)
            } else {
                (0, 0, 1, 1, 0, 1)
            }
        } else if dy0 < dz0 {
            (0, 0, 1, 0, 1, 1)
        } else if dx0 < dz0 {
            (0, 1, 0, 0, 1, 1)
        } else {
            (0, 1, 0, 1, 1, 0)
        };
        let dx1 = dx0 - i1 as f64 + 0.16666666666666666;
        let dy1 = dy0 - j1 as f64 + 0.16666666666666666;
        let dz1 = dz0 - k1 as f64 + 0.16666666666666666;
        let dx2 = dx0 - i2 as f64 + 0.3333333333333333;
        let dy2 = dy0 - j2 as f64 + 0.3333333333333333;
        let dz2 = dz0 - k2 as f64 + 0.3333333333333333;
        let dx3 = dx0 - 1.0 + 0.5;
        let dy3 = dy0 - 1.0 + 0.5;
        let dz3 = dz0 - 1.0 + 0.5;
        let ci = i & 0xFF;
        let cj = j & 0xFF;
        let ck = k & 0xFF;
        let g0 = self.perm(ci.wrapping_add(self.perm(cj.wrapping_add(self.perm(ck))))) % 12;
        let g1 = self.perm(
            ci.wrapping_add(i1).wrapping_add(
                self.perm(
                    cj.wrapping_add(j1)
                        .wrapping_add(self.perm(ck.wrapping_add(k1))),
                ),
            ),
        ) % 12;
        let g2 = self.perm(
            ci.wrapping_add(i2).wrapping_add(
                self.perm(
                    cj.wrapping_add(j2)
                        .wrapping_add(self.perm(ck.wrapping_add(k2))),
                ),
            ),
        ) % 12;
        let g3 = self.perm(
            ci.wrapping_add(1).wrapping_add(
                self.perm(
                    cj.wrapping_add(1)
                        .wrapping_add(self.perm(ck.wrapping_add(1))),
                ),
            ),
        ) % 12;
        let n0 = self.get_corner_noise_3d(g0, dx0, dy0, dz0, 0.6);
        let n1 = self.get_corner_noise_3d(g1, dx1, dy1, dz1, 0.6);
        let n2 = self.get_corner_noise_3d(g2, dx2, dy2, dz2, 0.6);
        let n3 = self.get_corner_noise_3d(g3, dx3, dy3, dz3, 0.6);
        32.0 * (n0 + n1 + n2 + n3)
    }
}
