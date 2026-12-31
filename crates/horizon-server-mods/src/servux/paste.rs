//! C2S paste upload parsing for Servux 0.6.1's `servux:litematics`, `servux:entity_data`
//! and `servux:tweaks` channels.
//!
//! A paste upload arrives through the channel's splitter as `VarInt(transaction)` followed
//! by one network-NBT root compound; [`parse_upload`] reads the transaction id and requires
//! the rest of the buffer to be exactly one compound (no trailing bytes).
//!
//! Litematic paste requests ([`parse_litematic_paste`]) carry the litematic under a
//! `Schematic` or `Schematics` (plural, what Servux 0.6.1 sends) compound (or directly at the
//! root when the root has `Regions`), a `Task` that must be absent or `"LitematicaPaste"`
//! (case-insensitive), and optional placement fields on the outer compound or inside a
//! `Placement` compound: `Origin`/`Position`/`Pos`/`BlockPos`, `Rotation`, `Mirror` or
//! `MirrorX`/`MirrorZ`, and `ReplaceAir`/`ReplaceAirBlocks`, `ReplaceBehavior` or
//! `ReplaceMode`. For each field the outer compound is consulted before `Placement`, and the
//! listed key aliases are tried in order. `MirrorX` maps like the `"X"` alias (`LeftRight`)
//! and `MirrorZ` like `"Z"` (`FrontBack`). `ReplaceAir` (or `ReplaceAirBlocks`) overrides
//! `ReplaceBehavior`, which overrides `ReplaceMode`; without any of them the mode is
//! `ReplaceMode::WithNonAir`. `ReplaceAir` true is `ReplaceMode::All` and false is
//! `ReplaceMode::WithNonAir`; `ReplaceBehavior` maps `"REPLACE_ALL"`/`"ALL"` to `All`,
//! `"NONE"`/`"KEEP_EXISTING"` to `None` and `"WITH_NON_AIR"` to `WithNonAir`; `ReplaceMode`
//! maps `"all"`/`"none"`/`"with_non_air"` to the matching mode. `PasteLayerBehavior`
//! (`ALL`/`RENDERED_ONLY`, case-insensitive, default `ALL`) and
//! `RenderLayerRange` (a compound; a non-compound legacy value such as the string
//! `"everything"` is ignored) control render-layer filtering, and `SubRegions` overrides
//! each region's position, rotation, mirror, `Enabled` and `IgnoreEntities`. `Mirror` accepts the names `NONE`,
//! `LEFT_RIGHT`/`X`, `FRONT_BACK`/`Z` as well as BlockMirror's integer ordinals 0..=2;
//! `Rotation` accepts the names `NONE`, `CLOCKWISE_90`, `CLOCKWISE_180`, `CLOCKWISE_270`/
//! `COUNTERCLOCKWISE_90` as well as 0..=3 or 90/180/270 (BlockRotation's ordinals are
//! 0 none, 1 clockwise 90, 2 180, 3 counterclockwise 90). All strings are matched
//! case-insensitively.
//!
//! [`parse_placement_fields`] parses the same placement fields from a `SchematicPlacement`
//! compound (Servux's `PlacementData` in the litematic file-transfer tasks): `Origin` (an
//! `IntArray` in vanilla's form, also lists/compounds here), `Rotation` and `Mirror` as
//! integer ordinals or names, `Name`, the replace fields, `PasteLayerBehavior`,
//! `RenderLayerRange` and `SubRegions`.
//!
//! Entity and block-entity paste ([`parse_entity_paste`]) uses the task compound's `NBT`,
//! `nbt`, `Entity` or `entity` compound child as the target NBT when present; otherwise
//! the task compound itself minus the routing keys (`Task`, `id`, `EntityId`/`entityId`,
//! `Pos`/`pos`, `BlockPos`/`blockPos`) is the target NBT. Routing order: `BlockPos`/
//! `blockPos` (int array, list or compound of 3 numbers) makes a block entity; else
//! `EntityId`/`entityId` (integer) makes an entity; else `pos`/`Pos` with three
//! floating-point numbers (`Double`/`Float`, mixed lists count as floating) makes an
//! entity; else `pos`/`Pos` with three integers makes a block entity; else a bare nested
//! NBT defaults to an entity.
//!
//! Tweaks paste ([`parse_tweaks_paste`]) reads `stackableShulkers`/`stackingShulkers`/
//! `stackable_shulkers` (boolean integer) and `stackableShulkersMax`/
//! `stackingShulkersMax`/`stackable_shulkers_count` (integer), keeping the whole compound
//! in `extra`.

use super::litematic::{
    Litematic, Mirror, PasteLayerBehavior, RenderLayerRange, ReplaceMode, Rotation,
    SubRegionSettings, SubRegions, parse_litematic,
};
use super::nbt::{Tag, parse_network_exact};
use super::protocol::read_varint;

/// A reassembled C2S paste upload: the splitter transaction id and the paste compound.
#[derive(Clone, Debug, PartialEq)]
pub struct Upload {
    pub transaction: i32,
    pub tag: Tag,
}

/// Decodes a C2S paste upload: VarInt transaction id followed by one network-NBT compound
/// that must use every remaining byte.
pub fn parse_upload(buffer: &[u8]) -> Result<Upload, String> {
    let mut pos = 0;
    let transaction = read_varint(buffer, &mut pos)?;
    let tag = parse_network_exact(&buffer[pos..])?;
    if !matches!(tag, Tag::Compound(_)) {
        return Err("paste upload NBT root is not a compound".to_owned());
    }
    Ok(Upload { transaction, tag })
}

/// A parsed litematic paste request: the schematic plus where and how to paste it.
#[derive(Clone, Debug, PartialEq)]
pub struct LitematicPaste {
    pub litematic: Litematic,
    pub origin: Option<[i32; 3]>,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub replace: ReplaceMode,
    /// `replace == ReplaceMode::All`, kept for callers of the older flag.
    pub replace_air: bool,
    pub paste_layer_behavior: PasteLayerBehavior,
    pub render_layer_range: Option<RenderLayerRange>,
    pub sub_regions: SubRegions,
}

/// Parses a litematic paste request compound.
pub fn parse_litematic_paste(tag: &Tag) -> Result<LitematicPaste, String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err("litematic paste root is not a compound".to_owned());
    }
    if let Some(task) = tag.get("Task") {
        let Some(task) = task.as_str() else {
            return Err("litematic paste Task is not a string".to_owned());
        };
        if !task.eq_ignore_ascii_case("LitematicaPaste") {
            return Err(format!(
                "unsupported litematic paste task {task:?}; expected \"LitematicaPaste\""
            ));
        }
    }
    let schematic = match tag.get("Schematic") {
        Some(schematic) if matches!(schematic, Tag::Compound(_)) => schematic,
        _ => match tag.get("Schematics") {
            Some(schematics) if matches!(schematics, Tag::Compound(_)) => schematics,
            _ if tag.get("Regions").is_some() => tag,
            _ => {
                return Err(
                    "litematic paste has no Schematic or Schematics compound and no Regions compound"
                        .to_owned(),
                );
            }
        },
    };
    let litematic = parse_litematic(schematic)?;
    let placement = match tag.get("Placement") {
        Some(placement) if matches!(placement, Tag::Compound(_)) => Some(placement),
        Some(_) => return Err("litematic paste Placement is not a compound".to_owned()),
        None => None,
    };
    let mut sources: Vec<&Tag> = vec![tag];
    if let Some(placement) = placement {
        sources.push(placement);
    }
    let fields = parse_placement_from_sources(&sources)?;
    Ok(LitematicPaste {
        litematic,
        origin: fields.origin,
        rotation: fields.rotation,
        mirror: fields.mirror,
        replace: fields.replace,
        replace_air: fields.replace_air,
        paste_layer_behavior: fields.paste_layer_behavior,
        render_layer_range: fields.render_layer_range,
        sub_regions: fields.sub_regions,
    })
}

