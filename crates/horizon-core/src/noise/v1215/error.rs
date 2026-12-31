//! Minecraft 1.21.5 noise errors (the Java exceptions of `PerlinNoise`,
//! `NormalNoise`, `PerlinSimplexNoise` plus the legacy work bound).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseError {
    /// `IllegalArgumentException("Need some octaves!")`
    NeedSomeOctaves,
    /// `IllegalArgumentException("Total number of octaves needs to be >= 1")`
    TotalOctavesNeedsAtLeastOne,
    /// `IllegalStateException("Failed to create correct number of noise levels ...")`
    MissingNoiseLevels,
    /// `IllegalArgumentException("Positive octaves are temporarily disabled")`
    PositiveLegacyOctaves,
    /// Legacy constructor loop would be astronomically large in 1.21.5.
    LegacyWorkLimit,
}

impl std::fmt::Display for NoiseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NeedSomeOctaves => "Need some octaves!",
            Self::TotalOctavesNeedsAtLeastOne => "Total number of octaves needs to be >= 1",
            Self::MissingNoiseLevels => {
                "Failed to create correct number of noise levels for given non-zero amplitudes"
            }
            Self::PositiveLegacyOctaves => "Positive octaves are temporarily disabled",
            Self::LegacyWorkLimit => "legacy initializer exceeds the 4096-octave work bound",
        })
    }
}

impl std::error::Error for NoiseError {}
