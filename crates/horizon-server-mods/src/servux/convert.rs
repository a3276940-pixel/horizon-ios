//! Conversion of the non-litematic schematic formats Servux 0.6.1's file
//! transfer accepts into [`Litematic`]s the placement planner can use:
//!
//! - vanilla structure NBT (`size`, `palette`, `blocks` with `pos`/`state`/
//!   `nbt`, `entities`), as saved by a vanilla structure block;
//! - Sponge schematic v2/v3 (`Width`/`Height`/`Length`, `Palette`, `BlockData`
//!   or a v3 `Blocks` compound with `Palette`/`Data`, `BlockEntities`/
//!   `TileEntities` and `Entities`).
//!
//! Both become one region named `"Main"` at `[0, 0, 0]`, indexed in the
//! litematic order (`x` fastest, then `z`, then `y`).

use super::litematic::{BlockStateEntry, Litematic, LitematicMetadata, LitematicRegion};
use super::nbt::Tag;
use super::protocol::read_varint;

/// Converts a vanilla structure block NBT compound into a single-region
/// [`Litematic`]. Missing cells default to the palette's air entry (or an
/// added `minecraft:air` entry when the palette has none).
pub fn parse_vanilla_structure(root: &Tag) -> Result<Litematic, String> {
    if !matches!(root, Tag::Compound(_)) {
        return Err("vanilla structure root is not a compound".to_owned());
    }
    let size_tag = root
        .get("size")
        .ok_or_else(|| "vanilla structure is missing size".to_owned())?;
    let size = parse_xyz_i32(size_tag, "vanilla structure size")?;
    let count = checked_block_count(size, "vanilla structure")?;

    let palette_tag = root
        .get("palette")
        .ok_or_else(|| "vanilla structure is missing palette".to_owned())?;
    let mut palette = parse_vanilla_palette(palette_tag)?;
    let default_state = match palette.iter().position(|entry| is_air_name(&entry.name)) {
        Some(index) => index as u32,
        None => {
            palette.push(BlockStateEntry {
                name: "minecraft:air".to_owned(),
                properties: Vec::new(),
            });
            (palette.len() - 1) as u32
        }
    };
    let mut indices = vec![default_state; count];
    let mut tile_entities = Vec::new();
    if let Some(blocks) = root.get("blocks") {
        let blocks = blocks
            .as_list()
            .ok_or_else(|| "vanilla structure blocks is not a list".to_owned())?;
        for block in blocks {
            if !matches!(block, Tag::Compound(_)) {
                return Err("vanilla structure block is not a compound".to_owned());
            }
            let pos_tag = block
                .get("pos")
                .ok_or_else(|| "vanilla structure block is missing pos".to_owned())?;
            let pos = parse_xyz_i32(pos_tag, "vanilla structure block pos")?;
            let index = block_index(pos, size)
                .ok_or_else(|| format!("vanilla structure block {pos:?} is outside {size:?}"))?;
            let state = block.get("state").and_then(Tag::as_i32).ok_or_else(|| {
                "vanilla structure block state is missing or not an integer".to_owned()
            })?;
            if state < 0 || state as usize >= palette.len() {
                return Err(format!(
                    "vanilla structure block state {state} is outside the {} palette entries",
                    palette.len()
                ));
            }
            indices[index] = state as u32;
            if let Some(nbt) = block.get("nbt").or_else(|| block.get("NBT"))
                && matches!(nbt, Tag::Compound(_))
            {
                tile_entities.push(Tag::compound([
                    ("pos", Tag::int_array(pos.to_vec())),
                    ("nbt", nbt.clone()),
                ]));
            }
        }
    }
    let mut entities = Vec::new();
    if let Some(list) = root.get("entities") {
        let list = list
            .as_list()
            .ok_or_else(|| "vanilla structure entities is not a list".to_owned())?;
        for entity in list {
            if !matches!(entity, Tag::Compound(_)) {
                return Err("vanilla structure entity is not a compound".to_owned());
            }
            let pos_tag = entity
                .get("pos")
                .or_else(|| entity.get("Pos"))
                .ok_or_else(|| "vanilla structure entity is missing pos".to_owned())?;
            let pos = parse_xyz_f64(pos_tag, "vanilla structure entity pos")?;
            let nbt = match entity.get("nbt").or_else(|| entity.get("NBT")) {
                Some(tag) if matches!(tag, Tag::Compound(_)) => tag.clone(),
                Some(_) => {
                    return Err("vanilla structure entity nbt is not a compound".to_owned());
                }
                None => entity.clone(),
            };
            entities.push(Tag::compound([
                (
                    "pos",
                    Tag::list(pos.iter().map(|v| Tag::double(*v)).collect()),
                ),
                ("nbt", nbt),
            ]));
        }
    }
    let block_states = encode_block_states(&indices, palette.len())?;
    Ok(Litematic {
        metadata: LitematicMetadata {
            name: String::new(),
            author: String::new(),
            description: String::new(),
            enclosing_size: Some(size),
        },
        regions: vec![LitematicRegion {
            name: "Main".to_owned(),
            position: [0, 0, 0],
            size,
            palette,
            block_states,
            tile_entities,
            entities,
            pending_block_ticks: Vec::new(),
            pending_fluid_ticks: Vec::new(),
        }],
    })
}

