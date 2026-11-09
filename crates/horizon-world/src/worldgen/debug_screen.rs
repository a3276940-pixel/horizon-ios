//! The generator's lines on F3 (1.21.5): `NoiseBasedChunkGenerator.addDebugScreenInfo`
//! and `MultiNoiseBiomeSource.addDebugInfo` with the `OverworldBiomeBuilder` debug strings.
use super::climate::{TargetPoint, quantize, unquantize};

/// `NoiseRouterData.peaksAndValleys(float)`.
pub fn peaks_and_valleys(weirdness: f32) -> f32 {
    -((weirdness.abs() - 0.666_666_7_f32).abs() - 0.333_333_34_f32) * 3.0
}

/// The router functions `addDebugScreenInfo` reads, at one point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouterSample {
    pub temperature: f32,
    pub vegetation: f32,
    pub continents: f32,
    pub erosion: f32,
    pub depth: f32,
    pub ridges: f32,
    /// `initialDensityWithoutJaggedness`; `None` when the noise settings do not name it.
    pub initial_density_without_jaggedness: Option<f32>,
    pub final_density: f32,
}

/// `NoiseBasedChunkGenerator.addDebugScreenInfo`: `DecimalFormat("0.000")` of each function.
pub fn noise_router_line(s: &RouterSample) -> String {
    let three = |v: f64| format!("{v:.3}");
    format!(
        "NoiseRouter T: {} V: {} C: {} E: {} D: {} W: {} PV: {} AS: {} N: {}",
        three(f64::from(s.temperature)),
        three(f64::from(s.vegetation)),
        three(f64::from(s.continents)),
        three(f64::from(s.erosion)),
        three(f64::from(s.depth)),
        three(f64::from(s.ridges)),
        three(f64::from(peaks_and_valleys(s.ridges))),
        // Horizon's noise settings (26.x data) have no such function: `??`, as the
        // overlay's server heightmaps show what it cannot read.
        s.initial_density_without_jaggedness
            .map_or_else(|| "??".to_owned(), |v| three(f64::from(v))),
        three(f64::from(s.final_density)),
    )
}

/// `Climate.Parameter.max()` of the `OverworldBiomeBuilder` spans.
const TEMPERATURE_MAX: [f32; 5] = [-0.45, -0.15, 0.2, 0.55, 1.0];
const HUMIDITY_MAX: [f32; 5] = [-0.35, -0.1, 0.1, 0.3, 1.0];
const EROSION_MAX: [f32; 7] = [-0.78, -0.375, -0.2225, 0.05, 0.45, 0.55, 1.0];

/// `OverworldBiomeBuilder.getDebugStringForPeaksAndValleys`.
fn peaks_and_valleys_name(value: f64) -> &'static str {
    if value < f64::from(peaks_and_valleys(0.05)) {
        "Valley"
    } else if value < f64::from(peaks_and_valleys(0.266_666_68)) {
        "Low"
    } else if value < f64::from(peaks_and_valleys(0.4)) {
        "Mid"
    } else if value < f64::from(peaks_and_valleys(0.566_666_66)) {
        "High"
    } else {
        "Peak"
    }
}

/// `OverworldBiomeBuilder.getDebugStringForContinentalness`.
fn continentalness_name(value: f32) -> &'static str {
    let q = quantize(value);
    if q < quantize(-1.05) {
        "Mushroom fields"
    } else if q < quantize(-0.455) {
        "Deep ocean"
    } else if q < quantize(-0.19) {
        "Ocean"
    } else if q < quantize(-0.11) {
        "Coast"
    } else if q < quantize(0.03) {
        "Near inland"
    } else if q < quantize(0.3) {
        "Mid inland"
    } else {
        "Far inland"
    }
}

/// `OverworldBiomeBuilder.getDebugStringForNoiseValue`: the index of the span
/// the value is under, `?` past the last.
fn noise_index(value: f32, maxes: &[f32]) -> String {
    let q = quantize(value);
    maxes
        .iter()
        .position(|&max| q < quantize(max))
        .map_or_else(|| "?".to_owned(), |i| i.to_string())
}

/// `MultiNoiseBiomeSource.addDebugInfo` for the climate sampled at the feet's quart.
pub fn biome_builder_line(target: TargetPoint) -> String {
    // Climate.unquantizeCoord of the quantized sample.
    let continentalness = unquantize(target.continentalness);
    let erosion = unquantize(target.erosion);
    let temperature = unquantize(target.temperature);
    let humidity = unquantize(target.humidity);
    let weirdness = unquantize(target.weirdness);
    let pv = f64::from(peaks_and_valleys(weirdness));
    format!(
        "Biome builder PV: {} C: {} E: {} T: {} H: {}",
        peaks_and_valleys_name(pv),
        continentalness_name(continentalness),
        noise_index(erosion, &EROSION_MAX),
        noise_index(temperature, &TEMPERATURE_MAX),
        noise_index(humidity, &HUMIDITY_MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_router_line_has_vanillas_labels_and_three_decimals() {
        let line = noise_router_line(&RouterSample {
            temperature: 0.12345,
            vegetation: -0.5,
            continents: 0.0,
            erosion: 1.0,
            depth: 0.0004,
            ridges: 0.0,
            initial_density_without_jaggedness: None,
            final_density: -0.0001,
        });
        assert_eq!(
            line,
            "NoiseRouter T: 0.123 V: -0.500 C: 0.000 E: 1.000 D: 0.000 W: 0.000 PV: -1.000 AS: ?? N: -0.000"
        );
        let with = noise_router_line(&RouterSample {
            temperature: 0.0,
            vegetation: 0.0,
            continents: 0.0,
            erosion: 0.0,
            depth: 0.0,
            ridges: 0.0,
            initial_density_without_jaggedness: Some(0.25),
            final_density: 0.0,
        });
        assert!(with.contains(" AS: 0.250 N: "), "{with}");
    }

    #[test]
    fn peaks_and_valleys_folds_the_ridges() {
        assert!((peaks_and_valleys(0.0) + 1.0).abs() < 1e-6);
        assert!((peaks_and_valleys(0.666_666_7) - 1.0).abs() < 1e-6);
        assert!(peaks_and_valleys(-1.0).abs() < 1e-6);
    }

    #[test]
    fn the_builder_line_names_the_climate_bands() {
        let point =
            |t: f32, h: f32, c: f32, e: f32, w: f32| TargetPoint::from_values([t, h, c, e, 0.0, w]);
        // Weirdness 0 folds to the lowest valley; continentalness 0.5 is far inland.
        assert_eq!(
            biome_builder_line(point(0.0, 0.0, 0.5, 0.0, 0.0)),
            "Biome builder PV: Valley C: Far inland E: 3 T: 2 H: 2"
        );
        assert_eq!(
            biome_builder_line(point(-0.9, -0.9, -1.1, -0.9, 0.6667)),
            "Biome builder PV: Peak C: Mushroom fields E: 0 T: 0 H: 0"
        );
        assert_eq!(
            biome_builder_line(point(0.9, 0.9, -0.3, 0.9, 0.35)),
            "Biome builder PV: Mid C: Ocean E: 6 T: 4 H: 4"
        );
        // Past the last span (1.0 itself is not under it).
        assert_eq!(noise_index(1.0, &TEMPERATURE_MAX), "?");
        assert_eq!(continentalness_name(-0.05), "Near inland");
        assert_eq!(continentalness_name(0.1), "Mid inland");
        assert_eq!(continentalness_name(-0.15), "Coast");
        assert_eq!(continentalness_name(-0.6), "Deep ocean");
    }
}