/// Placement fields read from a paste request or a `SchematicPlacement` compound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementFields {
    pub origin: Option<[i32; 3]>,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub replace: ReplaceMode,
    pub replace_air: bool,
    pub paste_layer_behavior: PasteLayerBehavior,
    pub render_layer_range: Option<RenderLayerRange>,
    pub sub_regions: SubRegions,
    pub name: Option<String>,
}

/// Parses a `SchematicPlacement`-shaped compound (Servux's `PlacementData` in the litematic
/// file-transfer tasks): `Origin`, `Rotation`, `Mirror`, `Name` and the replace fields.
pub fn parse_placement_fields(tag: &Tag) -> Result<PlacementFields, String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err("litematic placement data is not a compound".to_owned());
    }
    parse_placement_from_sources(&[tag])
}

fn parse_placement_from_sources(sources: &[&Tag]) -> Result<PlacementFields, String> {
    let origin = match find_field(sources, &["Origin", "Position", "Pos", "BlockPos"]) {
        Some((key, value)) => Some(parse_origin_pos(key, value)?),
        None => None,
    };
    let rotation = match find_field(sources, &["Rotation"]) {
        Some((key, value)) => parse_rotation(key, value)?,
        None => Rotation::None,
    };
    let mirror = match find_field(sources, &["Mirror"]) {
        Some((key, value)) => parse_mirror(key, value)?,
        None => parse_mirror_flags(sources)?,
    };
    let replace = match find_field(sources, &["ReplaceAir", "ReplaceAirBlocks"]) {
        Some((key, value)) => {
            if parse_bool_tag(key, value)? {
                ReplaceMode::All
            } else {
                ReplaceMode::WithNonAir
            }
        }
        None => match find_field(sources, &["ReplaceBehavior"]) {
            Some((key, value)) => parse_replace_behavior(key, value)?,
            None => match find_field(sources, &["ReplaceMode"]) {
                Some((key, value)) => parse_replace_mode(key, value)?,
                None => ReplaceMode::WithNonAir,
            },
        },
    };
    let replace_air = replace == ReplaceMode::All;
    let paste_layer_behavior = match find_field(sources, &["PasteLayerBehavior"]) {
        Some((key, value)) => parse_paste_layer_behavior(key, value)?,
        None => PasteLayerBehavior::All,
    };
    let render_layer_range = find_field(sources, &["RenderLayerRange"])
        .and_then(|(_, value)| RenderLayerRange::parse(value));
    let sub_regions = match find_field(sources, &["SubRegions"]) {
        Some((key, value)) => parse_sub_regions(key, value)?,
        None => SubRegions::new(),
    };
    let name = find_field(sources, &["Name"])
        .and_then(|(_, value)| value.as_str())
        .map(str::to_owned);
    Ok(PlacementFields {
        origin,
        rotation,
        mirror,
        replace,
        replace_air,
        paste_layer_behavior,
        render_layer_range,
        sub_regions,
        name,
    })
}

fn parse_paste_layer_behavior(key: &str, value: &Tag) -> Result<PasteLayerBehavior, String> {
    let Some(name) = value.as_str() else {
        return Err(format!("litematic paste {key} is not a string"));
    };
    PasteLayerBehavior::parse(name).ok_or_else(|| format!("invalid litematic paste {key} {name:?}"))
}

fn parse_sub_regions(key: &str, value: &Tag) -> Result<SubRegions, String> {
    let Tag::Compound(entries) = value else {
        return Ok(SubRegions::new());
    };
    let mut sub_regions = SubRegions::new();
    for (region, entry) in entries {
        if !matches!(entry, Tag::Compound(_)) {
            return Err(format!(
                "litematic paste {key} region {region:?} is not a compound"
            ));
        }
        let name = entry.get("Name").and_then(Tag::as_str).map(str::to_owned);
        let position = match entry.get("Pos") {
            Some(pos) => {
                let parsed = parse_pos_tag(pos, "litematic paste SubRegions", "Pos")?;
                Some(parsed.to_i32().ok_or_else(|| {
                    format!("litematic paste {key} region {region:?} Pos is out of range")
                })?)
            }
            None => None,
        };
        let rotation = match entry.get("Rotation") {
            Some(rotation) => parse_rotation("SubRegions Rotation", rotation)?,
            None => Rotation::None,
        };
        let mirror = match entry.get("Mirror") {
            Some(mirror) => parse_mirror("SubRegions Mirror", mirror)?,
            None => Mirror::None,
        };
        let enabled = match entry.get("Enabled") {
            Some(enabled) => parse_bool_tag("SubRegions Enabled", enabled)?,
            None => true,
        };
        let ignore_entities = match entry.get("IgnoreEntities") {
            Some(ignore) => parse_bool_tag("SubRegions IgnoreEntities", ignore)?,
            None => false,
        };
        sub_regions.insert(
            region.clone(),
            SubRegionSettings {
                name,
                position,
                rotation,
                mirror,
                enabled,
                ignore_entities,
            },
        );
    }
    Ok(sub_regions)
}

fn find_field<'a>(sources: &[&'a Tag], keys: &[&'static str]) -> Option<(&'static str, &'a Tag)> {
    for &source in sources {
        for &key in keys {
            if let Some(value) = source.get(key) {
                return Some((key, value));
            }
        }
    }
    None
}

fn find_entry<'a>(tag: &'a Tag, keys: &[&'static str]) -> Option<(&'static str, &'a Tag)> {
    for &key in keys {
        if let Some(value) = tag.get(key) {
            return Some((key, value));
        }
    }
    None
}

fn parse_origin_pos(key: &str, value: &Tag) -> Result<[i32; 3], String> {
    let parsed = parse_pos_tag(value, "litematic paste", key)?;
    parsed
        .to_i32()
        .ok_or_else(|| format!("litematic paste {key} has an out-of-range coordinate"))
}

fn parse_rotation(key: &str, value: &Tag) -> Result<Rotation, String> {
    if let Some(name) = value.as_str() {
        let normalized = name.trim().to_ascii_uppercase();
        return match normalized.as_str() {
            "NONE" => Ok(Rotation::None),
            "CLOCKWISE_90" => Ok(Rotation::Clockwise90),
            "CLOCKWISE_180" => Ok(Rotation::Clockwise180),
            "CLOCKWISE_270" | "COUNTERCLOCKWISE_90" => Ok(Rotation::Clockwise270),
            other => match other.parse::<i32>() {
                Ok(number) => rotation_from_number(key, number),
                Err(_) => Err(format!("invalid litematic paste {key} {name:?}")),
            },
        };
    }
    if let Some(number) = value.as_i32() {
        return rotation_from_number(key, number);
    }
    Err(format!(
        "litematic paste {key} must be a rotation name or integer"
    ))
}

fn rotation_from_number(key: &str, number: i32) -> Result<Rotation, String> {
    match number {
        0 => Ok(Rotation::None),
        1 | 90 => Ok(Rotation::Clockwise90),
        2 | 180 => Ok(Rotation::Clockwise180),
        3 | 270 => Ok(Rotation::Clockwise270),
        other => Err(format!("invalid litematic paste {key} {other}")),
    }
}