/// Converts a Sponge schematic v2/v3 NBT compound into a single-region
/// [`Litematic`].
pub fn parse_sponge_schematic(root: &Tag) -> Result<Litematic, String> {
    if !matches!(root, Tag::Compound(_)) {
        return Err("sponge schematic root is not a compound".to_owned());
    }
    let width = required_positive(root, "Width")?;
    let height = required_positive(root, "Height")?;
    let length = required_positive(root, "Length")?;
    let size = [width, height, length];
    let count = checked_block_count(size, "sponge schematic")?;
    let blocks = match root.get("Blocks") {
        Some(tag) if matches!(tag, Tag::Compound(_)) => Some(tag),
        _ => None,
    };
    let palette_tag = blocks
        .and_then(|blocks| blocks.get("Palette"))
        .or_else(|| root.get("Palette"))
        .ok_or_else(|| "sponge schematic is missing Palette".to_owned())?;
    let palette = parse_sponge_palette(palette_tag)?;
    let data_tag = blocks
        .and_then(|blocks| blocks.get("Data"))
        .or_else(|| root.get("BlockData"))
        .ok_or_else(|| "sponge schematic is missing BlockData/Blocks.Data".to_owned())?;
    let indices = decode_sponge_indices(data_tag, count, palette.len())?;

    let mut tile_entities = Vec::new();
    for key in ["BlockEntities", "TileEntities"] {
        if let Some(list) = root.get(key) {
            let list = list
                .as_list()
                .ok_or_else(|| format!("sponge schematic {key} is not a list"))?;
            for entry in list {
                tile_entities.push(sponge_block_entity(entry)?);
            }
            break;
        }
    }
    let mut entities = Vec::new();
    if let Some(list) = root.get("Entities") {
        let list = list
            .as_list()
            .ok_or_else(|| "sponge schematic Entities is not a list".to_owned())?;
        for entry in list {
            entities.push(sponge_entity(entry)?);
        }
    }
    let block_states = encode_block_states(&indices, palette.len())?;
    Ok(Litematic {
        metadata: LitematicMetadata {
            name: String::new(),
            author: String::new(),
            description: String::new(),
            enclosing_size: Some(size),
        },
        regions: vec![LitematicRegion {
            name: "Main".to_owned(),
            position: [0, 0, 0],
            size,
            palette,
            block_states,
            tile_entities,
            entities,
            pending_block_ticks: Vec::new(),
            pending_fluid_ticks: Vec::new(),
        }],
    })
}

