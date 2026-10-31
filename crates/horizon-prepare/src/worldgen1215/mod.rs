//! 1.21.5's world generation data in the forms Horizon's generator reads (26.3's), see
//! docs/port-1.21.5-worldgen.md.
//!
//! The terrain registries (noises, density functions, noise settings, material rules and
//! conditions, carvers) are 26.3's own: 26.x rewrote them as data (the aquifer exclusion, ore veins,
//! end islands and cave shapes were 1.21.5 code) and its terrain is 1.21.5's. They are filtered to 1.21.5's
//! biomes. Everything else is 1.21.5's data with 26.3's field names and value forms, where
//! the two mean the same.

mod features;

use crate::pyjson::{self, Value};
use std::collections::BTreeSet;
use std::path::Path;

/// The version whose server jar provides the terrain registries.
pub const REFERENCE_VERSION: &str = "26.3";
/// The sha1 of its `server-game.jar` (the game inside the server bundle).
const REFERENCE_SHA1: &str = "cc3964451a3b32a0488110d5e3e6ad8d75fe6a66";

/// The bundles taken from the reference jar.
/// Carvers too: 26.x wrote 1.21.5's hard-coded carving (cave counts, thickness, room shapes)
/// as their parameters.
pub const TERRAIN: [&str; 6] = [
    "noises",
    "densities",
    "rules",
    "conditions",
    "settings",
    "carvers",
];

pub fn open_reference(path: &Path) -> Result<zip::ZipArchive<std::fs::File>, String> {
    let missing = || {
        format!(
            "{} is missing: 1.21.5's terrain is prepared from Minecraft {REFERENCE_VERSION}'s \
             server (its server-game.jar, sha1 {REFERENCE_SHA1}); copy it there",
            path.display()
        )
    };
    if !path.is_file() {
        return Err(missing());
    }
    if crate::digest(path, "sha1")? != REFERENCE_SHA1 {
        return Err(missing());
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))
}

/// Rewrites the bundles (name, `{id: json text}`) in place. `carvers` are 1.21.5's configured
/// carvers (`{id: json text}`).
pub fn translate(
    bundles: &mut [(&str, Value)],
    facts: &Value,
    carvers: &Value,
) -> Result<(), String> {
    let biomes: BTreeSet<String> = bundle(bundles, "biomes")
        .and_then(Value::as_object)
        .map(|entries| entries.iter().map(|(id, _)| id.clone()).collect())
        .unwrap_or_default();
    let blocks: BTreeSet<String> = facts
        .get("defaults")
        .and_then(Value::as_object)
        .map(|entries| entries.iter().map(|(id, _)| id.clone()).collect())
        .unwrap_or_default();
    let known = Known { biomes, blocks };
    let mut lakes = BTreeSet::new();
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
                "rules" | "conditions" | "settings" => {
                    known.filter_biomes(&mut value);
                    known.filter_blocks(&mut value);
                }
                "carvers" => carver(&mut value, id, carvers)?,
                "features" => features::configured(&mut value),
                "placed_features" => features::placed(&mut value, &lakes),
                _ => {}
            }
            *json = pyjson::dumps(&value, &pyjson::COMPACT);
        }
    }
    Ok(())
}

/// 26.x carves every block but `#uncarvable` and fills with what the aquifer gives; 1.21.5's
/// carvers replace only their `replaceable` blocks, and its NetherWorldCarver fills with cave air
/// (lava below its lava level, which the nether's aquifer gives too). Both go on 26.3's carver.
fn carver(value: &mut Value, id: &str, carvers: &Value) -> Result<(), String> {
    let old = carvers
        .get(id)
        .and_then(Value::as_str)
        .map(pyjson::loads)
        .transpose()?
        .ok_or_else(|| format!("carver {id} is not one of 1.21.5's"))?;
    let replaceable = old
        .get("config")
        .and_then(|c| c.get("replaceable"))
        .cloned()
        .ok_or_else(|| format!("1.21.5's carver {id} has no replaceable blocks"))?;
    value.insert("replaceable", replaceable);
    if old.get("type").and_then(Value::as_str) == Some("minecraft:nether_cave") {
        value.insert("cave_air", Value::Bool(true));
    }
    Ok(())
}

fn bundle<'a>(bundles: &'a [(&str, Value)], name: &str) -> Option<&'a Value> {
    bundles.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
}

struct Known {
    biomes: BTreeSet<String>,
    blocks: BTreeSet<String>,
}

impl Known {
    /// Material conditions on 26.x's own biomes: those biomes go from `biome_is` (a biome that
    /// never generates matches nothing, so the rule means the same).
    fn filter_biomes(&self, value: &mut Value) {
        match value {
            Value::Object(fields) => {
                let is_biome = fields
                    .iter()
                    .any(|(k, v)| k == "type" && v.as_str() == Some("minecraft:biome"));
                for (key, field) in fields.iter_mut() {
                    match field {
                        Value::Array(ids) if is_biome && key == "biome_is" => {
                            ids.retain(|id| id.as_str().is_none_or(|id| self.biomes.contains(id)))
                        }
                        // One biome (not a `#tag`) that 1.21.5 lacks: none.
                        Value::Str(id)
                            if is_biome
                                && key == "biome_is"
                                && !id.starts_with('#')
                                && !self.biomes.contains(id.as_str()) =>
                        {
                            *field = Value::Array(Vec::new())
                        }
                        _ => self.filter_biomes(field),
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.filter_biomes(v)),
            _ => {}
        }
    }
}

impl Known {
    /// Material rules placing 26.x's own blocks (sulfur cave bands: cinnabar, sulfur) run only
    /// in 26.x's biomes, filtered above: their blocks become air so the rules still decode.
    fn filter_blocks(&self, value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for (key, field) in fields.iter_mut() {
                    if key == "result_state" {
                        let id = match &*field {
                            Value::Str(id) => Some(id.clone()),
                            other => other.get("id").and_then(Value::as_str).map(str::to_owned),
                        };
                        if id.is_some_and(|id| !self.blocks.contains(&id)) {
                            *field = Value::str("minecraft:air");
                        }
                    } else {
                        self.filter_blocks(field);
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.filter_blocks(v)),
            _ => {}
        }
    }
}
