//! 1.21.5's world generation data in the forms Horizon's generator reads.
//!
//! Most registries are 1.21.5's native server data written unchanged: noises (`firstOctave`/
//! `amplitudes`), density functions (native field names and inline `interpolated` markers),
//! noise settings (inline `surface_rule`, `aquifers_enabled`, `ore_veins_enabled` and native
//! `spawn_target` points) and biomes/features. 1.21.5 has no material rule or material condition
//! registry: those bundles are written empty and the runtime adapts each settings' inline surface
//! rule. Configured carvers are rewritten to the prepared form the generator decodes (its
//! 1.21.5 hard-coded cave constants written into 26.3's carver shape, plus the 1.21.5
//! `replaceable` set and `cave_air` flag), and features/placed features keep their existing
//! translation.

mod features;

use crate::pyjson::{self, Value};

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// Rewrites the bundles (name, `{id: json text}`) in place: configured carvers to the
/// prepared form and configured/placed features to the generator's form. Noises, densities,
/// settings and the other registries stay 1.21.5's native JSON.
pub fn translate(bundles: &mut [(&str, Value)]) -> Result<(), String> {
    let mut lakes = std::collections::BTreeSet::new();
    for (id, text) in bundle(bundles, "features")
        .and_then(Value::as_object)
        .unwrap_or_default()
    {
        let feature = text.as_str().map(pyjson::loads).transpose()?;
        if feature.as_ref().is_some_and(features::is_lake) {
            lakes.insert(id.clone());
        }
    }
    for (name, resources) in bundles.iter_mut() {
        let Value::Object(entries) = resources else {
            continue;
        };
        for (id, text) in entries.iter_mut() {
            let Value::Str(json) = text else {
                continue;
            };
            let mut value = pyjson::loads(json).map_err(|e| format!("{name} {id}: {e}"))?;
            match *name {
                "carvers" => carver(&mut value).map_err(|e| format!("{name} {id}: {e}"))?,
                "features" => features::configured(&mut value),
                "placed_features" => features::placed(&mut value, &lakes),
                _ => {}
            }
            *json = pyjson::dumps(&value, &pyjson::COMPACT);
        }
    }
    Ok(())
}