fn parse_vanilla_palette(tag: &Tag) -> Result<Vec<BlockStateEntry>, String> {
    let items = tag
        .as_list()
        .ok_or_else(|| "vanilla structure palette is not a list".to_owned())?;
    if items.is_empty() {
        return Err("vanilla structure palette is empty".to_owned());
    }
    let mut palette = Vec::with_capacity(items.len());
    for item in items {
        if !matches!(item, Tag::Compound(_)) {
            return Err("vanilla structure palette entry is not a compound".to_owned());
        }
        let name = item
            .get("Name")
            .and_then(Tag::as_str)
            .ok_or_else(|| "vanilla structure palette entry is missing Name".to_owned())?;
        let properties = parse_properties(item.get("Properties"))?;
        palette.push(BlockStateEntry {
            name: name.to_owned(),
            properties,
        });
    }
    Ok(palette)
}

fn parse_properties(tag: Option<&Tag>) -> Result<Vec<(String, String)>, String> {
    let Some(tag) = tag else {
        return Ok(Vec::new());
    };
    let Tag::Compound(entries) = tag else {
        return Err("palette properties is not a compound".to_owned());
    };
    let mut properties = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let value = value
            .as_str()
            .ok_or_else(|| format!("palette property {key:?} is not a string"))?;
        properties.push((key.clone(), value.to_owned()));
    }
    Ok(properties)
}

fn parse_sponge_palette(tag: &Tag) -> Result<Vec<BlockStateEntry>, String> {
    let Tag::Compound(entries) = tag else {
        return Err("sponge schematic Palette is not a compound".to_owned());
    };
    if entries.is_empty() {
        return Err("sponge schematic Palette is empty".to_owned());
    }
    let mut indexed = Vec::with_capacity(entries.len());
    let mut max_index = -1i32;
    for (state, index) in entries {
        let index = index
            .as_i32()
            .ok_or_else(|| format!("sponge palette index for {state:?} is not an integer"))?;
        if index < 0 {
            return Err(format!(
                "sponge palette index {index} for {state:?} is negative"
            ));
        }
        max_index = max_index.max(index);
        indexed.push((index as usize, parse_state_string(state)?));
    }
    let max_index = max_index as usize;
    if max_index >= 1_048_576 {
        return Err(format!("sponge palette index {max_index} is too large"));
    }
    let mut palette = vec![
        BlockStateEntry {
            name: "minecraft:air".to_owned(),
            properties: Vec::new(),
        };
        max_index + 1
    ];
    for (index, entry) in indexed {
        palette[index] = entry;
    }
    Ok(palette)
}

fn parse_state_string(text: &str) -> Result<BlockStateEntry, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("sponge palette has an empty block state".to_owned());
    }
    let Some(open) = text.find('[') else {
        return Ok(BlockStateEntry {
            name: text.to_owned(),
            properties: Vec::new(),
        });
    };
    let close = text
        .rfind(']')
        .filter(|close| *close > open)
        .ok_or_else(|| format!("sponge block state {text:?} has an unclosed ["))?;
    let name = text[..open].trim();
    if name.is_empty() {
        return Err(format!("sponge block state {text:?} has no block name"));
    }
    let mut properties = Vec::new();
    let inner = text[open + 1..close].trim();
    if !inner.is_empty() {
        for part in inner.split(',') {
            let (key, value) = part
                .split_once('=')
                .ok_or_else(|| format!("sponge block state {text:?} property {part:?} has no ="))?;
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() || value.is_empty() {
                return Err(format!(
                    "sponge block state {text:?} property {part:?} is incomplete"
                ));
            }
            properties.push((key.to_owned(), value.to_owned()));
        }
    }
    Ok(BlockStateEntry {
        name: name.to_owned(),
        properties,
    })
}

fn decode_sponge_indices(data: &Tag, count: usize, palette_len: usize) -> Result<Vec<u32>, String> {
    let Tag::ByteArray(bytes) = data else {
        return Err("sponge schematic block data is not a byte array".to_owned());
    };
    let mut indices = Vec::with_capacity(count);
    let mut pos = 0;
    while indices.len() < count {
        if pos >= bytes.len() {
            return Err(format!(
                "sponge schematic block data ended after {} of {count} blocks",
                indices.len()
            ));
        }
        let index = read_varint(bytes, &mut pos)
            .map_err(|e| format!("sponge schematic block data varint: {e}"))?;
        if index < 0 || index as usize >= palette_len {
            return Err(format!(
                "sponge palette index {index} is outside the {palette_len} palette entries"
            ));
        }
        indices.push(index as u32);
    }
    Ok(indices)
}

