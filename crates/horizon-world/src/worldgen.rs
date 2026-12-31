//! Version-specific noise, density registry and terrain-router JSON decoding.
//! Complete terrain generation remains pending.
pub mod anchor;
pub mod aquifer;
pub mod bamboo;
pub mod biome;
pub mod biome_chunk;
pub mod biome_predicate;
pub mod biome_source;
pub mod biome_temperature;
pub mod biome_weather;
pub mod blending;
pub mod block_blob;
pub mod block_column;
pub mod block_feature;
pub mod block_pile;
pub mod block_predicate;
pub mod blue_ice;
pub mod bonus_chest;
pub mod bulk_section;
pub mod carver;
pub mod carving;
pub mod cave;
pub mod chorus_plant;
pub mod climate;
pub mod debug_screen;
pub mod decoration;
pub mod decoration_order;
pub mod delta;
pub mod density;
pub mod disk;
pub mod dripstone;
pub mod end_gateway;
pub mod end_podium;
pub mod end_spike;
pub mod feature;
pub mod feature_catalog;
pub mod feature_graph;
pub mod feature_region;
pub mod feature_sort;
pub mod features_1215;
pub mod fluid_predicate;
pub mod fungus;
pub mod generator;
mod generator_blocks;
mod generator_decoration;
mod generator_structures;
pub mod height_provider;
pub mod iceberg;
pub mod live;
mod long_set;
pub mod material_condition;
pub mod material_extensions;
pub mod material_stage;
pub mod material_surface;
pub mod ore_feature;
pub mod ore_veinifier;
pub mod overrides;
pub mod placement;
pub mod projected;
pub mod replace_blobs;
pub mod root_system;
pub mod router;
pub mod rule_test;
pub mod sculk;
pub mod settings;
pub mod simple_block;
pub mod snow_freeze;
pub mod spawn_finder;
pub mod speleothem;
pub mod spike;
pub mod spring;
pub mod state_provider;
pub mod structure;
pub mod tags;
pub mod terrain;
pub mod tree;
pub(crate) mod tree_blocks;
pub mod underwater_magma;
pub mod value_provider;
pub mod vegetation;
pub mod vines;
pub mod weighted;
pub mod write_zone;
use horizon_core::noise::v1215::{NoiseError, NoiseParameters};
use serde_json::value::RawValue;
use std::collections::BTreeMap;

#[derive(Debug)]
pub enum DecodeError {
    Json(serde_json::Error),
    Field(&'static str),
    Noise(NoiseError),
    Graph(horizon_core::density::graph::CompileError),
    Sample(horizon_core::density::SampleError),
    Registry(String),
}
impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(error) => error.fmt(f),
            Self::Field(field) => write!(f, "invalid world generation field: {field}"),
            Self::Noise(error) => error.fmt(f),
            Self::Graph(error) => error.fmt(f),
            Self::Sample(error) => error.fmt(f),
            Self::Registry(error) => f.write_str(error),
        }
    }
}
impl std::error::Error for DecodeError {}
impl From<serde_json::Error> for DecodeError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}
impl From<NoiseError> for DecodeError {
    fn from(value: NoiseError) -> Self {
        Self::Noise(value)
    }
}

impl From<horizon_core::density::graph::CompileError> for DecodeError {
    fn from(value: horizon_core::density::graph::CompileError) -> Self {
        Self::Graph(value)
    }
}

impl From<horizon_core::density::SampleError> for DecodeError {
    fn from(value: horizon_core::density::SampleError) -> Self {
        Self::Sample(value)
    }
}

type Object = BTreeMap<String, Box<RawValue>>;
fn optional<'a>(object: &'a Object, name: &str) -> Option<&'a RawValue> {
    object
        .get(name)
        .map(AsRef::as_ref)
        .filter(|raw| raw.get() != "null")
}
fn required<'a>(object: &'a Object, name: &'static str) -> Result<&'a RawValue, DecodeError> {
    optional(object, name).ok_or(DecodeError::Field(name))
}
fn number_text(raw: &RawValue) -> Result<&str, DecodeError> {
    let text = raw.get();
    if text.starts_with('-') || text.starts_with(|c: char| c.is_ascii_digit()) {
        Ok(text)
    } else {
        Err(DecodeError::Field("number"))
    }
}
fn double(raw: &RawValue) -> Result<f64, DecodeError> {
    number_text(raw)?
        .parse()
        .map_err(|_| DecodeError::Field("number"))
}