fn parse_mirror(key: &str, value: &Tag) -> Result<Mirror, String> {
    if let Some(name) = value.as_str() {
        return match name.trim().to_ascii_uppercase().as_str() {
            "NONE" => Ok(Mirror::None),
            "LEFT_RIGHT" | "X" => Ok(Mirror::LeftRight),
            "FRONT_BACK" | "Z" => Ok(Mirror::FrontBack),
            _ => Err(format!("invalid litematic paste {key} {name:?}")),
        };
    }
    if let Some(number) = value.as_i32() {
        return match number {
            0 => Ok(Mirror::None),
            1 => Ok(Mirror::LeftRight),
            2 => Ok(Mirror::FrontBack),
            other => Err(format!("invalid litematic paste {key} {other}")),
        };
    }
    Err(format!(
        "litematic paste {key} must be a mirror name or integer"
    ))
}

fn parse_mirror_flags(sources: &[&Tag]) -> Result<Mirror, String> {
    let mirror_x = match find_field(sources, &["MirrorX"]) {
        Some((key, value)) => Some(parse_bool_tag(key, value)?),
        None => None,
    };
    let mirror_z = match find_field(sources, &["MirrorZ"]) {
        Some((key, value)) => Some(parse_bool_tag(key, value)?),
        None => None,
    };
    match (mirror_x.unwrap_or(false), mirror_z.unwrap_or(false)) {
        (true, true) => Err("litematic paste sets both MirrorX and MirrorZ".to_owned()),
        (true, false) => Ok(Mirror::LeftRight),
        (false, true) => Ok(Mirror::FrontBack),
        (false, false) => Ok(Mirror::None),
    }
}

fn parse_bool_tag(key: &str, value: &Tag) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| format!("litematic paste {key} is not a boolean"))
}

fn parse_replace_behavior(key: &str, value: &Tag) -> Result<ReplaceMode, String> {
    let Some(name) = value.as_str() else {
        return Err(format!("litematic paste {key} is not a string"));
    };
    match name.trim().to_ascii_uppercase().as_str() {
        "REPLACE_ALL" | "ALL" => Ok(ReplaceMode::All),
        "NONE" | "KEEP_EXISTING" => Ok(ReplaceMode::None),
        "WITH_NON_AIR" => Ok(ReplaceMode::WithNonAir),
        _ => Err(format!("invalid litematic paste {key} {name:?}")),
    }
}

fn parse_replace_mode(key: &str, value: &Tag) -> Result<ReplaceMode, String> {
    let Some(name) = value.as_str() else {
        return Err(format!("litematic paste {key} is not a string"));
    };
    match name.trim().to_ascii_uppercase().as_str() {
        "ALL" => Ok(ReplaceMode::All),
        "NONE" => Ok(ReplaceMode::None),
        "WITH_NON_AIR" => Ok(ReplaceMode::WithNonAir),
        _ => Err(format!("invalid litematic paste {key} {name:?}")),
    }
}

/// A three-coordinate position parsed from NBT, remembering whether it was written with
/// floating-point tags (which selects entity routing for entity paste requests).
enum PosValue {
    Ints([i32; 3]),
    Doubles([f64; 3]),
}

impl PosValue {
    fn as_f64(&self) -> [f64; 3] {
        match self {
            Self::Ints(values) => [
                f64::from(values[0]),
                f64::from(values[1]),
                f64::from(values[2]),
            ],
            Self::Doubles(values) => *values,
        }
    }

    fn to_i32(&self) -> Option<[i32; 3]> {
        match self {
            Self::Ints(values) => Some(*values),
            Self::Doubles(values) => Some([
                float_to_i32(values[0])?,
                float_to_i32(values[1])?,
                float_to_i32(values[2])?,
            ]),
        }
    }
}

fn parse_pos_tag(value: &Tag, context: &str, key: &str) -> Result<PosValue, String> {
    match value {
        Tag::IntArray(values) if values.len() == 3 => {
            Ok(PosValue::Ints([values[0], values[1], values[2]]))
        }
        Tag::LongArray(values) if values.len() == 3 => {
            let mut out = [0i32; 3];
            for (index, value) in values.iter().enumerate() {
                out[index] = i32::try_from(*value)
                    .map_err(|_| format!("{context} {key}[{index}] does not fit in an i32"))?;
            }
            Ok(PosValue::Ints(out))
        }
        Tag::List(items) => {
            let refs: Vec<&Tag> = items.iter().collect();
            parse_pos_refs(&refs, context, key)
        }
        Tag::Compound(_) => {
            let mut refs: Vec<&Tag> = Vec::with_capacity(3);
            for axis in ["x", "y", "z"] {
                let Some(coord) = value.get(axis) else {
                    return Err(format!("{context} {key} is missing {axis}"));
                };
                refs.push(coord);
            }
            parse_pos_refs(&refs, context, key)
        }
        _ => Err(format!("{context} {key} is not a position of 3 numbers")),
    }
}

fn parse_pos_refs(items: &[&Tag], context: &str, key: &str) -> Result<PosValue, String> {
    if items.len() != 3 {
        return Err(format!("{context} {key} must have 3 coordinates"));
    }
    let floating = items
        .iter()
        .any(|item| matches!(item, Tag::Float(_) | Tag::Double(_)));
    if floating {
        let mut values = [0.0; 3];
        for (index, item) in items.iter().enumerate() {
            let Some(number) = item.as_f64() else {
                return Err(format!("{context} {key}[{index}] is not a number"));
            };
            values[index] = number;
        }
        Ok(PosValue::Doubles(values))
    } else {
        let mut values = [0i32; 3];
        for (index, item) in items.iter().enumerate() {
            let Some(number) = item.as_i32() else {
                return Err(format!("{context} {key}[{index}] is not an integer"));
            };
            values[index] = number;
        }
        Ok(PosValue::Ints(values))
    }
}

fn float_to_i32(value: f64) -> Option<i32> {
    if !value.is_finite() {
        return None;
    }
    let floored = value.floor();
    if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&floored) {
        return None;
    }
    Some(floored as i32)
}

fn parse_int_pos_field(key: &str, value: &Tag) -> Result<[i32; 3], String> {
    let parsed = parse_pos_tag(value, "entity paste", key)?;
    parsed
        .to_i32()
        .ok_or_else(|| format!("entity paste {key} has an out-of-range coordinate"))
}

/// One entity or block-entity paste target for `servux:entity_data` / `servux:tweaks`.
#[derive(Clone, Debug, PartialEq)]
pub enum EntityPaste {
    Entity {
        entity_id: Option<i32>,
        pos: Option<[f64; 3]>,
        nbt: Tag,
    },
    BlockEntity {
        pos: Option<[i32; 3]>,
        nbt: Tag,
    },
}

/// Parses an entity/block-entity paste request compound; see the module docs for routing.
pub fn parse_entity_paste(tag: &Tag) -> Result<EntityPaste, String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err("entity paste root is not a compound".to_owned());
    }
    let nested = find_nested_entity_nbt(tag)?;
    let target_nbt = match nested {
        Some(nested) => nested.clone(),
        None => strip_routing_keys(tag),
    };
    if let Some((key, value)) = find_entry(tag, &["BlockPos", "blockPos"]) {
        let pos = parse_int_pos_field(key, value)?;
        return Ok(EntityPaste::BlockEntity {
            pos: Some(pos),
            nbt: target_nbt,
        });
    }
    if let Some((key, value)) = find_entry(tag, &["EntityId", "entityId"]) {
        let entity_id = value
            .as_i32()
            .ok_or_else(|| format!("entity paste {key} is not an integer"))?;
        let pos = match find_entry(tag, &["pos", "Pos"]) {
            Some((key, value)) => Some(parse_pos_tag(value, "entity paste", key)?.as_f64()),
            None => None,
        };
        return Ok(EntityPaste::Entity {
            entity_id: Some(entity_id),
            pos,
            nbt: target_nbt,
        });
    }
    if let Some((key, value)) = find_entry(tag, &["pos", "Pos"]) {
        return match parse_pos_tag(value, "entity paste", key)? {
            PosValue::Doubles(pos) => Ok(EntityPaste::Entity {
                entity_id: None,
                pos: Some(pos),
                nbt: target_nbt,
            }),
            PosValue::Ints(pos) => Ok(EntityPaste::BlockEntity {
                pos: Some(pos),
                nbt: target_nbt,
            }),
        };
    }
    if nested.is_some() {
        return Ok(EntityPaste::Entity {
            entity_id: None,
            pos: None,
            nbt: target_nbt,
        });
    }
    Err("entity paste has no BlockPos, EntityId, pos or nested NBT to choose a target".to_owned())
}