fn sponge_block_entity(entry: &Tag) -> Result<Tag, String> {
    if !matches!(entry, Tag::Compound(_)) {
        return Err("sponge schematic block entity is not a compound".to_owned());
    }
    let id = entry
        .get("Id")
        .or_else(|| entry.get("id"))
        .and_then(Tag::as_str);
    let data = entry
        .get("Data")
        .or_else(|| entry.get("data"))
        .or_else(|| entry.get("nbt"))
        .or_else(|| entry.get("NBT"));
    let Some(data) = data else {
        // A direct litematic v2 style entry (id + x/y/z + fields). Ensure the
        // NBT's lowercase `id` key exists when Sponge's `Id` gave it.
        let mut direct = entry.clone();
        if let (Some(id), Tag::Compound(entries)) = (id, &mut direct)
            && !entries.iter().any(|(key, _)| key.as_str() == "id")
        {
            entries.push(("id".to_owned(), Tag::string(id)));
        }
        return Ok(direct);
    };
    let Tag::Compound(entries) = data else {
        return Err("sponge schematic block entity Data is not a compound".to_owned());
    };
    let pos_tag = entry
        .get("Pos")
        .or_else(|| entry.get("pos"))
        .unwrap_or(entry);
    let pos = parse_xyz_i32(pos_tag, "sponge schematic block entity Pos")?;
    let mut data = entries.to_vec();
    if let Some(id) = id
        && !data.iter().any(|(key, _)| key.as_str() == "id")
    {
        data.push(("id".to_owned(), Tag::string(id)));
    }
    Ok(Tag::compound([
        ("pos", Tag::int_array(pos.to_vec())),
        ("nbt", Tag::Compound(data)),
    ]))
}

fn sponge_entity(entry: &Tag) -> Result<Tag, String> {
    if !matches!(entry, Tag::Compound(_)) {
        return Err("sponge schematic entity is not a compound".to_owned());
    }
    let id = entry
        .get("Id")
        .or_else(|| entry.get("id"))
        .and_then(Tag::as_str);
    let data = entry
        .get("Data")
        .or_else(|| entry.get("data"))
        .or_else(|| entry.get("nbt"))
        .or_else(|| entry.get("NBT"));
    let Some(data) = data else {
        // A direct entity entry: ensure its `id` is the lowercase NBT key.
        let mut direct = entry.clone();
        if let (Some(id), Tag::Compound(entries)) = (id, &mut direct)
            && !entries.iter().any(|(key, _)| key.as_str() == "id")
        {
            entries.push(("id".to_owned(), Tag::string(id)));
        }
        return Ok(direct);
    };
    let Tag::Compound(entries) = data else {
        return Err("sponge schematic entity Data is not a compound".to_owned());
    };
    let pos_tag = entry
        .get("Pos")
        .or_else(|| entry.get("pos"))
        .ok_or_else(|| "sponge schematic entity is missing Pos".to_owned())?;
    let pos = parse_xyz_f64(pos_tag, "sponge schematic entity Pos")?;
    let mut data = entries.to_vec();
    if let Some(id) = id
        && !data.iter().any(|(key, _)| key.as_str() == "id")
    {
        data.push(("id".to_owned(), Tag::string(id)));
    }
    Ok(Tag::compound([
        (
            "pos",
            Tag::list(pos.iter().map(|v| Tag::double(*v)).collect()),
        ),
        ("nbt", Tag::Compound(data)),
    ]))
}

fn required_positive(tag: &Tag, key: &str) -> Result<i32, String> {
    let value = tag
        .get(key)
        .and_then(Tag::as_i32)
        .ok_or_else(|| format!("sponge schematic is missing integer {key}"))?;
    if value <= 0 {
        return Err(format!(
            "sponge schematic {key} must be positive, got {value}"
        ));
    }
    Ok(value)
}