// Gson's lazily parsed numbers use BigDecimal.intValue for decimal/exponent
// forms: truncate toward zero, then retain the low 32 bits. Converting through
// f64 would both round large integers and saturate rather than wrap.
fn integer(raw: &RawValue) -> Result<i32, DecodeError> {
    let text = number_text(raw)?;
    let negative = text.starts_with('-');
    let text = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (
            mantissa,
            exponent
                .parse::<i32>()
                .map_err(|_| DecodeError::Field("integer exponent"))? as i64,
        ),
        None => (text, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = whole.bytes().chain(fraction.bytes());
    let length = whole.len() as i64 + exponent;
    if length <= 0 {
        return Ok(0);
    }
    let available = whole.len() as i64 + fraction.len() as i64;
    let zeroes = (length - available).max(0);
    if zeroes >= 32 {
        return Ok(0);
    }
    let mut result = 0u32;
    for digit in digits.take(length as usize) {
        result = result
            .wrapping_mul(10)
            .wrapping_add(u32::from(digit - b'0'));
    }
    for _ in 0..zeroes {
        result = result.wrapping_mul(10);
    }
    Ok(if negative {
        result.wrapping_neg()
    } else {
        result
    } as i32)
}
fn int_range(raw: &RawValue, name: &'static str, low: i32, high: i32) -> Result<i32, DecodeError> {
    let value = integer(raw)?;
    if (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(DecodeError::Field(name))
    }
}
fn double_range(
    raw: &RawValue,
    name: &'static str,
    low: f64,
    high: f64,
) -> Result<f64, DecodeError> {
    let value = double(raw)?;
    if value.total_cmp(&low).is_ge() && value.total_cmp(&high).is_le() {
        Ok(value)
    } else {
        Err(DecodeError::Field(name))
    }
}

/// Decode normal-noise parameters from strict JSON. Both the prepared 26.3
/// form (`base_octave`/`octave_count`/`amplitude_modifiers`) and 1.21.5's
/// (`firstOctave`/`amplitudes`) are accepted; 26.3 `base_amplitude` is ignored
/// because 1.21.5 amplitudes are absolute. Numeric tokens retain their decimal
/// text; all rounding occurs at f64. Unknown object fields are ignored, as in
/// vanilla's codec.
pub fn decode_noise(json: &str) -> Result<NoiseParameters, DecodeError> {
    let object: Object = serde_json::from_str(json)?;
    if optional(&object, "firstOctave").is_some() || optional(&object, "amplitudes").is_some() {
        let base = int_range(required(&object, "firstOctave")?, "firstOctave", i32::MIN, i32::MAX)?;
        let values: Vec<Box<RawValue>> =
            serde_json::from_str(required(&object, "amplitudes")?.get())?;
        // 1.21.5 `Codec.DOUBLE.listOf()` has no length or finiteness bound.
        let amplitudes = values
            .iter()
            .map(|raw| double(raw))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(NoiseParameters::new(base, amplitudes));
    }
    let base = int_range(required(&object, "base_octave")?, "base_octave", -32, 32)?;
    let count = optional(&object, "octave_count")
        .map(|raw| int_range(raw, "octave_count", 1, 32))
        .transpose()?
        .unwrap_or(1);
    let amplitude = optional(&object, "base_amplitude")
        .map(|raw| double_range(raw, "base_amplitude", 1e-5f32 as f64, 1e6))
        .transpose()?
        .unwrap_or(1.0);
    let _normalize = match optional(&object, "normalize") {
        None => true,
        Some(raw) => match raw.get() {
            "true" => true,
            "false" => false,
            text if text.starts_with('"') && serde_json::from_str::<String>(text)? == "legacy" => {
                true
            }
            _ => return Err(DecodeError::Field("normalize")),
        },
    };
    let _ = (amplitude, _normalize);
    let modifiers: Vec<Box<RawValue>> = optional(&object, "amplitude_modifiers")
        .map(|raw| serde_json::from_str(raw.get()))
        .transpose()?
        .unwrap_or_default();
    if modifiers.len() > 32 || (!modifiers.is_empty() && modifiers.len() != count as usize) {
        return Err(DecodeError::Field("amplitude_modifiers"));
    }
    let amplitudes = if modifiers.is_empty() {
        vec![1.0; count as usize]
    } else {
        modifiers
            .iter()
            .map(|raw| double_range(raw, "amplitude_modifiers", 0.0, 1e6))
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(NoiseParameters::new(base, amplitudes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_integers_wrap_without_floating_point_conversion() {
        for (text, expected) in [
            ("4294967295", -1),
            ("4294967296.5", 0),
            ("-4294967297.9", -1),
            ("1.9999999999999999999", 1),
            ("12e1", 120),
            ("123e-1", 12),
            ("-123e-3", 0),
            ("123e99", 0),
        ] {
            let raw: Box<RawValue> = serde_json::from_str(text).unwrap();
            assert_eq!(integer(&raw).unwrap(), expected, "{text}");
        }
    }
    #[test]
    fn codec_defaults_and_empty_modifiers_match_explicit_parameters() {
        let a = decode_noise(r#"{"base_octave":-7}"#).unwrap();
        let b = decode_noise(r#"{"base_octave":-7,"base_amplitude":1,"octave_count":1,"normalize":true,"amplitude_modifiers":[],"unknown":42}"#).unwrap();
        assert_eq!(a.first_octave, b.first_octave);
        assert_eq!(a.amplitudes, b.amplitudes);
        let c = decode_noise(r#"{"base_octave":-9,"octave_count":3,"amplitude_modifiers":[1.0,0.5,0.0],"base_amplitude":0.9}"#).unwrap();
        assert_eq!(c.first_octave, -9);
        assert_eq!(c.amplitudes, vec![1.0, 0.5, 0.0]);
        let d = decode_noise(r#"{"firstOctave":-7,"amplitudes":[1.0,0.5],"unknown":42}"#).unwrap();
        assert_eq!(d.first_octave, -7);
        assert_eq!(d.amplitudes, vec![1.0, 0.5]);
        assert!(decode_noise(r#"{"base_octave":-7,"octave_count":0}"#).is_err());
        assert!(decode_noise(r#"{"base_octave":-7,"normalize":0}"#).is_err());
        assert!(decode_noise(r#"{"base_octave":-7,"amplitude_modifiers":[-0]}"#).is_err());
        assert!(decode_noise(r#"{"base_octave":-7,"amplitude_modifiers":[-0.0]}"#).is_err());
        assert!(
            decode_noise(r#"{"base_octave":-7,"octave_count":2,"amplitude_modifiers":[1]}"#)
                .is_err()
        );
        assert!(decode_noise(r#"{"firstOctave":-7}"#).is_err());
        assert!(decode_noise(r#"{"firstOctave":-7,"amplitudes":"x"}"#).is_err());
    }
    #[test]
    fn native_1215_noise_codec_bounds_and_integer_conversion() {
        for (token, expected) in [
            ("4294967295", -1),
            ("4294967296", 0),
            ("-4294967297.9", -1),
            ("1.9999999999999999999", 1),
            ("12e1", 120),
            ("123e-1", 12),
            ("-123e-3", 0),
            ("123e99", 0),
        ] {
            let decoded =
                decode_noise(&format!(r#"{{"firstOctave":{token},"amplitudes":[1.0]}}"#)).unwrap();
            assert_eq!(decoded.first_octave, expected, "{token}");
        }
        // 1.21.5 has no amplitude length, finiteness or zero bounds.
        let empty = decode_noise(r#"{"firstOctave":-7,"amplitudes":[]}"#).unwrap();
        assert!(empty.amplitudes.is_empty());
        let infinite = decode_noise(r#"{"firstOctave":-7,"amplitudes":[1e999,-1e999]}"#).unwrap();
        assert_eq!(infinite.amplitudes, vec![f64::INFINITY, f64::NEG_INFINITY]);
        let huge = format!(
            r#"{{"firstOctave":-7,"amplitudes":[{}]}}"#,
            vec!["0.0"; 4097].join(",")
        );
        assert_eq!(decode_noise(&huge).unwrap().amplitudes.len(), 4097);
        // Duplicate keys keep the last value; unknown keys are ignored.
        let duplicate = decode_noise(
            r#"{"firstOctave":-7,"firstOctave":-8,"amplitudes":[1.0],"amplitudes":[2.0,3.0]}"#,
        )
        .unwrap();
        assert_eq!(duplicate.first_octave, -8);
        assert_eq!(duplicate.amplitudes, vec![2.0, 3.0]);
        let mixed = decode_noise(
            r#"{"firstOctave":-7,"amplitudes":[1.0],"base_octave":-3,"octave_count":9,"amplitude_modifiers":[0.5],"unknown":{}}"#,
        )
        .unwrap();
        assert_eq!(mixed.first_octave, -7);
        assert_eq!(mixed.amplitudes, vec![1.0]);
        for bad in [
            r#"{"firstOctave":null,"amplitudes":[1.0]}"#,
            r#"{"firstOctave":true,"amplitudes":[1.0]}"#,
            r#"{"firstOctave":-7,"amplitudes":null}"#,
            r#"{"firstOctave":-7,"amplitudes":[null]}"#,
            r#"{"firstOctave":-7,"amplitudes":[true]}"#,
            r#"{"firstOctave":-7,"amplitudes":"x"}"#,
            r#"{"firstOctave":-7,"amplitudes":{}}"#,
            r#"{"amplitudes":[1.0]}"#,
            r#"{"firstOctave":-7}"#,
        ] {
            assert!(decode_noise(bad).is_err(), "{bad}");
        }
    }
}