fn find_nested_entity_nbt(tag: &Tag) -> Result<Option<&Tag>, String> {
    for key in ["NBT", "nbt", "Entity", "entity"] {
        if let Some(value) = tag.get(key) {
            if matches!(value, Tag::Compound(_)) {
                return Ok(Some(value));
            }
            return Err(format!("entity paste {key} is not a compound"));
        }
    }
    Ok(None)
}

fn strip_routing_keys(tag: &Tag) -> Tag {
    let Tag::Compound(entries) = tag else {
        return tag.clone();
    };
    Tag::Compound(
        entries
            .iter()
            .filter(|(key, value)| {
                if is_routing_key(key) {
                    return false;
                }
                // An outer string `id` is the target entity or block-entity id
                // (e.g. `minecraft:zombie`), not a routing key, so keep it; a
                // non-string `id` is treated as packet routing and stripped.
                !(key.as_str() == "id" && !matches!(value, Tag::String(_)))
            })
            .cloned()
            .collect(),
    )
}

fn is_routing_key(key: &str) -> bool {
    matches!(
        key,
        "Task" | "EntityId" | "entityId" | "Pos" | "pos" | "BlockPos" | "blockPos"
    )
}

/// Parsed tweaks paste request.
#[derive(Clone, Debug, PartialEq)]
pub struct TweaksPaste {
    pub stackable_shulkers: Option<bool>,
    pub stackable_shulkers_count: Option<i32>,
    pub stackable_shulkers_fix: Option<bool>,
    pub extra: Tag,
}

