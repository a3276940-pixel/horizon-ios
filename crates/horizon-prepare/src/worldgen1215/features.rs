//! 1.21.5's configured and placed features in the forms Horizon's generator reads (26.3's).
//!
//! The codec forms map one to one: a configured feature's `config` object, block states
//! `{Name, Properties}`, the `*_state_provider` types and the `random_offset` placement. Feature
//! types 26.x rewrote as more general ones are written as those where 26.3's code computes what
//! 1.21.5's did (forest rocks, ice spikes, dripstone), with 1.21.5's hard-coded checks as
//! predicates. Types whose 26.x form draws other random numbers (`random_patch`, `seagrass`,
//! `kelp`, coral, ...) keep their 1.21.5 type: Horizon has their 1.21.5 code.

use crate::pyjson::Value;
use std::collections::BTreeSet;

/// Rewrites one configured feature (or a reference to one).
pub fn configured(feature: &mut Value) {
    codec(feature);
}

/// Rewrites one placed feature. `lakes` are the configured lake features.
pub fn placed(feature: &mut Value, lakes: &BTreeSet<String>) {
    codec(feature);
    // 1.21.5's lake fills the 16×8×16 box above-forward of its origin (`origin.below(4)`), 26.3's
    // one centred on it (`origin.offset(-8, -4, -8)`): the lake runs 8 blocks further along.
    // A constant offset draws no random number, and it goes last so the filters still test the
    // placement's own position.
    let is_lake = feature
        .get("feature")
        .and_then(Value::as_str)
        .is_some_and(|id| lakes.contains(id));
    if let (true, Some(Value::Array(placement))) = (is_lake, field_mut(feature, "placement")) {
        placement.push(object(vec![
            ("type", Value::str("minecraft:offset")),
            ("x", int(8)),
            ("y", int(0)),
            ("z", int(8)),
        ]));
    }
}

/// Whether a configured feature (as the bundle's JSON) is a lake.
pub fn is_lake(feature: &Value) -> bool {
    feature.get("type").and_then(Value::as_str) == Some("minecraft:lake")
}

fn codec(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(codec),
        Value::Object(fields) => {
            for (_, field) in fields.iter_mut() {
                codec(field);
            }
            if let Some(state) = block_state(value) {
                *value = state;
                return;
            }
            if let Some(noise) = noise_parameters(value) {
                *value = noise;
                return;
            }
            if let Some(config) = configuration(value) {
                *value = config;
                feature_type(value);
                return;
            }
            rename(value);
        }
        _ => {}
    }
}

/// `{Name, Properties}` as 26.3's `{id, properties}`. (26.3 also reads a block state as `"id"`, but
/// where a state provider goes that names a provider of its registry.)
fn block_state(value: &Value) -> Option<Value> {
    let fields = value.as_object()?;
    if !fields.iter().all(|(k, _)| k == "Name" || k == "Properties") {
        return None;
    }
    let name = value.get("Name")?.as_str()?;
    match value.get("Properties") {
        Some(Value::Object(properties)) if !properties.is_empty() => Some(object(vec![
            ("id", Value::str(name)),
            ("properties", Value::Object(properties.clone())),
        ])),
        _ => Some(object(vec![("id", Value::str(name))])),
    }
}

/// NormalNoise.NoiseParameters `{firstOctave, amplitudes}` (noise state providers): 26.3's
/// `NormalNoise.createParity`, which is 1.21.5's `NormalNoise.create`, is the legacy
/// normalization over the same octaves.
fn noise_parameters(value: &Value) -> Option<Value> {
    let fields = value.as_object()?;
    if fields.len() != 2 {
        return None;
    }
    let first = value.get("firstOctave")?.clone();
    let amplitudes = value.get("amplitudes")?.as_array()?;
    Some(object(vec![
        ("base_octave", first),
        ("octave_count", int(amplitudes.len() as i64)),
        ("amplitude_modifiers", Value::Array(amplitudes.to_vec())),
        ("normalize", Value::str("legacy")),
    ]))
}

/// `{type, config: {..}}` as 26.3's `{type, ..}`.
fn configuration(value: &Value) -> Option<Value> {
    let fields = value.as_object()?;
    if fields.len() != 2 {
        return None;
    }
    let kind = value.get("type")?.as_str()?;
    let Some(Value::Object(config)) = value.get("config") else {
        return None;
    };
    let mut fields = vec![("type".to_owned(), Value::str(kind))];
    fields.extend(config.iter().cloned());
    Some(Value::Object(fields))
}