/// Rewrites a native 1.21.5 `configured_carver` (`{type, config}`) to the prepared carver the
/// generator's `CarverCatalog` reads. 26.3's carver data spells out 1.21.5's hard-coded cave
/// bounds/thickness constants and draws (`CaveWorldCarver.getCaveBound`, `getThickness`,
/// `getYScale`, `getThickness`'s tenth-room bias); the native config carries the remaining
/// fields and `replaceable` blocks. Nether caves become caves with `cave_air` set (1.21.5's
/// `NetherWorldCarver` fills cave air, and its `getCaveBound`/`getThickness`/`getYScale`
/// overrides are the constants below). Canyons only move `yScale` into `shape.y_scale`.
fn carver(value: &mut Value) -> Result<(), String> {
    let fields = value
        .as_object()
        .ok_or_else(|| "carver is not an object".to_string())?;
    let kind = fields
        .iter()
        .find(|(k, _)| k == "type")
        .and_then(|(_, v)| v.as_str())
        .ok_or_else(|| "carver has no type".to_string())?
        .to_owned();
    let config = fields
        .iter()
        .find(|(k, _)| k == "config")
        .and_then(|(_, v)| v.as_object())
        .ok_or_else(|| "carver has no config".to_string())?;
    let field = |name: &str| -> Result<Value, String> {
        config
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| format!("1.21.5 carver {kind} has no {name}"))
    };
    let replaceable = field("replaceable")?;
    let converted = match kind.as_str() {
        "minecraft:cave" | "minecraft:nether_cave" => {
            let nether = kind == "minecraft:nether_cave";
            // CaveWorldCarver.getCaveBound() = 15; NetherWorldCarver's = 10.
            let max_count = if nether { "9" } else { "14" };
            let count = object(vec![
                ("type", Value::str("minecraft:very_biased_to_bottom")),
                ("max_inclusive", Value::Int(max_count.into())),
                ("min_inclusive", Value::Int("0".into())),
            ]);
            // CaveWorldCarver.getThickness draws [0,3] plateau 1; NetherWorldCarver's
            // doubles that to [0,6] plateau 2.
            let thickness = if nether {
                object(vec![
                    ("type", Value::str("minecraft:trapezoid")),
                    ("max", Value::Float(6.0)),
                    ("min", Value::Float(0.0)),
                    ("plateau", Value::Float(2.0)),
                ])
            } else {
                object(vec![
                    ("type", Value::str("minecraft:trapezoid")),
                    ("max", Value::Float(3.0)),
                    ("min", Value::Float(0.0)),
                    ("plateau", Value::Float(1.0)),
                ])
            };
            let mut fields = vec![
                ("type", Value::str("minecraft:cave")),
                ("count", count),
                ("floor_level", field("floor_level")?),
                (
                    "horizontal_radius_multiplier",
                    field("horizontal_radius_multiplier")?,
                ),
                ("probability", field("probability")?),
                // 1.21.5's `yScale` scales only the room radius, not tunnels.
                ("room_vertical_radius_multiplier", field("yScale")?),
            ];
            if nether {
                // NetherWorldCarver.getYScale() = 5.0.
                fields.push((
                    "start_vertical_radius_multiplier",
                    Value::Float(5.0),
                ));
            }
            fields.push(("thickness", thickness));
            fields.push((
                "vertical_radius_multiplier",
                field("vertical_radius_multiplier")?,
            ));
            if !nether {
                // CaveWorldCarver.getThickness: 1/10 of tunnels get the extra bias.
                fields.push(("weird_thickness_bias", Value::Bool(true)));
            }
            fields.push(("y", field("y")?));
            fields.push(("replaceable", replaceable));
            if nether {
                fields.push(("cave_air", Value::Bool(true)));
            }
            object(fields)
        }
        "minecraft:canyon" => {
            let Value::Object(mut shape) = field("shape")? else {
                return Err("1.21.5 canyon shape is not an object".into());
            };
            shape.push(("y_scale".into(), field("yScale")?));
            object(vec![
                ("type", Value::str("minecraft:canyon")),
                ("probability", field("probability")?),
                ("shape", Value::Object(shape)),
                ("vertical_rotation", field("vertical_rotation")?),
                ("y", field("y")?),
                ("replaceable", replaceable),
            ])
        }
        other => return Err(format!("unknown 1.21.5 carver type {other}")),
    };
    *value = converted;
    Ok(())
}