/// Parses a `servux:tweaks` paste request compound, keeping the whole compound in `extra`.
pub fn parse_tweaks_paste(tag: &Tag) -> Result<TweaksPaste, String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err("tweaks paste root is not a compound".to_owned());
    }
    let stackable_shulkers = match find_entry(
        tag,
        &[
            "stackableShulkers",
            "stackingShulkers",
            "stackable_shulkers",
        ],
    ) {
        Some((key, value)) => Some(
            value
                .as_bool()
                .ok_or_else(|| format!("tweaks paste {key} is not a boolean"))?,
        ),
        None => None,
    };
    let stackable_shulkers_count = match find_entry(
        tag,
        &[
            "stackableShulkersMax",
            "stackingShulkersMax",
            "stackable_shulkers_count",
        ],
    ) {
        Some((key, value)) => Some(
            value
                .as_i32()
                .ok_or_else(|| format!("tweaks paste {key} is not an integer"))?,
        ),
        None => None,
    };
    let stackable_shulkers_fix = match find_entry(
        tag,
        &[
            "stackableShulkersFix",
            "stackingShulkersFix",
            "stackable_shulkers_fix",
        ],
    ) {
        Some((key, value)) => Some(
            value
                .as_bool()
                .ok_or_else(|| format!("tweaks paste {key} is not a boolean"))?,
        ),
        None => None,
    };
    Ok(TweaksPaste {
        stackable_shulkers,
        stackable_shulkers_count,
        stackable_shulkers_fix,
        extra: tag.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::litematic;
    use super::super::nbt::{Tag, write_network};
    use super::super::protocol::write_varint;
    use super::*;

    fn int_xyz(x: i32, y: i32, z: i32) -> Tag {
        Tag::compound([("x", Tag::int(x)), ("y", Tag::int(y)), ("z", Tag::int(z))])
    }

    fn minimal_litematic() -> Tag {
        Tag::compound([
            (
                "Metadata",
                Tag::compound([
                    ("Name", Tag::string("Paste Test")),
                    ("Author", Tag::string("Tester")),
                    ("Description", Tag::string("")),
                ]),
            ),
            (
                "Regions",
                Tag::compound([(
                    "Main",
                    Tag::compound([
                        ("Position", int_xyz(0, 0, 0)),
                        ("Size", int_xyz(1, 1, 1)),
                        (
                            "BlockStatePalette",
                            Tag::list(vec![Tag::compound([(
                                "Name",
                                Tag::string("minecraft:stone"),
                            )])]),
                        ),
                    ]),
                )]),
            ),
        ])
    }

    fn with_entries(base: Tag, extra: Vec<(&str, Tag)>) -> Tag {
        let Tag::Compound(mut entries) = base else {
            panic!("expected a compound base");
        };
        for (key, value) in extra {
            entries.push((key.to_owned(), value));
        }
        Tag::Compound(entries)
    }

    fn paste_with_extra(extra: Vec<(&str, Tag)>) -> Tag {
        with_entries(
            Tag::compound([
                ("Task", Tag::string("LitematicaPaste")),
                ("Schematic", minimal_litematic()),
            ]),
            extra,
        )
    }

    fn upload_buffer(transaction: i32, tag: &Tag) -> Vec<u8> {
        let mut buffer = Vec::new();
        write_varint(&mut buffer, transaction);
        buffer.extend_from_slice(&write_network(tag));
        buffer
    }

    #[test]
    fn parse_upload_reads_transaction_and_exact_compound_nbt() {
        let tag = Tag::compound([
            ("Task", Tag::string("LitematicaPaste")),
            ("Schematic", minimal_litematic()),
        ]);
        let buffer = upload_buffer(300, &tag);
        let upload = parse_upload(&buffer).unwrap();
        assert_eq!(upload.transaction, 300);
        assert_eq!(upload.tag, tag);

        let negative = upload_buffer(-1, &tag);
        assert_eq!(parse_upload(&negative).unwrap().transaction, -1);

        assert!(parse_upload(&[]).is_err());
        let mut only_id = Vec::new();
        write_varint(&mut only_id, 5);
        assert!(parse_upload(&only_id).is_err());
        let mut trailing = buffer.clone();
        trailing.push(0);
        assert!(parse_upload(&trailing).is_err());
        let mut scalar = Vec::new();
        write_varint(&mut scalar, 1);
        scalar.extend_from_slice(&write_network(&Tag::int(7)));
        assert!(parse_upload(&scalar).is_err());
        assert!(parse_upload(&[0x80]).is_err());
    }

    #[test]
    fn parse_litematic_paste_accepts_schematic_or_direct_regions() {
        let wrapped = paste_with_extra(vec![]);
        let paste = parse_litematic_paste(&wrapped).unwrap();
        assert_eq!(
            paste.litematic,
            litematic::parse_litematic(&minimal_litematic()).unwrap()
        );
        assert_eq!(paste.origin, None);
        assert_eq!(paste.rotation, Rotation::None);
        assert_eq!(paste.mirror, Mirror::None);
        assert!(!paste.replace_air);

        let direct = minimal_litematic();
        let paste = parse_litematic_paste(&direct).unwrap();
        assert_eq!(paste.litematic.regions.len(), 1);

        let lower = Tag::compound([
            ("Task", Tag::string("litematicapaste")),
            ("Schematic", minimal_litematic()),
        ]);
        assert!(parse_litematic_paste(&lower).is_ok());

        let other = Tag::compound([
            ("Task", Tag::string("OtherTask")),
            ("Schematic", minimal_litematic()),
        ]);
        let err = parse_litematic_paste(&other).unwrap_err();
        assert!(err.contains("OtherTask"), "{err}");
        let bad_task = Tag::compound([("Task", Tag::int(1)), ("Schematic", minimal_litematic())]);
        assert!(parse_litematic_paste(&bad_task).is_err());
        assert!(
            parse_litematic_paste(&Tag::compound([("Task", Tag::string("LitematicaPaste"))]))
                .is_err()
        );
        assert!(parse_litematic_paste(&Tag::int(1)).is_err());
        let bad_schematic = Tag::compound([
            ("Task", Tag::string("LitematicaPaste")),
            ("Schematic", Tag::int(1)),
        ]);
        assert!(parse_litematic_paste(&bad_schematic).is_err());

        // A non-compound Schematic falls back to Regions on the outer tag.
        let fallback = with_entries(minimal_litematic(), vec![("Schematic", Tag::int(1))]);
        assert!(parse_litematic_paste(&fallback).is_ok());
        // A Schematic compound that is not a valid litematic is an error.
        let invalid_schematic = Tag::compound([
            ("Task", Tag::string("LitematicaPaste")),
            ("Schematic", Tag::compound([("Metadata", Tag::int(1))])),
        ]);
        assert!(parse_litematic_paste(&invalid_schematic).is_err());
    }

    #[test]
    fn parse_litematic_paste_reads_outer_and_nested_placement_fields() {
        let outer = paste_with_extra(vec![
            ("Origin", int_xyz(1, 2, 3)),
            ("Rotation", Tag::string("CLOCKWISE_90")),
            ("Mirror", Tag::string("LEFT_RIGHT")),
            ("ReplaceAir", Tag::byte(1)),
        ]);
        let paste = parse_litematic_paste(&outer).unwrap();
        assert_eq!(paste.origin, Some([1, 2, 3]));
        assert_eq!(paste.rotation, Rotation::Clockwise90);
        assert_eq!(paste.mirror, Mirror::LeftRight);
        assert!(paste.replace_air);

        let nested = paste_with_extra(vec![(
            "Placement",
            Tag::compound([
                (
                    "Position",
                    Tag::list(vec![Tag::double(1.9), Tag::int(2), Tag::double(-0.1)]),
                ),
                ("Rotation", Tag::int(2)),
                ("Mirror", Tag::string("Z")),
                ("ReplaceBehavior", Tag::string("REPLACE_ALL")),
            ]),
        )]);
        let paste = parse_litematic_paste(&nested).unwrap();
        assert_eq!(paste.origin, Some([1, 2, -1]));
        assert_eq!(paste.rotation, Rotation::Clockwise180);
        assert_eq!(paste.mirror, Mirror::FrontBack);
        assert!(paste.replace_air);

        // Outer fields take precedence over the Placement compound.
        let overridden = paste_with_extra(vec![
            ("Position", Tag::int_array([7, 8, 9])),
            ("Rotation", Tag::string("CLOCKWISE_270")),
            (
                "Placement",
                Tag::compound([
                    ("Origin", int_xyz(1, 1, 1)),
                    ("Rotation", Tag::string("CLOCKWISE_90")),
                    ("ReplaceBehavior", Tag::string("NONE")),
                ]),
            ),
        ]);
        let paste = parse_litematic_paste(&overridden).unwrap();
        assert_eq!(paste.origin, Some([7, 8, 9]));
        assert_eq!(paste.rotation, Rotation::Clockwise270);
        assert!(!paste.replace_air);

        let aliases = paste_with_extra(vec![
            ("Pos", Tag::int_array([4, 5, 6])),
            ("ReplaceAirBlocks", Tag::byte(1)),
        ]);
        let paste = parse_litematic_paste(&aliases).unwrap();
        assert_eq!(paste.origin, Some([4, 5, 6]));
        assert!(paste.replace_air);
        let block_pos = paste_with_extra(vec![
            (
                "BlockPos",
                Tag::list(vec![
                    Tag::double(10.8),
                    Tag::double(64.0),
                    Tag::double(20.2),
                ]),
            ),
            ("ReplaceBehavior", Tag::string("KEEP_EXISTING")),
        ]);
        let paste = parse_litematic_paste(&block_pos).unwrap();
        assert_eq!(paste.origin, Some([10, 64, 20]));
        assert!(!paste.replace_air);
    }

    #[test]
    fn parse_litematic_paste_rotation_and_mirror_aliases() {
        let rotation_cases: &[(&str, Rotation)] = &[
            ("NONE", Rotation::None),
            ("CLOCKWISE_90", Rotation::Clockwise90),
            ("CLOCKWISE_180", Rotation::Clockwise180),
            ("CLOCKWISE_270", Rotation::Clockwise270),
            ("COUNTERCLOCKWISE_90", Rotation::Clockwise270),
            ("clockwise_90", Rotation::Clockwise90),
            ("90", Rotation::Clockwise90),
            ("180", Rotation::Clockwise180),
            ("270", Rotation::Clockwise270),
            ("0", Rotation::None),
            ("1", Rotation::Clockwise90),
        ];
        for &(text, expected) in rotation_cases {
            let paste =
                parse_litematic_paste(&paste_with_extra(vec![("Rotation", Tag::string(text))]))
                    .unwrap();
            assert_eq!(paste.rotation, expected, "rotation {text:?}");
        }
        let int_cases: &[(i32, Rotation)] = &[
            (0, Rotation::None),
            (1, Rotation::Clockwise90),
            (2, Rotation::Clockwise180),
            (3, Rotation::Clockwise270),
            (90, Rotation::Clockwise90),
            (180, Rotation::Clockwise180),
            (270, Rotation::Clockwise270),
        ];
        for &(value, expected) in int_cases {
            let paste =
                parse_litematic_paste(&paste_with_extra(vec![("Rotation", Tag::int(value))]))
                    .unwrap();
            assert_eq!(paste.rotation, expected, "rotation {value}");
        }
        for bad in [
            paste_with_extra(vec![("Rotation", Tag::string("45"))]),
            paste_with_extra(vec![("Rotation", Tag::string("CLOCKWISE_45"))]),
            paste_with_extra(vec![("Rotation", Tag::int(45))]),
            paste_with_extra(vec![("Rotation", Tag::double(90.0))]),
        ] {
            assert!(parse_litematic_paste(&bad).is_err());
        }

        for (text, expected) in [
            ("NONE", Mirror::None),
            ("LEFT_RIGHT", Mirror::LeftRight),
            ("X", Mirror::LeftRight),
            ("FRONT_BACK", Mirror::FrontBack),
            ("Z", Mirror::FrontBack),
            ("left_right", Mirror::LeftRight),
        ] {
            let paste =
                parse_litematic_paste(&paste_with_extra(vec![("Mirror", Tag::string(text))]))
                    .unwrap();
            assert_eq!(paste.mirror, expected, "mirror {text:?}");
        }
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![("Mirror", Tag::string("DIAGONAL"))]))
                .is_err()
        );
        for (value, expected) in [
            (0, Mirror::None),
            (1, Mirror::LeftRight),
            (2, Mirror::FrontBack),
        ] {
            let paste = parse_litematic_paste(&paste_with_extra(vec![("Mirror", Tag::int(value))]))
                .unwrap();
            assert_eq!(paste.mirror, expected, "mirror ordinal {value}");
        }
        assert!(parse_litematic_paste(&paste_with_extra(vec![("Mirror", Tag::int(3))])).is_err());

        let mirror_x =
            parse_litematic_paste(&paste_with_extra(vec![("MirrorX", Tag::byte(1))])).unwrap();
        assert_eq!(mirror_x.mirror, Mirror::LeftRight);
        let mirror_z =
            parse_litematic_paste(&paste_with_extra(vec![("MirrorZ", Tag::int(1))])).unwrap();
        assert_eq!(mirror_z.mirror, Mirror::FrontBack);
        let mirror_off = parse_litematic_paste(&paste_with_extra(vec![
            ("MirrorX", Tag::byte(0)),
            ("MirrorZ", Tag::byte(0)),
        ]))
        .unwrap();
        assert_eq!(mirror_off.mirror, Mirror::None);
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![
                ("MirrorX", Tag::byte(1)),
                ("MirrorZ", Tag::byte(1)),
            ]))
            .is_err()
        );
    }

    #[test]
    fn parse_litematic_paste_replace_air_precedence_and_invalid_values() {
        for (value, expected) in [
            ("REPLACE_ALL", true),
            ("ALL", true),
            ("NONE", false),
            ("KEEP_EXISTING", false),
            ("replace_all", true),
            ("all", true),
        ] {
            let paste = parse_litematic_paste(&paste_with_extra(vec![(
                "ReplaceBehavior",
                Tag::string(value),
            )]))
            .unwrap();
            assert_eq!(paste.replace_air, expected, "behavior {value:?}");
        }
        for (value, expected) in [
            ("all", true),
            ("ALL", true),
            ("none", false),
            ("with_non_air", false),
            ("WITH_NON_AIR", false),
        ] {
            let paste =
                parse_litematic_paste(&paste_with_extra(vec![("ReplaceMode", Tag::string(value))]))
                    .unwrap();
            assert_eq!(paste.replace_air, expected, "mode {value:?}");
        }
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![(
                "ReplaceMode",
                Tag::string("sometimes")
            )]))
            .is_err()
        );
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![(
                "ReplaceBehavior",
                Tag::string("SOMETIMES")
            )]))
            .is_err()
        );
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![("ReplaceAir", Tag::string("true"))]))
                .is_err()
        );
        let overridden = parse_litematic_paste(&paste_with_extra(vec![
            ("ReplaceBehavior", Tag::string("REPLACE_ALL")),
            ("ReplaceAir", Tag::byte(0)),
        ]))
        .unwrap();
        assert!(!overridden.replace_air);
        let replaced = parse_litematic_paste(&paste_with_extra(vec![
            ("ReplaceBehavior", Tag::string("NONE")),
            ("ReplaceAir", Tag::byte(1)),
        ]))
        .unwrap();
        assert!(replaced.replace_air);
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![("Origin", Tag::string("here"))]))
                .is_err()
        );
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![(
                "Origin",
                Tag::compound([("x", Tag::int(1)), ("y", Tag::int(2))])
            )]))
            .is_err()
        );
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![("Placement", Tag::int(1))])).is_err()
        );
    }

    #[test]
    fn parse_litematic_paste_reads_replace_modes_layer_settings_and_subregions() {
        // ReplaceMode maps each value to its own mode; the legacy replace_air
        // flag stays true only for ALL.
        for (value, expected) in [
            ("all", ReplaceMode::All),
            ("none", ReplaceMode::None),
            ("with_non_air", ReplaceMode::WithNonAir),
        ] {
            let paste =
                parse_litematic_paste(&paste_with_extra(vec![("ReplaceMode", Tag::string(value))]))
                    .unwrap();
            assert_eq!(paste.replace, expected, "mode {value}");
            assert_eq!(paste.replace_air, expected == ReplaceMode::All);
        }
        for (value, expected) in [
            ("REPLACE_ALL", ReplaceMode::All),
            ("ALL", ReplaceMode::All),
            ("NONE", ReplaceMode::None),
            ("KEEP_EXISTING", ReplaceMode::None),
            ("WITH_NON_AIR", ReplaceMode::WithNonAir),
        ] {
            let paste = parse_litematic_paste(&paste_with_extra(vec![(
                "ReplaceBehavior",
                Tag::string(value),
            )]))
            .unwrap();
            assert_eq!(paste.replace, expected, "behavior {value}");
            assert_eq!(paste.replace_air, expected == ReplaceMode::All);
        }
        let precedence = parse_litematic_paste(&paste_with_extra(vec![
            ("ReplaceMode", Tag::string("all")),
            ("ReplaceBehavior", Tag::string("NONE")),
            ("ReplaceAir", Tag::byte(1)),
        ]))
        .unwrap();
        assert_eq!(precedence.replace, ReplaceMode::All);
        let boolean_false = parse_litematic_paste(&paste_with_extra(vec![
            ("ReplaceBehavior", Tag::string("REPLACE_ALL")),
            ("ReplaceAir", Tag::byte(0)),
        ]))
        .unwrap();
        assert_eq!(boolean_false.replace, ReplaceMode::WithNonAir);
        assert!(!boolean_false.replace_air);
        let default = parse_litematic_paste(&paste_with_extra(vec![])).unwrap();
        assert_eq!(default.replace, ReplaceMode::WithNonAir);
        assert_eq!(default.paste_layer_behavior, PasteLayerBehavior::All);
        assert_eq!(default.render_layer_range, None);
        assert!(default.sub_regions.is_empty());

        let detailed = paste_with_extra(vec![
            ("PasteLayerBehavior", Tag::string("rendered_only")),
            (
                "RenderLayerRange",
                Tag::compound([
                    ("mode", Tag::string("layer_range")),
                    ("axis", Tag::string("z")),
                    ("layer_range_min", Tag::int(-2)),
                    ("layer_range_max", Tag::int(5)),
                ]),
            ),
            (
                "SubRegions",
                Tag::compound([
                    (
                        "Main",
                        Tag::compound([
                            ("Pos", Tag::int_array([3, 4, 5])),
                            ("Rotation", Tag::string("CLOCKWISE_90")),
                            ("Mirror", Tag::int(2)),
                            ("Enabled", Tag::byte(0)),
                            ("IgnoreEntities", Tag::byte(1)),
                        ]),
                    ),
                    (
                        "Other",
                        Tag::compound([
                            (
                                "Pos",
                                Tag::compound([
                                    ("x", Tag::int(-1)),
                                    ("y", Tag::int(2)),
                                    ("z", Tag::int(0)),
                                ]),
                            ),
                            ("Rotation", Tag::int(2)),
                            ("Name", Tag::string("Other region")),
                        ]),
                    ),
                ]),
            ),
        ]);
        let paste = parse_litematic_paste(&detailed).unwrap();
        assert_eq!(paste.paste_layer_behavior, PasteLayerBehavior::RenderedOnly);
        assert_eq!(
            paste.render_layer_range,
            Some(RenderLayerRange {
                axis: super::super::litematic::LayerAxis::Z,
                min: -2,
                max: 5,
            })
        );
        let main = &paste.sub_regions["Main"];
        assert_eq!(main.position, Some([3, 4, 5]));
        assert_eq!(main.rotation, Rotation::Clockwise90);
        assert_eq!(main.mirror, Mirror::FrontBack);
        assert!(!main.enabled);
        assert!(main.ignore_entities);
        let other = &paste.sub_regions["Other"];
        assert_eq!(other.position, Some([-1, 2, 0]));
        assert_eq!(other.rotation, Rotation::Clockwise180);
        assert_eq!(other.mirror, Mirror::None);
        assert!(other.enabled);
        assert!(!other.ignore_entities);
        assert_eq!(other.name.as_deref(), Some("Other region"));
        assert_eq!(main.name, None);

        // The older non-compound RenderLayerRange string is ignored safely.
        let legacy = parse_litematic_paste(&paste_with_extra(vec![
            ("PasteLayerBehavior", Tag::string("RENDERED_ONLY")),
            ("RenderLayerRange", Tag::string("everything")),
        ]))
        .unwrap();
        assert_eq!(
            legacy.paste_layer_behavior,
            PasteLayerBehavior::RenderedOnly
        );
        assert_eq!(legacy.render_layer_range, None);

        // Invalid PasteLayerBehavior, Rotation/Mirror and non-compound entries error.
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![(
                "PasteLayerBehavior",
                Tag::string("SOMETIMES")
            )]))
            .is_err()
        );
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![(
                "SubRegions",
                Tag::compound([("Main", Tag::compound([("Mirror", Tag::int(3))]))])
            )]))
            .is_err()
        );
        assert!(
            parse_litematic_paste(&paste_with_extra(vec![(
                "SubRegions",
                Tag::compound([("Main", Tag::int(1))])
            )]))
            .is_err()
        );
    }

    #[test]
    fn parse_litematic_paste_accepts_servux_schematics_replace_mode_and_placement_data() {
        // Servux's LitematicaPaste puts the litematic under `Schematics` (plural), with the
        // placement fields on the outer compound.
        let servux = Tag::compound([
            ("Task", Tag::string("LitematicaPaste")),
            ("Schematics", minimal_litematic()),
            ("Origin", Tag::int_array([11, 65, 23])),
            ("Mirror", Tag::int(1)),
            ("Rotation", Tag::int(3)),
            ("ReplaceMode", Tag::string("all")),
            ("PasteLayerBehavior", Tag::string("ALL")),
            ("RenderLayerRange", Tag::string("everything")),
            (
                "SubRegions",
                Tag::compound([(
                    "Main",
                    Tag::compound([
                        ("Pos", Tag::int_array([0, 0, 0])),
                        ("Enabled", Tag::byte(1)),
                        ("IgnoreEntities", Tag::byte(0)),
                    ]),
                )]),
            ),
        ]);
        let paste = parse_litematic_paste(&servux).unwrap();
        assert_eq!(paste.origin, Some([11, 65, 23]));
        assert_eq!(paste.mirror, Mirror::LeftRight);
        assert_eq!(paste.rotation, Rotation::Clockwise270);
        assert!(paste.replace_air);
        assert_eq!(paste.litematic.regions.len(), 1);

        // ReplaceMode and ReplaceBehavior precedence: ReplaceAir > ReplaceBehavior > ReplaceMode.
        let behavior_wins = parse_litematic_paste(&paste_with_extra(vec![
            ("ReplaceBehavior", Tag::string("NONE")),
            ("ReplaceMode", Tag::string("all")),
        ]))
        .unwrap();
        assert!(!behavior_wins.replace_air);
        let air_wins = parse_litematic_paste(&paste_with_extra(vec![
            ("ReplaceAir", Tag::byte(1)),
            ("ReplaceMode", Tag::string("none")),
        ]))
        .unwrap();
        assert!(air_wins.replace_air);

        // PlacementData (SchematicPlacement NBT): numeric ordinals and the Name.
        let data = Tag::compound([
            ("Origin", Tag::int_array([-4, 70, 9])),
            ("Mirror", Tag::int(2)),
            ("Rotation", Tag::int(1)),
            ("ReplaceMode", Tag::string("with_non_air")),
            ("Name", Tag::string("My Placement")),
            ("SubRegions", Tag::compound(Vec::<(String, Tag)>::new())),
        ]);
        let fields = parse_placement_fields(&data).unwrap();
        assert_eq!(fields.origin, Some([-4, 70, 9]));
        assert_eq!(fields.mirror, Mirror::FrontBack);
        assert_eq!(fields.rotation, Rotation::Clockwise90);
        assert!(!fields.replace_air);
        assert_eq!(fields.name.as_deref(), Some("My Placement"));
        assert!(parse_placement_fields(&Tag::int(1)).is_err());
        assert!(parse_placement_fields(&Tag::compound([("Mirror", Tag::int(9))])).is_err());
        // A PlacementData without Origin or replace fields uses the defaults.
        let defaults =
            parse_placement_fields(&Tag::compound([("Name", Tag::string("x"))])).unwrap();
        assert_eq!(defaults.origin, None);
        assert_eq!(defaults.rotation, Rotation::None);
        assert_eq!(defaults.mirror, Mirror::None);
        assert!(!defaults.replace_air);
    }

    #[test]
    fn parse_entity_paste_routes_by_routing_keys_and_extracts_nested_nbt() {
        let nested_pig = Tag::compound([
            ("id", Tag::string("minecraft:pig")),
            ("Health", Tag::float(10.0)),
        ]);
        let entity = Tag::compound([
            ("Task", Tag::string("EntityPaste")),
            ("EntityId", Tag::int(42)),
            (
                "Pos",
                Tag::list(vec![Tag::double(1.5), Tag::double(2.0), Tag::double(3.25)]),
            ),
            ("NBT", nested_pig.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&entity).unwrap(),
            EntityPaste::Entity {
                entity_id: Some(42),
                pos: Some([1.5, 2.0, 3.25]),
                nbt: nested_pig.clone(),
            }
        );

        let double_pos = Tag::compound([
            (
                "pos",
                Tag::list(vec![Tag::double(1.0), Tag::int(2), Tag::double(3.0)]),
            ),
            ("nbt", nested_pig.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&double_pos).unwrap(),
            EntityPaste::Entity {
                entity_id: None,
                pos: Some([1.0, 2.0, 3.0]),
                nbt: nested_pig.clone(),
            }
        );

        let int_pos_entity_id = Tag::compound([
            ("entityId", Tag::int(7)),
            (
                "Pos",
                Tag::list(vec![Tag::int(1), Tag::int(2), Tag::int(3)]),
            ),
            ("NBT", nested_pig.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&int_pos_entity_id).unwrap(),
            EntityPaste::Entity {
                entity_id: Some(7),
                pos: Some([1.0, 2.0, 3.0]),
                nbt: nested_pig.clone(),
            }
        );

        let nested_only = Tag::compound([
            ("Task", Tag::string("whatever")),
            ("Entity", nested_pig.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&nested_only).unwrap(),
            EntityPaste::Entity {
                entity_id: None,
                pos: None,
                nbt: nested_pig.clone(),
            }
        );

        let stripped_entity = Tag::compound([
            ("Task", Tag::string("EntityPaste")),
            ("id", Tag::string("minecraft:zombie")),
            ("EntityId", Tag::int(9)),
            (
                "Pos",
                Tag::list(vec![Tag::int(1), Tag::int(2), Tag::int(3)]),
            ),
            ("CustomName", Tag::string("Bob")),
        ]);
        assert_eq!(
            parse_entity_paste(&stripped_entity).unwrap(),
            EntityPaste::Entity {
                entity_id: Some(9),
                pos: Some([1.0, 2.0, 3.0]),
                nbt: Tag::compound([
                    ("id", Tag::string("minecraft:zombie")),
                    ("CustomName", Tag::string("Bob")),
                ]),
            }
        );

        // A nested NBT wins and the outer routing id is not injected into it.
        let nested_with_outer_id = Tag::compound([
            ("id", Tag::string("minecraft:zombie")),
            ("NBT", nested_pig.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&nested_with_outer_id).unwrap(),
            EntityPaste::Entity {
                entity_id: None,
                pos: None,
                nbt: nested_pig.clone(),
            }
        );
        // A non-string outer `id` is routing and is stripped from the target NBT.
        let numeric_id = Tag::compound([
            ("id", Tag::int(7)),
            (
                "pos",
                Tag::list(vec![Tag::double(1.0), Tag::double(2.0), Tag::double(3.0)]),
            ),
            ("Health", Tag::float(5.0)),
        ]);
        assert_eq!(
            parse_entity_paste(&numeric_id).unwrap(),
            EntityPaste::Entity {
                entity_id: None,
                pos: Some([1.0, 2.0, 3.0]),
                nbt: Tag::compound([("Health", Tag::float(5.0))]),
            }
        );

        let nested_chest = Tag::compound([
            ("id", Tag::string("minecraft:chest")),
            ("Items", Tag::list(vec![])),
        ]);
        let block_entity = Tag::compound([
            ("BlockPos", Tag::int_array([1, 2, 3])),
            ("nbt", nested_chest.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&block_entity).unwrap(),
            EntityPaste::BlockEntity {
                pos: Some([1, 2, 3]),
                nbt: nested_chest.clone(),
            }
        );

        let block_pos_wins = Tag::compound([
            ("EntityId", Tag::int(4)),
            (
                "blockPos",
                Tag::compound([("x", Tag::int(4)), ("y", Tag::int(5)), ("z", Tag::int(6))]),
            ),
            ("NBT", nested_chest.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&block_pos_wins).unwrap(),
            EntityPaste::BlockEntity {
                pos: Some([4, 5, 6]),
                nbt: nested_chest.clone(),
            }
        );

        let int_block_entity = Tag::compound([
            ("Task", Tag::string("BlockEntity")),
            ("blockPos", Tag::int_array([1, 2, 3])),
            ("Items", Tag::list(vec![])),
            ("CustomName", Tag::string("box")),
        ]);
        assert_eq!(
            parse_entity_paste(&int_block_entity).unwrap(),
            EntityPaste::BlockEntity {
                pos: Some([1, 2, 3]),
                nbt: Tag::compound([
                    ("Items", Tag::list(vec![])),
                    ("CustomName", Tag::string("box")),
                ]),
            }
        );

        let int_pos_nested = Tag::compound([
            (
                "pos",
                Tag::list(vec![Tag::int(1), Tag::int(2), Tag::int(3)]),
            ),
            ("NBT", nested_chest.clone()),
        ]);
        assert_eq!(
            parse_entity_paste(&int_pos_nested).unwrap(),
            EntityPaste::BlockEntity {
                pos: Some([1, 2, 3]),
                nbt: nested_chest.clone(),
            }
        );

        let pos_array_stripped = Tag::compound([
            ("Pos", Tag::int_array([0, 1, 2])),
            ("BurnTime", Tag::int(5)),
        ]);
        assert_eq!(
            parse_entity_paste(&pos_array_stripped).unwrap(),
            EntityPaste::BlockEntity {
                pos: Some([0, 1, 2]),
                nbt: Tag::compound([("BurnTime", Tag::int(5))]),
            }
        );
    }

    #[test]
    fn parse_entity_paste_rejects_malformed_requests() {
        assert!(parse_entity_paste(&Tag::int(1)).is_err());
        assert!(
            parse_entity_paste(&Tag::compound([("NBT", Tag::string("not a compound"))])).is_err()
        );
        assert!(parse_entity_paste(&Tag::compound([("Task", Tag::string("x"))])).is_err());
        assert!(parse_entity_paste(&Tag::compound([("BlockPos", Tag::string("here"))])).is_err());
        assert!(
            parse_entity_paste(&Tag::compound([("BlockPos", Tag::int_array([1, 2]))])).is_err()
        );
        assert!(parse_entity_paste(&Tag::compound([("EntityId", Tag::string("many"))])).is_err());
        assert!(
            parse_entity_paste(&Tag::compound([
                ("EntityId", Tag::int(1)),
                ("Pos", Tag::list(vec![Tag::double(1.0), Tag::double(2.0)])),
            ]))
            .is_err()
        );
        assert!(
            parse_entity_paste(&Tag::compound([(
                "pos",
                Tag::list(vec![Tag::double(1.0), Tag::string("x"), Tag::double(3.0)])
            )]))
            .is_err()
        );
        assert!(
            parse_entity_paste(&Tag::compound([(
                "pos",
                Tag::list(vec![Tag::int(1), Tag::int(2)])
            )]))
            .is_err()
        );
        assert!(parse_entity_paste(&Tag::compound([("pos", Tag::string("pos"))])).is_err());
        // A malformed non-routing pos is ignored once BlockPos routes the request.
        let block_pos = Tag::compound([
            ("BlockPos", Tag::int_array([1, 2, 3])),
            ("pos", Tag::string("ignored")),
        ]);
        assert!(parse_entity_paste(&block_pos).is_ok());
    }

    #[test]
    fn parse_tweaks_paste_reads_shulker_aliases_and_keeps_the_whole_tag() {
        let tag = Tag::compound([
            ("stackableShulkers", Tag::byte(1)),
            ("stackableShulkersMax", Tag::int(128)),
            ("Other", Tag::int(5)),
        ]);
        let parsed = parse_tweaks_paste(&tag).unwrap();
        assert_eq!(parsed.stackable_shulkers, Some(true));
        assert_eq!(parsed.stackable_shulkers_count, Some(128));
        assert_eq!(parsed.extra, tag);

        let stacking = Tag::compound([
            ("stackingShulkers", Tag::int(0)),
            ("stackingShulkersMax", Tag::int(64)),
        ]);
        let parsed = parse_tweaks_paste(&stacking).unwrap();
        assert_eq!(parsed.stackable_shulkers, Some(false));
        assert_eq!(parsed.stackable_shulkers_count, Some(64));
        assert_eq!(parsed.extra, stacking);

        let underscored = Tag::compound([
            ("stackable_shulkers", Tag::byte(1)),
            ("stackable_shulkers_count", Tag::int(32)),
        ]);
        let parsed = parse_tweaks_paste(&underscored).unwrap();
        assert_eq!(parsed.stackable_shulkers, Some(true));
        assert_eq!(parsed.stackable_shulkers_count, Some(32));

        let empty = Tag::compound([("Other", Tag::string("value"))]);
        let parsed = parse_tweaks_paste(&empty).unwrap();
        assert_eq!(parsed.stackable_shulkers, None);
        assert_eq!(parsed.stackable_shulkers_count, None);
        assert_eq!(parsed.stackable_shulkers_fix, None);
        assert_eq!(parsed.extra, empty);

        let fix = Tag::compound([
            ("stackableShulkersFix", Tag::byte(0)),
            ("stackableShulkersMax", Tag::int(1)),
        ]);
        let parsed = parse_tweaks_paste(&fix).unwrap();
        assert_eq!(parsed.stackable_shulkers_fix, Some(false));
        assert_eq!(parsed.stackable_shulkers_count, Some(1));
        let underscored_fix = Tag::compound([("stackable_shulkers_fix", Tag::int(1))]);
        assert_eq!(
            parse_tweaks_paste(&underscored_fix)
                .unwrap()
                .stackable_shulkers_fix,
            Some(true)
        );

        let both = Tag::compound([
            ("stackableShulkers", Tag::byte(0)),
            ("stackingShulkers", Tag::byte(1)),
        ]);
        assert_eq!(
            parse_tweaks_paste(&both).unwrap().stackable_shulkers,
            Some(false)
        );

        assert!(parse_tweaks_paste(&Tag::int(1)).is_err());
        assert!(
            parse_tweaks_paste(&Tag::compound([("stackableShulkers", Tag::string("yes"))]))
                .is_err()
        );
        assert!(
            parse_tweaks_paste(&Tag::compound([(
                "stackableShulkersMax",
                Tag::string("many")
            )]))
            .is_err()
        );
    }
}