/// State providers and placement modifiers 26.x renamed.
fn rename(value: &mut Value) {
    let Some(kind) = value.get("type").and_then(Value::as_str) else {
        return;
    };
    let renamed = match kind {
        "minecraft:simple_state_provider" => {
            if let Some(state) = value.get("state") {
                *value = state.clone();
            }
            return;
        }
        "minecraft:weighted_state_provider" => "minecraft:weighted",
        "minecraft:noise_provider" => "minecraft:noise",
        "minecraft:noise_threshold_provider" => "minecraft:noise_threshold",
        "minecraft:dual_noise_provider" => "minecraft:dual_noise",
        "minecraft:randomized_int_state_provider" => "minecraft:randomized_int",
        "minecraft:rotated_block_provider" => "minecraft:rotated",
        // RandomOffsetPlacement samples x, y, z in that order, x and z from one provider:
        // OffsetPlacement.of(xzSpread, ySpread).
        "minecraft:random_offset" => {
            let xz = value.get("xz_spread").cloned().unwrap_or(int(0));
            let y = value.get("y_spread").cloned().unwrap_or(int(0));
            *value = object(vec![
                ("type", Value::str("minecraft:offset")),
                ("x", xz.clone()),
                ("y", y),
                ("z", xz),
            ]);
            return;
        }
        // AlterGroundDecorator places its provider's state only on the dirt tag
        // (Feature.isGrassOrDirt); 26.x leaves that test to the provider.
        "minecraft:alter_ground" => {
            if let Some(provider) = take(value, "provider") {
                let rule = object(vec![
                    ("type", Value::str("minecraft:rule_based")),
                    (
                        "rules",
                        Value::Array(vec![object(vec![
                            ("if_true", tag("minecraft:dirt")),
                            ("then", provider),
                        ])]),
                    ),
                ]);
                value.insert("provider", rule);
            }
            return;
        }
        _ => return,
    };
    value.insert("type", Value::str(renamed));
}

