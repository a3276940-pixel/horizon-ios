//! Exact 1.21.5 `Mth`, `PerlinNoise.wrap` and `NoiseUtils` helpers.
//!
//! Every operation order mirrors the decompiled 1.21.5 sources; these are all
//! double-precision operations in 1.21.5 (unlike the 26.3 f32 noise model).

use crate::jmath;

/// 1.21.5 `Mth.floor(double)`: Java's `(int)` cast followed by a wrapping
/// subtraction for negative fractional values.
///
/// Java casts truncate toward zero (NaN to 0, saturating at the int range), and
/// the `-1` is a wrapping int subtraction. In particular values below `-2^31`
/// and `-inf` produce `Integer.MIN_VALUE - 1 == Integer.MAX_VALUE`.
pub fn mth_floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value < truncated as f64 {
        truncated.wrapping_sub(1)
    } else {
        truncated
    }
}

/// 1.21.5 `Mth.lfloor(double)`: the `long` equivalent of [`mth_floor`].
pub fn mth_lfloor(value: f64) -> i64 {
    let truncated = value as i64;
    if value < truncated as f64 {
        truncated.wrapping_sub(1)
    } else {
        truncated
    }
}

/// 1.21.5 `Mth.smoothstep(double)`.
pub fn smoothstep(d: f64) -> f64 {
    d * d * d * (d * (d * 6.0 - 15.0) + 10.0)
}

/// 1.21.5 `Mth.smoothstepDerivative(double)`.
pub fn smoothstep_derivative(d: f64) -> f64 {
    30.0 * d * d * (d - 1.0) * (d - 1.0)
}

/// 1.21.5 `Mth.lerp(double, double, double)`.
pub fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

/// 1.21.5 `Mth.lerp2`: interpolates the four corners with `a` then `b`.
pub fn lerp2(a: f64, b: f64, v00: f64, v10: f64, v01: f64, v11: f64) -> f64 {
    lerp(b, lerp(a, v00, v10), lerp(a, v01, v11))
}

/// 1.21.5 `Mth.lerp3`: interpolates the eight corners with `a`, `b`, then `c`.
pub fn lerp3(
    a: f64,
    b: f64,
    c: f64,
    v000: f64,
    v100: f64,
    v010: f64,
    v110: f64,
    v001: f64,
    v101: f64,
    v011: f64,
    v111: f64,
) -> f64 {
    lerp(
        c,
        lerp2(a, b, v000, v100, v010, v110),
        lerp2(a, b, v001, v101, v011, v111),
    )
}

/// 1.21.5 `Mth.clampedLerp(double, double, double)`.
pub fn clamped_lerp(start: f64, end: f64, amount: f64) -> f64 {
    if amount < 0.0 {
        start
    } else if amount > 1.0 {
        end
    } else {
        lerp(amount, start, end)
    }
}

/// 1.21.5 `PerlinNoise.wrap(double)`; there is no far-lands fast path.
pub fn wrap(value: f64) -> f64 {
    value - mth_lfloor(value / 33_554_432.0 + 0.5) as f64 * 33_554_432.0
}

/// 1.21.5 `NoiseUtils.biasTowardsExtreme(double, double)`.
pub fn bias_towards_extreme(value: f64, factor: f64) -> f64 {
    let pi = std::f64::consts::PI;
    value + jmath::sin(pi * value) * factor / pi
}

/// `Math.pow(2.0, exponent)` for an integer exponent: exact powers of two,
/// subnormals down to 2^-1074 and IEEE overflow/underflow.
pub(crate) fn power_of_two(exponent: i32) -> f64 {
    match exponent {
        ..=-1075 => 0.0,
        -1074..=-1023 => f64::from_bits(1_u64 << (exponent + 1074)),
        -1022..=1023 => f64::from_bits(((exponent + 1023) as u64) << 52),
        _ => f64::INFINITY,
    }
}

/// The 16-entry gradient table shared by `SimplexNoise` and `ImprovedNoise`.
/// The last four entries repeat directions, as in 1.21.5.
pub(crate) const GRADIENTS: [[i32; 3]; 16] = [
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, 1],
    [0, 1, -1],
    [0, -1, -1],
    [1, 1, 0],
    [0, -1, 1],
    [-1, 1, 0],
    [0, -1, -1],
];

/// 1.21.5 `SimplexNoise.dot(int[], double, double, double)`.
pub(crate) fn gradient_dot(gradient: &[i32; 3], x: f64, y: f64, z: f64) -> f64 {
    gradient[0] as f64 * x + gradient[1] as f64 * y + gradient[2] as f64 * z
}
