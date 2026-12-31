//! Minecraft 1.21.5 double-precision noise classes.
//!
//! This mirrors `net.minecraft.world.level.levelgen.synth` and `Mth` from the
//! 1.21.5 decompiled sources (`ImprovedNoise`, `PerlinNoise`, `NormalNoise`,
//! `SimplexNoise`, `PerlinSimplexNoise`, `BlendedNoise`, `NoiseUtils`). All
//! arithmetic is f64 with the operation order and wrapping integer semantics
//! of the Java sources; the existing 26.3 f32 noise modules stay separate.
mod blended;
mod error;
mod improved;
mod math;
mod normal;
mod perlin;
mod perlin_simplex;
mod simplex;

pub use blended::BlendedNoise;
pub use error::NoiseError;
pub use improved::ImprovedNoise;
pub use math::{
    bias_towards_extreme, clamped_lerp, lerp, lerp2, lerp3, mth_floor, mth_lfloor, smoothstep,
    smoothstep_derivative, wrap,
};
pub use normal::{NoiseParameters, NormalNoise};
pub use perlin::PerlinNoise;
pub use perlin_simplex::PerlinSimplexNoise;
pub use simplex::SimplexNoise;

#[cfg(test)]
mod tests;