fn bundle<'a>(bundles: &'a [(&str, Value)], name: &str) -> Option<&'a Value> {
    bundles.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(text: &str) -> Value {
        pyjson::loads(text).unwrap()
    }

    #[test]
    fn native_carvers_are_rewritten_to_the_prepared_form() {
        let mut cave = json(
            r##"{
                "type":"minecraft:cave",
                "config":{
                    "debug_settings":{"barrier_state":{"Name":"minecraft:glass"}},
                    "floor_level":{"type":"minecraft:uniform","max_exclusive":-0.4,"min_inclusive":-1.0},
                    "horizontal_radius_multiplier":{"type":"minecraft:uniform","max_exclusive":1.4,"min_inclusive":0.7},
                    "lava_level":{"above_bottom":8},
                    "probability":0.15,
                    "replaceable":"#minecraft:overworld_carver_replaceables",
                    "vertical_radius_multiplier":{"type":"minecraft:uniform","max_exclusive":1.3,"min_inclusive":0.8},
                    "y":{"type":"minecraft:uniform","max_inclusive":{"absolute":180},"min_inclusive":{"above_bottom":8}},
                    "yScale":{"type":"minecraft:uniform","max_exclusive":0.9,"min_inclusive":0.1}
                }
            }"##,
        );
        carver(&mut cave).unwrap();
        assert_eq!(cave.get("type").and_then(Value::as_str), Some("minecraft:cave"));
        assert_eq!(
            cave.get("count").and_then(|v| v.get("max_inclusive")).and_then(Value::as_i64),
            Some(14)
        );
        assert_eq!(
            cave.get("count").and_then(|v| v.get("min_inclusive")).and_then(Value::as_i64),
            Some(0)
        );
        assert_eq!(
            cave.get("room_vertical_radius_multiplier")
                .and_then(|v| v.get("min_inclusive")),
            Some(&Value::Float(0.1))
        );
        assert_eq!(
            cave.get("thickness").and_then(|v| v.get("max")),
            Some(&Value::Float(3.0))
        );
        assert_eq!(cave.get("weird_thickness_bias"), Some(&Value::Bool(true)));
        assert_eq!(
            cave.get("replaceable").and_then(Value::as_str),
            Some("#minecraft:overworld_carver_replaceables")
        );
        assert!(cave.get("yScale").is_none());
        assert!(cave.get("debug_settings").is_none());
        assert!(cave.get("lava_level").is_none());
        assert_eq!(cave.get("type").and_then(Value::as_str), Some("minecraft:cave"));

        let mut nether = json(
            r##"{
                "type":"minecraft:nether_cave",
                "config":{
                    "floor_level":-0.7,
                    "horizontal_radius_multiplier":1.0,
                    "lava_level":{"above_bottom":10},
                    "probability":0.2,
                    "replaceable":"#minecraft:nether_carver_replaceables",
                    "vertical_radius_multiplier":1.0,
                    "y":{"type":"minecraft:uniform","max_inclusive":{"below_top":1},"min_inclusive":{"absolute":0}},
                    "yScale":0.5
                }
            }"##,
        );
        carver(&mut nether).unwrap();
        assert_eq!(nether.get("type").and_then(Value::as_str), Some("minecraft:cave"));
        assert_eq!(
            nether.get("count").and_then(|v| v.get("max_inclusive")).and_then(Value::as_i64),
            Some(9)
        );
        assert_eq!(
            nether.get("room_vertical_radius_multiplier"),
            Some(&Value::Float(0.5))
        );
        assert_eq!(
            nether.get("start_vertical_radius_multiplier"),
            Some(&Value::Float(5.0))
        );
        assert_eq!(
            nether.get("thickness").and_then(|v| v.get("max")),
            Some(&Value::Float(6.0))
        );
        assert_eq!(
            nether.get("thickness").and_then(|v| v.get("plateau")),
            Some(&Value::Float(2.0))
        );
        assert!(nether.get("weird_thickness_bias").is_none());
        assert_eq!(nether.get("cave_air"), Some(&Value::Bool(true)));
        assert_eq!(
            nether.get("replaceable").and_then(Value::as_str),
            Some("#minecraft:nether_carver_replaceables")
        );

        let mut canyon = json(
            r##"{
                "type":"minecraft:canyon",
                "config":{
                    "debug_settings":{"barrier_state":{"Name":"minecraft:glass"}},
                    "lava_level":{"above_bottom":8},
                    "probability":0.01,
                    "replaceable":"#minecraft:overworld_carver_replaceables",
                    "shape":{
                        "distance_factor":{"type":"minecraft:uniform","max_exclusive":1.0,"min_inclusive":0.75},
                        "horizontal_radius_factor":{"type":"minecraft:uniform","max_exclusive":1.0,"min_inclusive":0.75},
                        "thickness":{"type":"minecraft:trapezoid","max":6.0,"min":0.0,"plateau":2.0},
                        "vertical_radius_center_factor":0.0,
                        "vertical_radius_default_factor":1.0,
                        "width_smoothness":3
                    },
                    "vertical_rotation":{"type":"minecraft:uniform","max_exclusive":0.125,"min_inclusive":-0.125},
                    "y":{"type":"minecraft:uniform","max_inclusive":{"absolute":67},"min_inclusive":{"absolute":10}},
                    "yScale":3.0
                }
            }"##,
        );
        carver(&mut canyon).unwrap();
        assert_eq!(canyon.get("type").and_then(Value::as_str), Some("minecraft:canyon"));
        assert_eq!(
            canyon.get("shape").and_then(|v| v.get("y_scale")),
            Some(&Value::Float(3.0))
        );
        assert_eq!(
            canyon.get("shape").and_then(|v| v.get("width_smoothness")).and_then(Value::as_i64),
            Some(3)
        );
        assert!(canyon.get("yScale").is_none());
        assert!(canyon.get("lava_level").is_none());
        assert_eq!(
            canyon.get("replaceable").and_then(Value::as_str),
            Some("#minecraft:overworld_carver_replaceables")
        );
    }

    #[test]
    fn carvers_without_config_or_replaceable_are_rejected() {
        let mut missing_config = json(r#"{"type":"minecraft:cave"}"#);
        assert!(carver(&mut missing_config).is_err());
        let mut missing_replaceable = json(
            r#"{"type":"minecraft:cave","config":{"floor_level":-1.0,"horizontal_radius_multiplier":1.0,"probability":0.1,"vertical_radius_multiplier":1.0,"y":0,"yScale":0.5}}"#,
        );
        assert!(carver(&mut missing_replaceable).is_err());
        let mut unknown = json(r#"{"type":"minecraft:other","config":{}}"#);
        assert!(carver(&mut unknown).is_err());
    }

    #[test]
    fn translate_converts_carvers_and_leaves_native_terrain_data_unchanged() {
        let settings = r#"{"aquifers_enabled":true,"noise_router":{"vein_toggle":0.0},"ore_veins_enabled":true,"surface_rule":{"type":"minecraft:block","result_state":{"Name":"minecraft:stone"}}}"#;
        let noise = r#"{"firstOctave":-3,"amplitudes":[1.0]}"#;
        let density = r#"{"type":"minecraft:interpolated","argument":{"type":"minecraft:y_clamped_gradient","from_y":-64,"to_y":320,"from_value":-1.0,"to_value":1.0}}"#;
        let mut bundles = vec![
            (
                "carvers",
                object(vec![(
                    "minecraft:cave",
                    Value::str(
                        r##"{"type":"minecraft:cave","config":{"floor_level":-1.0,"horizontal_radius_multiplier":1.0,"probability":0.1,"replaceable":"#minecraft:overworld_carver_replaceables","vertical_radius_multiplier":1.0,"y":0,"yScale":0.5}}"##,
                    ),
                )]),
            ),
            ("settings", object(vec![("minecraft:overworld", Value::str(settings))])),
            ("noises", object(vec![("minecraft:test", Value::str(noise))])),
            ("densities", object(vec![("minecraft:test", Value::str(density))])),
            ("rules", Value::Object(Vec::new())),
            ("conditions", Value::Object(Vec::new())),
        ];
        translate(&mut bundles).unwrap();
        let carvers = bundle(&bundles, "carvers").unwrap();
        let cave = pyjson::loads(carvers.get("minecraft:cave").unwrap().as_str().unwrap()).unwrap();
        assert_eq!(cave.get("type").and_then(Value::as_str), Some("minecraft:cave"));
        assert!(cave.get("weird_thickness_bias").is_some());
        assert_eq!(
            cave.get("replaceable").and_then(Value::as_str),
            Some("#minecraft:overworld_carver_replaceables")
        );
        for (name, expected) in [
            ("settings", settings),
            ("noises", noise),
            ("densities", density),
        ] {
            let entries = bundle(&bundles, name).unwrap().as_object().unwrap();
            let value = pyjson::loads(entries[0].1.as_str().unwrap()).unwrap();
            assert_eq!(value, json(expected), "{name}");
        }
        assert_eq!(bundle(&bundles, "rules").unwrap().as_object().unwrap().len(), 0);
        assert_eq!(
            bundle(&bundles, "conditions").unwrap().as_object().unwrap().len(),
            0
        );
    }
}