fn checked_block_count(size: [i32; 3], context: &str) -> Result<usize, String> {
    let mut count = 1usize;
    for &value in &size {
        if value <= 0 {
            return Err(format!("{context} has non-positive size {size:?}"));
        }
        count = count
            .checked_mul(value as usize)
            .ok_or_else(|| format!("{context} size {size:?} is too large"))?;
    }
    Ok(count)
}

fn block_index(pos: [i32; 3], size: [i32; 3]) -> Option<usize> {
    for axis in 0..3 {
        if pos[axis] < 0 || pos[axis] >= size[axis] {
            return None;
        }
    }
    Some(
        pos[0] as usize
            + (size[0] as usize) * (pos[2] as usize + (size[2] as usize) * pos[1] as usize),
    )
}

/// Encodes palette indices in Litematica's classic bit packing
/// (`bits = max(2, ceil(log2(palette_len)))` per value, `64 / bits` values
/// per long), which [`super::litematic::decode_block_states`] reads first.
fn encode_block_states(indices: &[u32], palette_len: usize) -> Result<Vec<i64>, String> {
    if palette_len == 0 {
        return Err("cannot encode block states for an empty palette".to_owned());
    }
    let max_index = palette_len - 1;
    let bits = (usize::BITS - max_index.leading_zeros()).max(2);
    if bits > 32 {
        return Err("block state palette is too large".to_owned());
    }
    let mask = (1u64 << bits) - 1;
    let per_long = (64 / bits) as usize;
    let mut longs = vec![0u64; indices.len().div_ceil(per_long)];
    for (index, &value) in indices.iter().enumerate() {
        if value as usize >= palette_len {
            return Err(format!(
                "palette index {value} is outside the {palette_len} palette entries"
            ));
        }
        let shift = ((index % per_long) as u32) * bits;
        longs[index / per_long] |= (u64::from(value) & mask) << shift;
    }
    Ok(longs.into_iter().map(|value| value as i64).collect())
}

fn parse_xyz_i32(tag: &Tag, context: &str) -> Result<[i32; 3], String> {
    parse_xyz_f64(tag, context).and_then(|values| {
        let mut out = [0i32; 3];
        for (axis, value) in values.into_iter().enumerate() {
            if !value.is_finite() || value.fract().abs() > f64::EPSILON {
                return Err(format!("{context} coordinate {value} is not an integer"));
            }
            out[axis] = i32::try_from(value as i64)
                .map_err(|_| format!("{context} coordinate {value} is out of range"))?;
        }
        Ok(out)
    })
}

fn parse_xyz_f64(tag: &Tag, context: &str) -> Result<[f64; 3], String> {
    match tag {
        Tag::List(items) if items.len() == 3 => {
            let mut out = [0.0; 3];
            for (axis, item) in items.iter().enumerate() {
                out[axis] = item
                    .as_f64()
                    .ok_or_else(|| format!("{context} coordinate {axis} is not a number"))?;
            }
            Ok(out)
        }
        Tag::IntArray(values) if values.len() == 3 => Ok([
            f64::from(values[0]),
            f64::from(values[1]),
            f64::from(values[2]),
        ]),
        Tag::LongArray(values) if values.len() == 3 => {
            Ok([values[0] as f64, values[1] as f64, values[2] as f64])
        }
        Tag::Compound(_) => {
            let mut out = [0.0; 3];
            for (axis, key) in ["x", "y", "z"].into_iter().enumerate() {
                out[axis] = tag
                    .get(key)
                    .and_then(Tag::as_f64)
                    .ok_or_else(|| format!("{context} is missing numeric {key}"))?;
            }
            Ok(out)
        }
        _ => Err(format!("{context} is not a position of three numbers")),
    }
}