/// Configured feature types whose 26.3 form has other fields.
fn feature_type(feature: &mut Value) {
    let Some(kind) = feature.get("type").and_then(Value::as_str) else {
        return;
    };
    match kind {
        // TrunkPlacer.setDirtAt: `forceDirt || !isDirt(pos)` places the dirt provider, where
        // isDirt is the dirt tag but not grass or mycelium.
        "minecraft:tree" => {
            let dirt = take(feature, "dirt_provider").unwrap_or(Value::str("minecraft:dirt"));
            let force = matches!(take(feature, "force_dirt"), Some(Value::Bool(true)));
            let below = if force {
                dirt
            } else {
                let kept = all_of(vec![
                    tag("minecraft:dirt"),
                    not(blocks(&["minecraft:grass_block", "minecraft:mycelium"])),
                ]);
                object(vec![
                    ("type", Value::str("minecraft:rule_based")),
                    (
                        "rules",
                        Value::Array(vec![object(vec![("if_true", not(kept)), ("then", dirt)])]),
                    ),
                ])
            };
            feature.insert("below_trunk_provider", below);
        }
        // LakeFeature: no placement check, `!is(FEATURES_CANNOT_REPLACE)` and
        // `!is(LAVA_POOL_STONE_CANNOT_REPLACE)`.
        "minecraft:lake" => {
            feature.insert(
                "can_place_feature",
                object(vec![("type", Value::str("minecraft:true"))]),
            );
            feature.insert(
                "can_replace_with_air_or_fluid",
                not(tag("minecraft:features_cannot_replace")),
            );
            feature.insert(
                "can_replace_with_barrier",
                not(tag("minecraft:lava_pool_stone_cannot_replace")),
            );
        }
        // AbstractHugeMushroomFeature.isValidPosition: `isDirt(below) || is(MUSHROOM_GROW_BLOCK)`.
        "minecraft:huge_red_mushroom" | "minecraft:huge_brown_mushroom" => {
            feature.insert(
                "can_place_on",
                any_of(vec![
                    tag("minecraft:dirt"),
                    tag("minecraft:mushroom_grow_block"),
                ]),
            );
        }
        // BlockBlobFeature (forest_rock): down to the first dirt or stone below.
        "minecraft:forest_rock" => {
            feature.insert("type", Value::str("minecraft:block_blob"));
            feature.insert(
                "can_place_on",
                any_of(vec![
                    tag("minecraft:dirt"),
                    tag("minecraft:base_stone_overworld"),
                ]),
            );
        }
        // IceSpikeFeature: on snow blocks, packed ice over air, dirt, snow blocks and ice.
        "minecraft:ice_spike" => {
            feature.insert("type", Value::str("minecraft:spike"));
            feature.insert("state", Value::str("minecraft:packed_ice"));
            feature.insert("can_place_on", blocks(&["minecraft:snow_block"]));
            feature.insert(
                "can_replace",
                any_of(vec![
                    tag("minecraft:dirt"),
                    blocks(&["minecraft:snow_block", "minecraft:ice"]),
                ]),
            );
        }
        // DripstoneClusterFeature is SpeleothemClusterFeature with DripstoneUtils' blocks.
        "minecraft:dripstone_cluster" => {
            feature.insert("type", Value::str("minecraft:speleothem_cluster"));
            dripstone_blocks(feature);
            rename_field(
                feature,
                "chance_of_dripstone_column_at_max_distance_from_center",
                "chance_of_speleothem_at_max_distance_from_center",
            );
            rename_field(
                feature,
                "max_distance_from_edge_affecting_chance_of_dripstone_column",
                "max_distance_from_edge_affecting_chance_of_speleothem",
            );
            rename_field(
                feature,
                "dripstone_block_layer_thickness",
                "speleothem_block_layer_thickness",
            );
        }
        // PointedDripstoneFeature is SpeleothemFeature with DripstoneUtils' blocks.
        "minecraft:pointed_dripstone" => {
            feature.insert("type", Value::str("minecraft:speleothem"));
            dripstone_blocks(feature);
            rename_field(
                feature,
                "chance_of_taller_dripstone",
                "chance_of_taller_generation",
            );
        }
        "minecraft:large_dripstone" => {
            feature.insert(
                "replaceable_blocks",
                Value::str("#minecraft:dripstone_replaceable_blocks"),
            );
        }
        // RootSystemFeature had no level test.
        "minecraft:root_system" => {
            feature.insert("level_test_distance", int(0));
            feature.insert("max_level_deviation", int(0));
        }
        // DiskConfiguration's provider is a RuleBasedBlockStateProvider itself, not a typed one.
        "minecraft:disk" => {
            if let Some(provider @ Value::Object(_)) = field_mut(feature, "state_provider") {
                if provider.get("type").is_none() {
                    provider.insert("type", Value::str("minecraft:rule_based"));
                }
            }
        }
        _ => {}
    }
}