fn is_air_name(name: &str) -> bool {
    matches!(
        name,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

#[cfg(test)]
mod tests {
    use super::super::litematic::PlaceSettings;
    use super::super::nbt::{parse_network_exact, write_network};
    use super::*;

    fn roundtrip(tag: &Tag) -> Tag {
        parse_network_exact(&write_network(tag)).unwrap()
    }

    fn xyz_ints(pos: [i32; 3]) -> Tag {
        Tag::list(vec![Tag::int(pos[0]), Tag::int(pos[1]), Tag::int(pos[2])])
    }

    fn xyz_doubles(pos: [f64; 3]) -> Tag {
        Tag::list(vec![
            Tag::double(pos[0]),
            Tag::double(pos[1]),
            Tag::double(pos[2]),
        ])
    }

    #[test]
    fn vanilla_structure_converts_blocks_palette_entities_and_tile_entities() {
        let root = Tag::compound([
            ("size", xyz_ints([2, 1, 1])),
            (
                "palette",
                Tag::list(vec![
                    Tag::compound([("Name", Tag::string("minecraft:stone"))]),
                    Tag::compound([
                        ("Name", Tag::string("minecraft:oak_stairs")),
                        (
                            "Properties",
                            Tag::compound([
                                ("facing", Tag::string("east")),
                                ("half", Tag::string("bottom")),
                            ]),
                        ),
                    ]),
                    Tag::compound([("Name", Tag::string("minecraft:chest"))]),
                ]),
            ),
            (
                "blocks",
                Tag::list(vec![
                    Tag::compound([("pos", xyz_ints([0, 0, 0])), ("state", Tag::int(1))]),
                    Tag::compound([
                        ("pos", xyz_ints([1, 0, 0])),
                        ("state", Tag::int(2)),
                        (
                            "nbt",
                            Tag::compound([
                                ("id", Tag::string("minecraft:chest")),
                                ("LootTable", Tag::string("minecraft:chests/simple_dungeon")),
                            ]),
                        ),
                    ]),
                ]),
            ),
            (
                "entities",
                Tag::list(vec![Tag::compound([
                    ("pos", xyz_doubles([0.5, 1.0, 0.5])),
                    (
                        "nbt",
                        Tag::compound([
                            ("id", Tag::string("minecraft:pig")),
                            ("Health", Tag::float(10.0)),
                        ]),
                    ),
                ])]),
            ),
        ]);
        let litematic = parse_vanilla_structure(&roundtrip(&root)).unwrap();
        assert_eq!(litematic.metadata.enclosing_size, Some([2, 1, 1]));
        let region = &litematic.regions[0];
        assert_eq!(region.name, "Main");
        assert_eq!(region.size, [2, 1, 1]);
        // The palette had no air entry: one was appended for unset cells.
        assert_eq!(region.palette.len(), 4);
        assert_eq!(region.palette[3].name, "minecraft:air");
        let placement = litematic.placement(&PlaceSettings::default());
        let names: Vec<&str> = placement
            .blocks
            .iter()
            .map(|block| block.state.name.as_str())
            .collect();
        assert_eq!(names, vec!["minecraft:oak_stairs", "minecraft:chest"]);
        assert_eq!(
            placement.blocks[0].state.properties,
            vec![
                ("facing".to_owned(), "east".to_owned()),
                ("half".to_owned(), "bottom".to_owned()),
            ]
        );
        assert_eq!(placement.blocks[0].pos, [0, 0, 0]);
        assert_eq!(placement.blocks[1].pos, [1, 0, 0]);
        assert_eq!(placement.block_entities.len(), 1);
        assert_eq!(placement.block_entities[0].0, [1, 0, 0]);
        assert_eq!(
            placement.block_entities[0]
                .1
                .get("LootTable")
                .and_then(Tag::as_str),
            Some("minecraft:chests/simple_dungeon")
        );
        assert_eq!(placement.entities.len(), 1);
        assert_eq!(placement.entities[0].0, [0.5, 1.0, 0.5]);
        assert_eq!(
            placement.entities[0].1.get("id").and_then(Tag::as_str),
            Some("minecraft:pig")
        );
    }

    #[test]
    fn sponge_v2_and_v3_convert_varint_indices_palette_properties_and_entities() {
        // v2: root Palette/BlockData/TileEntities/Entities.
        let v2 = Tag::compound([
            ("Width", Tag::short(2)),
            ("Height", Tag::short(1)),
            ("Length", Tag::short(1)),
            (
                "Palette",
                Tag::compound([
                    ("minecraft:air", Tag::int(0)),
                    (
                        "minecraft:oak_stairs[facing=north,half=bottom]",
                        Tag::int(1),
                    ),
                ]),
            ),
            // Two indices: 0 then 1.
            ("BlockData", Tag::byte_array(vec![0u8, 1])),
            (
                "TileEntities",
                Tag::list(vec![Tag::compound([
                    ("Id", Tag::string("minecraft:chest")),
                    ("Pos", Tag::int_array([1, 0, 0])),
                    (
                        "Data",
                        Tag::compound([("LootTable", Tag::string("minecraft:chests/village"))]),
                    ),
                ])]),
            ),
            (
                "Entities",
                Tag::list(vec![Tag::compound([
                    ("Id", Tag::string("minecraft:pig")),
                    ("Pos", xyz_doubles([1.5, 2.0, 3.5])),
                    ("Data", Tag::compound([("Health", Tag::float(8.0))])),
                ])]),
            ),
        ]);
        let litematic = parse_sponge_schematic(&roundtrip(&v2)).unwrap();
        let placement = litematic.placement(&PlaceSettings::default());
        let names: Vec<&str> = placement
            .blocks
            .iter()
            .map(|block| block.state.name.as_str())
            .collect();
        assert_eq!(names, vec!["minecraft:oak_stairs"]);
        assert_eq!(placement.blocks[0].pos, [1, 0, 0]);
        assert_eq!(
            placement.blocks[0].state.properties,
            vec![
                ("facing".to_owned(), "north".to_owned()),
                ("half".to_owned(), "bottom".to_owned()),
            ]
        );
        assert_eq!(placement.block_entities.len(), 1);
        assert_eq!(placement.block_entities[0].0, [1, 0, 0]);
        assert_eq!(
            placement.block_entities[0]
                .1
                .get("id")
                .and_then(Tag::as_str),
            Some("minecraft:chest")
        );
        assert_eq!(placement.entities.len(), 1);
        assert_eq!(placement.entities[0].0, [1.5, 2.0, 3.5]);
        assert_eq!(
            placement.entities[0].1.get("id").and_then(Tag::as_str),
            Some("minecraft:pig")
        );

        // v3: Blocks {Palette, Data}, BlockEntities, and a multi-byte varint
        // palette index (130 = 0x82 0x01).
        let v3 = Tag::compound([
            ("Width", Tag::int(2)),
            ("Height", Tag::int(1)),
            ("Length", Tag::int(1)),
            (
                "Blocks",
                Tag::compound([
                    (
                        "Palette",
                        Tag::compound([
                            ("minecraft:stone", Tag::int(0)),
                            ("minecraft:diamond_block", Tag::int(130)),
                        ]),
                    ),
                    ("Data", Tag::byte_array(vec![0x82u8, 0x01, 0x00])),
                ]),
            ),
            (
                "BlockEntities",
                Tag::list(vec![Tag::compound([
                    ("Id", Tag::string("minecraft:sign")),
                    ("Pos", Tag::int_array([1, 0, 0])),
                    ("Data", Tag::compound([("Text1", Tag::string("hello"))])),
                ])]),
            ),
        ]);
        let litematic = parse_sponge_schematic(&roundtrip(&v3)).unwrap();
        let placement = litematic.placement(&PlaceSettings::default());
        let names: Vec<&str> = placement
            .blocks
            .iter()
            .map(|block| block.state.name.as_str())
            .collect();
        assert_eq!(names, vec!["minecraft:diamond_block", "minecraft:stone"]);
        assert_eq!(placement.blocks[0].pos, [0, 0, 0]);
        assert_eq!(placement.blocks[1].pos, [1, 0, 0]);
        assert_eq!(placement.block_entities.len(), 1);
        assert_eq!(placement.block_entities[0].0, [1, 0, 0]);
        assert_eq!(
            placement.block_entities[0]
                .1
                .get("id")
                .and_then(Tag::as_str),
            Some("minecraft:sign")
        );
    }

    #[test]
    fn conversions_reject_malformed_dimensions_palettes_and_block_data() {
        assert!(parse_vanilla_structure(&Tag::int(1)).is_err());
        assert!(parse_vanilla_structure(&Tag::compound(Vec::<(String, Tag)>::new())).is_err());
        let bad_size = Tag::compound([
            ("size", xyz_ints([0, 1, 1])),
            (
                "palette",
                Tag::list(vec![Tag::compound([(
                    "Name",
                    Tag::string("minecraft:stone"),
                )])]),
            ),
        ]);
        assert!(parse_vanilla_structure(&bad_size).is_err());
        let bad_state = Tag::compound([
            ("size", xyz_ints([1, 1, 1])),
            (
                "palette",
                Tag::list(vec![Tag::compound([(
                    "Name",
                    Tag::string("minecraft:stone"),
                )])]),
            ),
            (
                "blocks",
                Tag::list(vec![Tag::compound([
                    ("pos", xyz_ints([0, 0, 0])),
                    // The palette starts with one entry; the parser appends an
                    // air entry for unset cells, so 2 is the first out-of-range
                    // index in the final two-entry palette.
                    ("state", Tag::int(2)),
                ])]),
            ),
        ]);
        assert!(parse_vanilla_structure(&bad_state).is_err());
        let malformed_block = |block: Tag| {
            parse_vanilla_structure(&Tag::compound([
                ("size", xyz_ints([1, 1, 1])),
                (
                    "palette",
                    Tag::list(vec![Tag::compound([(
                        "Name",
                        Tag::string("minecraft:stone"),
                    )])]),
                ),
                ("blocks", Tag::list(vec![block])),
            ]))
            .is_err()
        };
        // A block missing its state, with a non-integer state, with a malformed
        // pos, or placed outside the structure's size is rejected.
        assert!(malformed_block(Tag::compound([(
            "pos",
            xyz_ints([0, 0, 0])
        )])));
        assert!(malformed_block(Tag::compound([
            ("pos", xyz_ints([0, 0, 0])),
            ("state", Tag::string("0")),
        ])));
        assert!(malformed_block(Tag::compound([
            ("pos", Tag::list(vec![Tag::int(0), Tag::int(0)])),
            ("state", Tag::int(0)),
        ])));
        assert!(malformed_block(Tag::compound([
            ("pos", xyz_ints([1, 0, 0])),
            ("state", Tag::int(0)),
        ])));
        assert!(
            parse_vanilla_structure(&Tag::compound([
                ("size", xyz_ints([1, 1, 1])),
                (
                    "palette",
                    Tag::list(vec![Tag::compound([(
                        "Name",
                        Tag::string("minecraft:stone")
                    )])]),
                ),
                ("blocks", Tag::int(1)),
            ]))
            .is_err()
        );

        assert!(parse_sponge_schematic(&Tag::int(1)).is_err());
        let sponge = |palette: Tag, data: Tag| {
            Tag::compound([
                ("Width", Tag::int(2)),
                ("Height", Tag::int(1)),
                ("Length", Tag::int(1)),
                ("Palette", palette),
                ("BlockData", data),
            ])
        };
        let stone = || Tag::compound([("minecraft:stone", Tag::int(0))]);
        assert!(
            parse_sponge_schematic(&roundtrip(&sponge(stone(), Tag::byte_array(vec![0u8, 0]))))
                .is_ok()
        );
        assert!(
            parse_sponge_schematic(&roundtrip(&sponge(stone(), Tag::byte_array(vec![0u8]))))
                .is_err()
        );
        assert!(
            parse_sponge_schematic(&roundtrip(&sponge(stone(), Tag::byte_array(vec![2u8, 0]))))
                .is_err()
        );
        assert!(
            parse_sponge_schematic(&roundtrip(&sponge(
                Tag::compound([("minecraft:stone", Tag::int(-1))]),
                Tag::byte_array(vec![0u8, 0]),
            )))
            .is_err()
        );
        let bad_properties = sponge(
            Tag::compound([("minecraft:oak_stairs[facing]", Tag::int(0))]),
            Tag::byte_array(vec![0u8, 0]),
        );
        assert!(parse_sponge_schematic(&bad_properties).is_err());
    }
}