/// DripstoneUtils: dripstone blocks, pointed dripstone, `dripstone_replaceable_blocks`.
fn dripstone_blocks(feature: &mut Value) {
    feature.insert("base_block", Value::str("minecraft:dripstone_block"));
    feature.insert("pointed_block", Value::str("minecraft:pointed_dripstone"));
    feature.insert(
        "replaceable_blocks",
        Value::str("#minecraft:dripstone_replaceable_blocks"),
    );
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn int(n: i64) -> Value {
    Value::Int(n.to_string())
}

fn tag(name: &str) -> Value {
    object(vec![
        ("type", Value::str("minecraft:matching_block_tag")),
        ("tag", Value::str(name)),
    ])
}

fn blocks(names: &[&str]) -> Value {
    let names = names.iter().map(|n| Value::str(*n)).collect();
    object(vec![
        ("type", Value::str("minecraft:matching_blocks")),
        ("blocks", Value::Array(names)),
    ])
}

fn not(predicate: Value) -> Value {
    object(vec![
        ("type", Value::str("minecraft:not")),
        ("predicate", predicate),
    ])
}

fn any_of(predicates: Vec<Value>) -> Value {
    object(vec![
        ("type", Value::str("minecraft:any_of")),
        ("predicates", Value::Array(predicates)),
    ])
}

fn all_of(predicates: Vec<Value>) -> Value {
    object(vec![
        ("type", Value::str("minecraft:all_of")),
        ("predicates", Value::Array(predicates)),
    ])
}

fn field_mut<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match value {
        Value::Object(fields) => fields.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn take(value: &mut Value, key: &str) -> Option<Value> {
    let Value::Object(fields) = value else {
        return None;
    };
    let index = fields.iter().position(|(k, _)| k == key)?;
    Some(fields.remove(index).1)
}

fn rename_field(value: &mut Value, from: &str, to: &str) {
    if let Some(Value::Object(fields)) = Some(value) {
        if let Some(field) = fields.iter_mut().find(|(k, _)| k == from) {
            field.0 = to.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyjson::{dumps, loads, COMPACT};

    fn run(json: &str) -> String {
        let mut value = loads(json).unwrap();
        configured(&mut value);
        dumps(&value, &COMPACT)
    }

    #[test]
    fn config_states_and_providers_take_26_3_forms() {
        assert_eq!(
            run(
                r#"{"type":"minecraft:simple_block","config":{"to_place":{"type":"minecraft:weighted_state_provider","entries":[{"data":{"Name":"minecraft:poppy"},"weight":2},{"data":{"Name":"minecraft:oak_log","Properties":{"axis":"y"}},"weight":1}]}}}"#
            ),
            r#"{"type":"minecraft:simple_block","to_place":{"type":"minecraft:weighted","entries":[{"data":{"id":"minecraft:poppy"},"weight":2},{"data":{"id":"minecraft:oak_log","properties":{"axis":"y"}},"weight":1}]}}"#
        );
        assert_eq!(
            run(
                r#"{"type":"minecraft:block_pile","config":{"state_provider":{"type":"minecraft:simple_state_provider","state":{"Name":"minecraft:hay_block","Properties":{"axis":"y"}}}}}"#
            ),
            r#"{"type":"minecraft:block_pile","state_provider":{"id":"minecraft:hay_block","properties":{"axis":"y"}}}"#
        );
    }

    #[test]
    fn random_offset_is_offset_with_one_horizontal_provider() {
        let mut value = loads(r#"{"feature":"minecraft:x","placement":[{"type":"minecraft:random_offset","xz_spread":{"type":"minecraft:uniform","max_inclusive":1,"min_inclusive":-1},"y_spread":0}]}"#).unwrap();
        placed(&mut value, &BTreeSet::new());
        assert_eq!(
            dumps(&value, &COMPACT),
            r#"{"feature":"minecraft:x","placement":[{"type":"minecraft:offset","x":{"type":"minecraft:uniform","max_inclusive":1,"min_inclusive":-1},"y":0,"z":{"type":"minecraft:uniform","max_inclusive":1,"min_inclusive":-1}}]}"#
        );
    }

    #[test]
    fn tree_dirt_becomes_the_below_trunk_provider() {
        let out = run(
            r#"{"type":"minecraft:tree","config":{"dirt_provider":{"type":"minecraft:simple_state_provider","state":{"Name":"minecraft:dirt"}},"force_dirt":false,"ignore_vines":true}}"#,
        );
        assert!(
            !out.contains("dirt_provider") && !out.contains("force_dirt"),
            "{out}"
        );
        assert!(
            out.contains(r#""below_trunk_provider":{"type":"minecraft:rule_based""#),
            "{out}"
        );
        let forced = run(
            r#"{"type":"minecraft:tree","config":{"dirt_provider":{"type":"minecraft:simple_state_provider","state":{"Name":"minecraft:rooted_dirt"}},"force_dirt":true}}"#,
        );
        assert_eq!(
            forced,
            r#"{"type":"minecraft:tree","below_trunk_provider":{"id":"minecraft:rooted_dirt"}}"#
        );
    }

    #[test]
    fn lakes_run_eight_blocks_further() {
        let mut value =
            loads(r#"{"feature":"minecraft:lake_lava","placement":[{"type":"minecraft:biome"}]}"#)
                .unwrap();
        placed(
            &mut value,
            &BTreeSet::from(["minecraft:lake_lava".to_owned()]),
        );
        assert_eq!(
            dumps(&value, &COMPACT),
            r#"{"feature":"minecraft:lake_lava","placement":[{"type":"minecraft:biome"},{"type":"minecraft:offset","x":8,"y":0,"z":8}]}"#
        );
    }
}
