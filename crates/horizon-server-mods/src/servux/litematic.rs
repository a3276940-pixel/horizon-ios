//! Pure parser and placement planner for Litematica's `.litematic` NBT format.
//!
//! A litematic root compound carries `Metadata` (`Name`, `Author`, `Description` strings and
//! an optional `EnclosingSize` `{x, y, z}` compound) and `Regions`, a compound of named
//! regions. Each region stores its minimum corner `Position` `{x, y, z}`, its positive
//! `Size` `{x, y, z}`, a `BlockStatePalette` list of `{Name, Properties}` compounds, a
//! `BlockStates` long array of palette indices, and optional `TileEntities`, `Entities`,
//! `PendingBlockTicks` and `PendingFluidTicks` lists. A signed `Size` is normalized to a
//! positive extent at its minimum corner; a zero size component is rejected.
//!
//! Block states are indexed `index = x + size_x * (z + size_z * y)` (`x` fastest, then `z`,
//! then `y`), matching Litematica's `LitematicaBitArray` traversal order. A missing or empty
//! `BlockStates` array means every cell uses palette index 0 when the palette is non-empty.
//! Two bit packings are accepted by [`decode_block_states`]: Litematica's classic packing
//! (`bits = max(2, ceil(log2(palette_len)))`, `64 / bits` values per long, each value at a
//! multiple of `bits`) and the compact continuous bit stream where a value may straddle two
//! longs (`long_index = i * bits >> 6`, combining the next long when `offset + bits > 64`).
//! The classic packing is tried first; if any decoded index is out of range for the palette,
//! the compact packing is tried, and if that also produces an out-of-range index (or the
//! array is too short) the decode fails.
//!
//! Placement ([`Litematic::placement`]) takes each region cell's raw schematic point
//! `region.position + [x, y, z]`, applies the mirror and then the clockwise rotation to the
//! horizontal `(x, z)` coordinates around the schematic origin (`Clockwise90`: `(x, z) ->
//! (-z, x)`, `180`: `(-x, -z)`, `270`: `(z, -x)`; `LeftRight` mirror: `(x, -z)`,
//! `FrontBack`: `(-x, z)`), then adds `settings.origin`; `y` only gets the region offset and
//! the origin. Blocks named `minecraft:air`, `minecraft:cave_air` or `minecraft:void_air`
//! are skipped unless `PlaceSettings::replace` is `ReplaceMode::All`; `minecraft:structure_void`
//! is always skipped. Blocks are always resolved from
//! an explicitly present palette entry: a missing/empty palette, a non-positive region size
//! or an undecodable block array contributes no blocks, and out-of-range palette indices are
//! never replaced by a synthetic state.
//!
//! Tile-entity and entity positions are relative to their region's minimum corner: the same
//! `region.position + pos` point goes through the same mirror, rotation and origin transform.
//! Tile-entity `pos`/`Pos` accepts a list of three numbers or an `IntArray`; entity `pos`/
//! `Pos` accepts a list of three numbers (`Double`s for fractional positions). The returned
//! tile-entity block position is `[floor(x), floor(y), floor(z)]` of the transformed point
//! (exact for integral tile-entity offsets); entity positions keep their exact transformed
//! `f64` coordinates so fractional spawn positions survive the transform. The accompanying
//! NBT is the entry's nested `nbt` compound if present (its `x`/`y`/`z` left untouched for
//! the glue to set) and otherwise the whole entry compound.

use super::nbt::Tag;
use std::collections::HashSet;

/// A parsed `.litematic`: its metadata and its regions in file order.
#[derive(Clone, Debug, PartialEq)]
pub struct Litematic {
    pub metadata: LitematicMetadata,
    pub regions: Vec<LitematicRegion>,
}

/// The schematic metadata Servux and Litematica care about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LitematicMetadata {
    pub name: String,
    pub author: String,
    pub description: String,
    pub enclosing_size: Option<[i32; 3]>,
}

/// One block state of a region's palette: the block id and its state properties in the
/// order they appeared in the litematic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockStateEntry {
    pub name: String,
    pub properties: Vec<(String, String)>,
}

/// One region of a litematic, with its palette and raw block-state long array.
/// `position` and `size` are normalized (a signed `Size` in the file is
/// turned into a positive extent starting at the normalized minimum corner).
#[derive(Clone, Debug, PartialEq)]
pub struct LitematicRegion {
    pub name: String,
    pub position: [i32; 3],
    pub size: [i32; 3],
    pub palette: Vec<BlockStateEntry>,
    pub block_states: Vec<i64>,
    pub tile_entities: Vec<Tag>,
    pub entities: Vec<Tag>,
    pub pending_block_ticks: Vec<Tag>,
    pub pending_fluid_ticks: Vec<Tag>,
}

impl LitematicRegion {
    /// Number of cells in the region (`size_x * size_y * size_z`), or `None` when a size
    /// component is non-positive or the product overflows `usize`.
    pub fn block_count(&self) -> Option<usize> {
        region_block_count(self.size)
    }
}

/// Clockwise rotation around the vertical axis, as Litematica's `Rotation` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Clockwise90,
    Clockwise180,
    Clockwise270,
}

impl Rotation {
    /// The rotation in clockwise quarter turns (`0..=3`).
    pub fn quarter_turns(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Clockwise90 => 1,
            Self::Clockwise180 => 2,
            Self::Clockwise270 => 3,
        }
    }
}

/// Mirror across a horizontal axis, as Litematica's `Mirror` enum: `LeftRight` flips `z`
/// (`(x, -z)`) and `FrontBack` flips `x` (`(-x, z)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirror {
    None,
    LeftRight,
    FrontBack,
}

/// What a paste does with the world blocks already at a target position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplaceMode {
    /// `none`: only place into air; skip any position whose world block is not air.
    None,
    /// `with_non_air`: skip schematic air and overwrite existing world blocks.
    #[default]
    WithNonAir,
    /// `all`: place every schematic cell, schematic air included.
    All,
}

/// Litematica's `PasteLayerBehavior`: whether the placement is limited to a
/// render-layer range (`RENDERED_ONLY`) or pasted whole (`ALL`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteLayerBehavior {
    #[default]
    All,
    RenderedOnly,
}

impl PasteLayerBehavior {
    /// Parses the `PasteLayerBehavior` name, case-insensitively.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_uppercase().as_str() {
            "ALL" => Some(Self::All),
            "RENDERED_ONLY" => Some(Self::RenderedOnly),
            _ => None,
        }
    }
}

/// The axis a `RenderLayerRange` filters on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayerAxis {
    X,
    #[default]
    Y,
    Z,
}

impl LayerAxis {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    /// The coordinate of `pos` this axis tests.
    pub fn coordinate(self, pos: [i32; 3]) -> i32 {
        match self {
            Self::X => pos[0],
            Self::Y => pos[1],
            Self::Z => pos[2],
        }
    }
}

/// Litematica's `RenderLayerRange`: an inclusive coordinate range on `axis`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderLayerRange {
    pub axis: LayerAxis,
    pub min: i32,
    pub max: i32,
}

impl RenderLayerRange {
    /// The world coordinate bound of the `all`/`all_above`/`all_below` modes.
    pub const LIMIT: i32 = 30_000_000;

    /// Parses a `RenderLayerRange` compound. A non-compound tag (older paste
    /// fixtures use the string `"everything"`) or an unknown mode yields
    /// `None`, which disables the range filter.
    pub fn parse(tag: &Tag) -> Option<Self> {
        if !matches!(tag, Tag::Compound(_)) {
            return None;
        }
        let mode = tag.get("mode")?.as_str()?.trim().to_ascii_lowercase();
        let axis = tag
            .get("axis")
            .and_then(Tag::as_str)
            .and_then(LayerAxis::parse)
            .unwrap_or_default();
        let int = |key: &str| tag.get(key).and_then(Tag::as_i32);
        let (min, max) = match mode.as_str() {
            "all" => (-Self::LIMIT, Self::LIMIT),
            "single_layer" => {
                let value = int("layer_single").unwrap_or(0);
                (value, value)
            }
            "layer_range" => (
                int("layer_range_min").unwrap_or(0),
                int("layer_range_max").unwrap_or(0),
            ),
            "all_above" => (int("layer_above").unwrap_or(0), Self::LIMIT),
            "all_below" => (-Self::LIMIT, int("layer_below").unwrap_or(0)),
            _ => return None,
        };
        Some(Self { axis, min, max })
    }

    /// Whether `pos`'s coordinate on `axis` is inside the inclusive range.
    pub fn contains(&self, pos: [i32; 3]) -> bool {
        let value = self.axis.coordinate(pos);
        (self.min..=self.max).contains(&value)
    }

    /// Whether the floor of `point` is inside the range.
    pub fn contains_point(&self, point: [f64; 3]) -> bool {
        self.contains(floor_pos(point))
    }
}

/// A `SubRegions` entry for one region: where it sits in the schematic and
/// how it is transformed and filtered in the placement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubRegionSettings {
    /// `Name`: the subregion's display name, when present.
    pub name: Option<String>,
    /// `Pos`: the region's schematic position (replaces the region's own
    /// `Position` when present; relative to the schematic origin).
    pub position: Option<[i32; 3]>,
    pub rotation: Rotation,
    pub mirror: Mirror,
    /// `Enabled` (default true): false skips the whole region.
    pub enabled: bool,
    /// `IgnoreEntities` (default false): true skips block entities and entities.
    pub ignore_entities: bool,
}

impl Default for SubRegionSettings {
    fn default() -> Self {
        Self {
            name: None,
            position: None,
            rotation: Rotation::None,
            mirror: Mirror::None,
            enabled: true,
            ignore_entities: false,
        }
    }
}

/// `SubRegions` entries by region name (a `BTreeMap` for deterministic order).
pub type SubRegions = std::collections::BTreeMap<String, SubRegionSettings>;

/// Where and how a schematic is pasted into the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceSettings {
    pub origin: [i32; 3],
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub replace: ReplaceMode,
    pub paste_layer_behavior: PasteLayerBehavior,
    pub render_layer_range: Option<RenderLayerRange>,
    pub sub_regions: SubRegions,
    /// Litematica/Servux fix flags; all default to true.
    pub fix_rail_rotations: bool,
    pub fix_stairs_mirror: bool,
    pub fix_chest_mirror: bool,
}

impl Default for PlaceSettings {
    fn default() -> Self {
        Self {
            origin: [0, 0, 0],
            rotation: Rotation::None,
            mirror: Mirror::None,
            replace: ReplaceMode::WithNonAir,
            paste_layer_behavior: PasteLayerBehavior::All,
            render_layer_range: None,
            sub_regions: SubRegions::new(),
            fix_rail_rotations: true,
            fix_stairs_mirror: true,
            fix_chest_mirror: true,
        }
    }
}

/// The block-state paste fixes selected by a [`PlaceSettings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateFixes {
    pub fix_rail_rotations: bool,
    pub fix_stairs_mirror: bool,
    pub fix_chest_mirror: bool,
}

impl Default for StateFixes {
    fn default() -> Self {
        Self {
            fix_rail_rotations: true,
            fix_stairs_mirror: true,
            fix_chest_mirror: true,
        }
    }
}

impl StateFixes {
    fn from_settings(settings: &PlaceSettings) -> Self {
        Self {
            fix_rail_rotations: settings.fix_rail_rotations,
            fix_stairs_mirror: settings.fix_stairs_mirror,
            fix_chest_mirror: settings.fix_chest_mirror,
        }
    }
}

impl PlaceSettings {
    /// Applies this placement's mirror, then its clockwise rotation (around the schematic
    /// origin), then its origin offset to a raw schematic point. `y` is only offset by the
    /// origin; mirror and rotation act on `(x, z)`.
    pub fn transform_point(&self, raw: [f64; 3]) -> [f64; 3] {
        let (x, z) = transform_xz(raw[0], raw[2], self.rotation, self.mirror);
        [
            x + f64::from(self.origin[0]),
            raw[1] + f64::from(self.origin[1]),
            z + f64::from(self.origin[2]),
        ]
    }

    /// The active render-layer filter, if any: only `RENDERED_ONLY` with a
    /// parsed `RenderLayerRange` filters.
    pub fn layer_range(&self) -> Option<RenderLayerRange> {
        if self.paste_layer_behavior == PasteLayerBehavior::RenderedOnly {
            self.render_layer_range
        } else {
            None
        }
    }

    /// Transforms a region-local point through the placement transform, then
    /// the subregion transform, and adds the subregion position (the region's
    /// own `Position` when `Pos` is absent) through the placement transform
    /// and the placement origin.
    pub fn transform_local_point(
        &self,
        region_position: [i32; 3],
        sub: &SubRegionSettings,
        local: [f64; 3],
    ) -> [f64; 3] {
        let (x, z) = transform_xz(local[0], local[2], self.rotation, self.mirror);
        let (x, z) = transform_xz(x, z, sub.rotation, sub.mirror);
        let position = sub.position.unwrap_or(region_position);
        let (px, pz) = transform_xz(
            f64::from(position[0]),
            f64::from(position[2]),
            self.rotation,
            self.mirror,
        );
        [
            x + px + f64::from(self.origin[0]),
            local[1] + f64::from(position[1]) + f64::from(self.origin[1]),
            z + pz + f64::from(self.origin[2]),
        ]
    }

    /// The combined block-state transform of the placement and a subregion:
    /// the placement mirror, then the subregion mirror (left/right and
    /// front/back swapped when the placement rotation is 90/270 degrees), and
    /// the combined rotation.
    pub fn state_transform(&self, sub: &SubRegionSettings) -> (Rotation, Mirror) {
        combine_state_transform(self.rotation, self.mirror, sub.rotation, sub.mirror)
    }
}

/// Combines a placement mirror+rotation with a subregion mirror+rotation as
/// one `(rotation, mirror)` pair applied by [`transform_state`] (mirror
/// first, then rotation).
fn combine_state_transform(
    placement_rotation: Rotation,
    placement_mirror: Mirror,
    sub_rotation: Rotation,
    sub_mirror: Mirror,
) -> (Rotation, Mirror) {
    let quarter_turns = (placement_rotation.quarter_turns() + sub_rotation.quarter_turns()) % 4;
    // The subregion mirror is in the placement-rotated frame: a quarter turn
    // swaps the left/right and front/back axes.
    let sub_mirror = if matches!(
        placement_rotation,
        Rotation::Clockwise90 | Rotation::Clockwise270
    ) {
        swap_mirror_axes(sub_mirror)
    } else {
        sub_mirror
    };
    let p = mirror_signs(placement_mirror);
    let s = mirror_signs(sub_mirror);
    let (mirror, extra) = match (s.0 * p.0, s.1 * p.1) {
        (1, 1) => (Mirror::None, 0),
        (1, -1) => (Mirror::LeftRight, 0),
        (-1, 1) => (Mirror::FrontBack, 0),
        _ => (Mirror::None, 2),
    };
    (
        rotation_from_quarter_turns((quarter_turns + extra) % 4),
        mirror,
    )
}

fn swap_mirror_axes(mirror: Mirror) -> Mirror {
    match mirror {
        Mirror::None => Mirror::None,
        Mirror::LeftRight => Mirror::FrontBack,
        Mirror::FrontBack => Mirror::LeftRight,
    }
}

/// The `(x, z)` sign flips of a horizontal mirror: `(1, 1)` none, `(1, -1)`
/// left/right (flips z), `(-1, 1)` front/back (flips x).
fn mirror_signs(mirror: Mirror) -> (i32, i32) {
    match mirror {
        Mirror::None => (1, 1),
        Mirror::LeftRight => (1, -1),
        Mirror::FrontBack => (-1, 1),
    }
}

fn rotation_from_quarter_turns(quarter_turns: u8) -> Rotation {
    match quarter_turns % 4 {
        0 => Rotation::None,
        1 => Rotation::Clockwise90,
        2 => Rotation::Clockwise180,
        _ => Rotation::Clockwise270,
    }
}

/// One block of a placement: its absolute world position and its transformed block state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementBlock {
    pub pos: [i32; 3],
    pub state: BlockStateEntry,
}

/// The result of applying [`PlaceSettings`] to a [`Litematic`].
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// Blocks in region order, each region's cells in block-state index order (`x` fastest,
    /// `z` next, `y` slowest), filtered by the replace mode, render-layer range and subregion
    /// flags.
    pub blocks: Vec<PlacementBlock>,
    /// `(absolute block position, NBT)` for each tile entity with a readable `pos`/`Pos`.
    /// The NBT is the entry's nested `nbt` compound when present, else the whole entry;
    /// any `x`/`y`/`z` in it are left for the glue to set.
    pub block_entities: Vec<([i32; 3], Tag)>,
    /// `(absolute position, NBT)` for each entity with a readable `pos`/`Pos`. The position
    /// is the exact transformed `f64` `region.position + pos` point (mirrored, rotated and
    /// offset by the origin), not floored; the NBT is the entry's nested `nbt` compound when
    /// present, else the whole entry.
    pub entities: Vec<([f64; 3], Tag)>,
}

/// Parses a litematic root compound into [`Litematic`].
pub fn parse_litematic(root: &Tag) -> Result<Litematic, String> {
    if !matches!(root, Tag::Compound(_)) {
        return Err("litematic root is not a compound".to_owned());
    }
    let metadata = parse_metadata(root.get("Metadata"))?;
    let Some(regions_tag) = root.get("Regions") else {
        return Err("litematic is missing Regions".to_owned());
    };
    let Tag::Compound(region_entries) = regions_tag else {
        return Err("litematic Regions is not a compound".to_owned());
    };
    let mut regions = Vec::with_capacity(region_entries.len());
    for (name, region_tag) in region_entries {
        regions.push(parse_region(name, region_tag)?);
    }
    Ok(Litematic { metadata, regions })
}

fn parse_metadata(tag: Option<&Tag>) -> Result<LitematicMetadata, String> {
    let Some(tag) = tag else {
        return Ok(LitematicMetadata {
            name: String::new(),
            author: String::new(),
            description: String::new(),
            enclosing_size: None,
        });
    };
    if !matches!(tag, Tag::Compound(_)) {
        return Err("litematic Metadata is not a compound".to_owned());
    }
    let name = optional_string(tag, "Name", "Metadata")?;
    let author = optional_string(tag, "Author", "Metadata")?;
    let description = optional_string(tag, "Description", "Metadata")?;
    let enclosing_size = match tag.get("EnclosingSize") {
        None => None,
        Some(size) => Some(read_xyz_compound(size, "Metadata.EnclosingSize")?),
    };
    Ok(LitematicMetadata {
        name,
        author,
        description,
        enclosing_size,
    })
}

fn optional_string(tag: &Tag, key: &str, context: &str) -> Result<String, String> {
    match tag.get(key) {
        None => Ok(String::new()),
        Some(Tag::String(value)) => Ok(value.clone()),
        Some(_) => Err(format!("litematic {context}.{key} is not a string")),
    }
}

fn read_xyz_compound(tag: &Tag, context: &str) -> Result<[i32; 3], String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err(format!("litematic {context} is not a compound"));
    }
    let mut values = [0i32; 3];
    for (index, key) in ["x", "y", "z"].into_iter().enumerate() {
        let Some(value) = tag.get(key) else {
            return Err(format!("litematic {context} is missing {key}"));
        };
        let Some(value) = value.as_i32() else {
            return Err(format!("litematic {context}.{key} is not an integer"));
        };
        values[index] = value;
    }
    Ok(values)
}

fn parse_region(name: &str, tag: &Tag) -> Result<LitematicRegion, String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err(format!("litematic region {name:?} is not a compound"));
    }
    let Some(position_tag) = tag.get("Position") else {
        return Err(format!("litematic region {name:?} is missing Position"));
    };
    let position = read_xyz_compound(position_tag, &format!("region {name:?} Position"))?;
    let Some(size_tag) = tag.get("Size") else {
        return Err(format!("litematic region {name:?} is missing Size"));
    };
    let raw_size = read_xyz_compound(size_tag, &format!("region {name:?} Size"))?;
    let (position, size) = normalize_region(position, raw_size).map_err(|reason| {
        format!("litematic region {name:?} has invalid size {raw_size:?}: {reason}")
    })?;
    let palette = parse_palette(tag, name)?;
    let block_states = match tag.get("BlockStates") {
        None => Vec::new(),
        Some(Tag::LongArray(values)) => values.to_vec(),
        Some(_) => {
            return Err(format!(
                "litematic region {name:?} BlockStates is not a LongArray"
            ));
        }
    };
    let tile_entities = parse_compound_list(tag, "TileEntities", name)?;
    let entities = parse_compound_list(tag, "Entities", name)?;
    let pending_block_ticks = parse_compound_list(tag, "PendingBlockTicks", name)?;
    let pending_fluid_ticks = parse_compound_list(tag, "PendingFluidTicks", name)?;
    Ok(LitematicRegion {
        name: name.to_owned(),
        position,
        size,
        palette,
        block_states,
        tile_entities,
        entities,
        pending_block_ticks,
        pending_fluid_ticks,
    })
}

/// Normalizes a region's `Position` and possibly signed `Size`: a positive
/// size spans `position .. position + size - 1`; a negative size of `-n`
/// spans the `n` cells ending at `position` (`position - n + 1 ..= position`),
/// so the returned position is the minimum corner and the returned size is
/// positive. A zero size component is still invalid.
fn normalize_region(
    position: [i32; 3],
    raw_size: [i32; 3],
) -> Result<([i32; 3], [i32; 3]), &'static str> {
    let mut min = position;
    let mut size = [0i32; 3];
    for axis in 0..3 {
        let value = raw_size[axis];
        if value == 0 {
            return Err("a size component is zero");
        }
        if value > 0 {
            size[axis] = value;
        } else {
            let extent = value.checked_neg().ok_or("size overflows")?;
            min[axis] = position[axis]
                .checked_add(value)
                .and_then(|v| v.checked_add(1))
                .ok_or("size overflows")?;
            size[axis] = extent;
        }
    }
    Ok((min, size))
}

fn parse_palette(tag: &Tag, region: &str) -> Result<Vec<BlockStateEntry>, String> {
    let Some(palette_tag) = tag.get("BlockStatePalette") else {
        return Err(format!(
            "litematic region {region:?} is missing BlockStatePalette"
        ));
    };
    let Some(items) = palette_tag.as_list() else {
        return Err(format!(
            "litematic region {region:?} BlockStatePalette is not a list"
        ));
    };
    let mut palette = Vec::with_capacity(items.len());
    for item in items {
        if !matches!(item, Tag::Compound(_)) {
            return Err(format!(
                "litematic region {region:?} has a non-compound palette entry"
            ));
        }
        let Some(name) = item.get("Name") else {
            return Err(format!(
                "litematic region {region:?} palette entry is missing Name"
            ));
        };
        let Some(name) = name.as_str() else {
            return Err(format!(
                "litematic region {region:?} palette entry Name is not a string"
            ));
        };
        let properties = match item.get("Properties") {
            None => Vec::new(),
            Some(Tag::Compound(entries)) => {
                let mut properties = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    let Some(value) = value.as_str() else {
                        return Err(format!(
                            "litematic region {region:?} palette property {key:?} is not a string"
                        ));
                    };
                    properties.push((key.clone(), value.to_owned()));
                }
                properties
            }
            Some(_) => {
                return Err(format!(
                    "litematic region {region:?} palette entry Properties is not a compound"
                ));
            }
        };
        palette.push(BlockStateEntry {
            name: name.to_owned(),
            properties,
        });
    }
    Ok(palette)
}

fn parse_compound_list(tag: &Tag, key: &str, region: &str) -> Result<Vec<Tag>, String> {
    let Some(list) = tag.get(key) else {
        return Ok(Vec::new());
    };
    let Some(items) = list.as_list() else {
        return Err(format!("litematic region {region:?} {key} is not a list"));
    };
    if items.iter().any(|item| !matches!(item, Tag::Compound(_))) {
        return Err(format!(
            "litematic region {region:?} {key} has a non-compound entry"
        ));
    }
    Ok(items.to_vec())
}

/// Decodes `count` palette indices from `longs`, accepting both Litematica's classic
/// packing and the compact continuous bit stream. See the module docs for the two layouts.
pub fn decode_block_states(
    longs: &[i64],
    palette_len: usize,
    count: usize,
) -> Result<Vec<u32>, String> {
    if count == 0 {
        return Ok(Vec::new());
    }
    if palette_len == 0 {
        return Err("cannot decode block states for an empty palette".to_owned());
    }
    let palette_len_u64 =
        u64::try_from(palette_len).map_err(|_| "block state palette is too large".to_owned())?;
    if palette_len_u64 > u64::from(u32::MAX) + 1 {
        return Err("block state palette is too large".to_owned());
    }
    let bits = bits_for_palette(palette_len);
    let mask = if bits >= 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    };
    if let Some(values) = decode_classic(longs, palette_len_u64, bits, mask, count) {
        return Ok(values);
    }
    if let Some(values) = decode_compact(longs, palette_len_u64, bits, mask, count) {
        return Ok(values);
    }
    Err("block state array matches neither the classic nor the compact bit packing".to_owned())
}

fn bits_for_palette(palette_len: usize) -> u32 {
    if palette_len <= 1 {
        return 2;
    }
    let max_index = palette_len - 1;
    let needed = usize::BITS - max_index.leading_zeros();
    needed.max(2)
}

fn decode_classic(
    longs: &[i64],
    palette_len: u64,
    bits: u32,
    mask: u64,
    count: usize,
) -> Option<Vec<u32>> {
    let values_per_long = (64 / bits) as usize;
    let needed_longs = count.div_ceil(values_per_long);
    if longs.len() < needed_longs {
        return None;
    }
    let mut values = Vec::with_capacity(count);
    for index in 0..count {
        let long = longs[index / values_per_long] as u64;
        let offset = ((index % values_per_long) as u32) * bits;
        let value = (long >> offset) & mask;
        if value >= palette_len {
            return None;
        }
        values.push(value as u32);
    }
    Some(values)
}

fn decode_compact(
    longs: &[i64],
    palette_len: u64,
    bits: u32,
    mask: u64,
    count: usize,
) -> Option<Vec<u32>> {
    let mut values = Vec::with_capacity(count);
    for index in 0..count {
        let bit_index = index.checked_mul(bits as usize)?;
        let long_index = bit_index >> 6;
        let offset = (bit_index & 63) as u32;
        let first = *longs.get(long_index)? as u64;
        let value = if offset + bits <= 64 {
            (first >> offset) & mask
        } else {
            let second = *longs.get(long_index + 1)? as u64;
            ((first >> offset) | (second << (64 - offset))) & mask
        };
        if value >= palette_len {
            return None;
        }
        values.push(value as u32);
    }
    Some(values)
}

impl Litematic {
    /// Builds the placement plan for these settings; see the module docs for the coordinate
    /// transform, layer/subregion filters, replace mode and entity/tile-entity rules.
    pub fn placement(&self, settings: &PlaceSettings) -> Placement {
        let mut blocks = Vec::new();
        let mut block_entities = Vec::new();
        let mut entities = Vec::new();
        let layer = settings.layer_range();
        for region in &self.regions {
            let sub = settings
                .sub_regions
                .get(&region.name)
                .cloned()
                .unwrap_or_default();
            if !sub.enabled {
                continue;
            }
            let mut positions: HashSet<[i32; 3]> = HashSet::new();
            place_region_blocks(region, &sub, settings, layer, &mut blocks, &mut positions);
            if sub.ignore_entities {
                continue;
            }
            place_region_tile_entities(region, &sub, settings, &positions, &mut block_entities);
            place_region_entities(region, &sub, settings, layer, &mut entities);
        }
        Placement {
            blocks,
            block_entities,
            entities,
        }
    }
}

fn region_block_count(size: [i32; 3]) -> Option<usize> {
    let x = usize::try_from(size[0]).ok()?;
    let y = usize::try_from(size[1]).ok()?;
    let z = usize::try_from(size[2]).ok()?;
    x.checked_mul(y)?.checked_mul(z)
}

fn place_region_blocks(
    region: &LitematicRegion,
    sub: &SubRegionSettings,
    settings: &PlaceSettings,
    layer: Option<RenderLayerRange>,
    out: &mut Vec<PlacementBlock>,
    positions: &mut HashSet<[i32; 3]>,
) {
    if region.palette.is_empty() {
        return;
    }
    let Some(count) = region_block_count(region.size) else {
        return;
    };
    if count == 0 {
        return;
    }
    let decoded = if region.block_states.is_empty() {
        None
    } else {
        match decode_block_states(&region.block_states, region.palette.len(), count) {
            Ok(indices) if indices.len() == count => Some(indices),
            _ => return,
        }
    };
    let [size_x, size_y, size_z] = region.size;
    let (state_rotation, state_mirror) = settings.state_transform(sub);
    let fixes = StateFixes::from_settings(settings);
    let mut index = 0usize;
    for y in 0..size_y {
        for z in 0..size_z {
            for x in 0..size_x {
                let palette_index = match &decoded {
                    Some(indices) => indices.get(index).copied().unwrap_or(u32::MAX),
                    None => 0,
                };
                index += 1;
                let Some(state) = region.palette.get(palette_index as usize) else {
                    continue;
                };
                if is_structure_void_name(&state.name) {
                    continue;
                }
                if settings.replace != ReplaceMode::All && is_air_name(&state.name) {
                    continue;
                }
                let raw_local = [f64::from(x), f64::from(y), f64::from(z)];
                let pos =
                    floor_pos(settings.transform_local_point(region.position, sub, raw_local));
                if let Some(range) = layer
                    && !range.contains(pos)
                {
                    continue;
                }
                positions.insert(pos);
                out.push(PlacementBlock {
                    pos,
                    state: transform_state(state, state_rotation, state_mirror, fixes),
                });
            }
        }
    }
}

enum RawRegionStates {
    DefaultPalette,
    Indices(Vec<u32>),
}

fn raw_region_states(region: &LitematicRegion) -> Option<RawRegionStates> {
    if region.palette.is_empty() {
        return None;
    }
    let count = region_block_count(region.size)?;
    if count == 0 {
        return None;
    }
    if region.block_states.is_empty() {
        return Some(RawRegionStates::DefaultPalette);
    }
    let indices = decode_block_states(&region.block_states, region.palette.len(), count).ok()?;
    if indices.len() != count {
        return None;
    }
    Some(RawRegionStates::Indices(indices))
}

fn raw_region_state<'a>(
    region: &'a LitematicRegion,
    states: &RawRegionStates,
    raw: [i32; 3],
) -> Option<&'a BlockStateEntry> {
    let [size_x, size_y, size_z] = region.size;
    if raw[0] < 0 || raw[1] < 0 || raw[2] < 0 {
        return None;
    }
    if raw[0] >= size_x || raw[1] >= size_y || raw[2] >= size_z {
        return None;
    }
    let index =
        raw[0] as usize + size_x as usize * (raw[2] as usize + size_z as usize * raw[1] as usize);
    let palette_index = match states {
        RawRegionStates::DefaultPalette => 0,
        RawRegionStates::Indices(indices) => *indices.get(index)?,
    };
    region.palette.get(palette_index as usize)
}

fn place_region_tile_entities(
    region: &LitematicRegion,
    sub: &SubRegionSettings,
    settings: &PlaceSettings,
    positions: &HashSet<[i32; 3]>,
    out: &mut Vec<([i32; 3], Tag)>,
) {
    // The chest-mirror fix swaps the two halves' block-entity data when the
    // placement itself is mirrored (a subregion mirror does not move the
    // placement-level chest pair).
    let swap_chest_halves = settings.mirror != Mirror::None && settings.fix_chest_mirror;
    let raw_states = if swap_chest_halves {
        raw_region_states(region)
    } else {
        None
    };
    for entry in &region.tile_entities {
        let Some(local) = tile_entity_local_pos(entry) else {
            continue;
        };
        let pos = floor_pos(settings.transform_local_point(region.position, sub, local));
        // Block-entity NBT is applied only where the corresponding block is
        // eligible to be placed (palette/replace/layer filters above).
        if !positions.contains(&pos) {
            continue;
        }
        let mut source = entry;
        if swap_chest_halves && let Some(states) = &raw_states {
            let raw = floor_pos(local);
            if let Some(state) = raw_region_state(region, states, raw)
                && state.name.as_str() == "minecraft:chest"
                && let Some(chest_type) = property_value(state, "type")
                && matches!(chest_type, "left" | "right")
                && let Some(facing) = property_value(state, "facing").and_then(Horizontal::parse)
            {
                let neighbor = match chest_type {
                    "left" => facing.clockwise(),
                    _ => facing.counter_clockwise(),
                };
                let offset = neighbor.offset();
                let connected = [raw[0] + offset[0], raw[1], raw[2] + offset[1]];
                if let Some(other) = region
                    .tile_entities
                    .iter()
                    .find(|other| tile_entity_local_pos(other).map(floor_pos) == Some(connected))
                {
                    source = other;
                }
            }
        }
        out.push((pos, target_nbt(source)));
    }
}

fn place_region_entities(
    region: &LitematicRegion,
    sub: &SubRegionSettings,
    settings: &PlaceSettings,
    layer: Option<RenderLayerRange>,
    out: &mut Vec<([f64; 3], Tag)>,
) {
    for entry in &region.entities {
        let Some(local) = entity_local_pos(entry) else {
            continue;
        };
        let pos = settings.transform_local_point(region.position, sub, local);
        if let Some(range) = layer
            && !range.contains_point(pos)
        {
            continue;
        }
        out.push((pos, target_nbt(entry)));
    }
}

fn nested_pos(entry: &Tag, keys: &[&str]) -> Option<[f64; 3]> {
    let value = keys.iter().find_map(|key| entry.get(*key))?;
    parse_any_pos(value)
}

/// A direct `x`/`y`/`z` position (tile entity v2 local coordinates, or an
/// entity's NBT coordinates). Any numeric tag is accepted.
fn xyz_pos(entry: &Tag) -> Option<[f64; 3]> {
    let x = entry.get("x")?.as_f64()?;
    let y = entry.get("y")?.as_f64()?;
    let z = entry.get("z")?.as_f64()?;
    Some([x, y, z])
}

fn tile_entity_local_pos(entry: &Tag) -> Option<[f64; 3]> {
    if let Some(pos) = nested_pos(entry, &["pos", "Pos"]) {
        return Some(pos);
    }
    if let Some(pos) = xyz_pos(entry) {
        return Some(pos);
    }
    for key in ["TileNBT", "tileNBT"] {
        if let Some(wrapper) = entry.get(key)
            && let Some(pos) = nested_pos(wrapper, &["pos", "Pos"]).or_else(|| xyz_pos(wrapper))
        {
            return Some(pos);
        }
    }
    None
}

fn entity_local_pos(entry: &Tag) -> Option<[f64; 3]> {
    if let Some(pos) = nested_pos(entry, &["pos", "Pos"]) {
        return Some(pos);
    }
    for key in ["EntityData", "entityData"] {
        if let Some(wrapper) = entry.get(key)
            && let Some(pos) = nested_pos(wrapper, &["pos", "Pos"]).or_else(|| xyz_pos(wrapper))
        {
            return Some(pos);
        }
    }
    xyz_pos(entry)
}

fn parse_any_pos(tag: &Tag) -> Option<[f64; 3]> {
    match tag {
        Tag::List(items) if items.len() == 3 => {
            let mut values = [0.0; 3];
            for (index, item) in items.iter().enumerate() {
                values[index] = item.as_f64()?;
            }
            Some(values)
        }
        Tag::IntArray(values) if values.len() == 3 => Some([
            f64::from(values[0]),
            f64::from(values[1]),
            f64::from(values[2]),
        ]),
        Tag::Compound(_) => {
            let x = tag.get("x")?.as_f64()?;
            let y = tag.get("y")?.as_f64()?;
            let z = tag.get("z")?.as_f64()?;
            Some([x, y, z])
        }
        _ => None,
    }
}

fn target_nbt(entry: &Tag) -> Tag {
    for key in [
        "nbt",
        "NBT",
        "TileNBT",
        "tileNBT",
        "EntityData",
        "entityData",
    ] {
        if let Some(tag) = entry.get(key)
            && matches!(tag, Tag::Compound(_))
        {
            return tag.clone();
        }
    }
    entry.clone()
}

fn transform_xz(x: f64, z: f64, rotation: Rotation, mirror: Mirror) -> (f64, f64) {
    let (x, z) = match mirror {
        Mirror::None => (x, z),
        Mirror::LeftRight => (x, -z),
        Mirror::FrontBack => (-x, z),
    };
    match rotation {
        Rotation::None => (x, z),
        Rotation::Clockwise90 => (-z, x),
        Rotation::Clockwise180 => (-x, -z),
        Rotation::Clockwise270 => (z, -x),
    }
}

fn floor_pos(point: [f64; 3]) -> [i32; 3] {
    [
        point[0].floor() as i32,
        point[1].floor() as i32,
        point[2].floor() as i32,
    ]
}

fn is_air_name(name: &str) -> bool {
    matches!(
        name,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

fn is_structure_void_name(name: &str) -> bool {
    name == "minecraft:structure_void"
}

/// Transforms the common directional block-state properties of `entry` for a placement:
///
/// - `facing` (horizontal `north`/`east`/`south`/`west`) is mirrored and then rotated with
///   the block geometry; vertical or unknown values are left untouched, and anvils ignore the
///   mirror (only rotating);
/// - `axis` swaps `x` and `z` on a 90/270 degree rotation only (mirrors and 180 leave it
///   unchanged);
/// - `rotation` (`0..=15`) mirrors around 16 (`FrontBack`: `(16 - r) % 16`, `LeftRight`:
///   `(8 + 16 - r) % 16`), then adds four per clockwise quarter turn (mod 16);
/// - doors toggle `hinge` left/right on any mirror;
/// - stairs mirror their `shape` and facing according to `fix_stairs_mirror` (vanilla's
///   `StairBlock.mirror` otherwise) and rotate only their facing;
/// - chests toggle `type` left/right on any mirror when `fix_chest_mirror` is set;
/// - rails transform `shape` through the rail rotation/mirror tables, with the vanilla
///   `CW180` straight-rail bug on powered/activator/detector rails when
///   `fix_rail_rotations` is off;
/// - `north`/`east`/`south`/`west` connection properties are permuted through the same
///   rotation/mirror direction mapping (`up`/`down` stay untouched);
/// - `orientation` (`<front>_<top>`) transforms both direction tokens (vertical tokens stay
///   unchanged).
///
/// Every other property and the block name are copied unchanged, in the original order.
pub fn transform_state(
    entry: &BlockStateEntry,
    rotation: Rotation,
    mirror: Mirror,
    fixes: StateFixes,
) -> BlockStateEntry {
    let path = block_path(&entry.name);
    let anvil = is_anvil_name(path);
    let door = is_door_name(path);
    let stairs = is_stairs_name(path);
    let chest = is_chest_name(path);
    let rail = is_rail_name(path);
    let original_facing = property_value(entry, "facing").and_then(Horizontal::parse);
    let mut permuted_directions: [Option<&str>; 4] = [None; 4];
    for source in Horizontal::ALL {
        if let Some(value) = property_value(entry, source.name()) {
            let target = source.mirror(mirror).rotate(rotation);
            permuted_directions[target.index()] = Some(value);
        }
    }
    let properties: Vec<(String, String)> = entry
        .properties
        .iter()
        .map(|(key, value)| {
            let transformed: Option<String> = match key.as_str() {
                "facing" => {
                    let facing_mirror = if anvil { Mirror::None } else { mirror };
                    transform_facing(value, rotation, facing_mirror).map(str::to_owned)
                }
                "axis" => transform_axis(value, rotation).map(str::to_owned),
                "rotation" => transform_rotation_property(value, rotation, mirror),
                "hinge" if door => transform_hinge(value, mirror).map(str::to_owned),
                "type" if chest => {
                    transform_chest_type(value, mirror, fixes.fix_chest_mirror).map(str::to_owned)
                }
                "shape" if stairs => {
                    transform_stairs_shape(value, mirror, fixes.fix_stairs_mirror, original_facing)
                        .map(str::to_owned)
                }
                "shape" if rail => {
                    transform_rail_shape(value, rotation, mirror, path, fixes.fix_rail_rotations)
                }
                "north" | "east" | "south" | "west" => {
                    let index = match key.as_str() {
                        "north" => 0,
                        "east" => 1,
                        "south" => 2,
                        _ => 3,
                    };
                    permuted_directions[index].map(str::to_owned)
                }
                "orientation" => transform_orientation(value, rotation, mirror),
                _ => None,
            };
            (key.clone(), transformed.unwrap_or_else(|| value.clone()))
        })
        .collect();
    BlockStateEntry {
        name: entry.name.clone(),
        properties,
    }
}

fn property_value<'a>(entry: &'a BlockStateEntry, key: &str) -> Option<&'a str> {
    entry
        .properties
        .iter()
        .find(|(name, _)| name.as_str() == key)
        .map(|(_, value)| value.as_str())
}

fn block_path(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, path)| path)
}

fn is_anvil_name(path: &str) -> bool {
    matches!(path, "anvil" | "chipped_anvil" | "damaged_anvil")
}

fn is_door_name(path: &str) -> bool {
    path.ends_with("_door") && !path.ends_with("_trapdoor")
}

fn is_stairs_name(path: &str) -> bool {
    path.ends_with("_stairs")
}

fn is_chest_name(path: &str) -> bool {
    matches!(path, "chest" | "trapped_chest")
}

fn is_rail_name(path: &str) -> bool {
    matches!(
        path,
        "rail" | "powered_rail" | "activator_rail" | "detector_rail"
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Horizontal {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HorizontalAxis {
    X,
    Z,
}

impl Horizontal {
    const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    fn parse(name: &str) -> Option<Self> {
        match name {
            "north" => Some(Self::North),
            "east" => Some(Self::East),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::East => "east",
            Self::South => "south",
            Self::West => "west",
        }
    }

    fn mirror(self, mirror: Mirror) -> Self {
        match mirror {
            Mirror::None => self,
            Mirror::LeftRight => match self {
                Self::North => Self::South,
                Self::South => Self::North,
                other => other,
            },
            Mirror::FrontBack => match self {
                Self::East => Self::West,
                Self::West => Self::East,
                other => other,
            },
        }
    }

    fn rotate(self, rotation: Rotation) -> Self {
        match rotation {
            Rotation::None => self,
            Rotation::Clockwise90 => match self {
                Self::North => Self::East,
                Self::East => Self::South,
                Self::South => Self::West,
                Self::West => Self::North,
            },
            Rotation::Clockwise180 => match self {
                Self::North => Self::South,
                Self::South => Self::North,
                Self::East => Self::West,
                Self::West => Self::East,
            },
            Rotation::Clockwise270 => match self {
                Self::North => Self::West,
                Self::West => Self::South,
                Self::South => Self::East,
                Self::East => Self::North,
            },
        }
    }

    fn clockwise(self) -> Self {
        self.rotate(Rotation::Clockwise90)
    }

    fn counter_clockwise(self) -> Self {
        self.rotate(Rotation::Clockwise270)
    }

    fn axis(self) -> HorizontalAxis {
        match self {
            Self::North | Self::South => HorizontalAxis::Z,
            Self::East | Self::West => HorizontalAxis::X,
        }
    }

    fn offset(self) -> [i32; 2] {
        match self {
            Self::North => [0, -1],
            Self::East => [1, 0],
            Self::South => [0, 1],
            Self::West => [-1, 0],
        }
    }

    fn index(self) -> usize {
        match self {
            Self::North => 0,
            Self::East => 1,
            Self::South => 2,
            Self::West => 3,
        }
    }
}

fn transform_facing(value: &str, rotation: Rotation, mirror: Mirror) -> Option<&'static str> {
    let direction = Horizontal::parse(value)?;
    Some(direction.mirror(mirror).rotate(rotation).name())
}

fn transform_axis(value: &str, rotation: Rotation) -> Option<&'static str> {
    if !matches!(rotation, Rotation::Clockwise90 | Rotation::Clockwise270) {
        return None;
    }
    match value {
        "x" => Some("z"),
        "z" => Some("x"),
        _ => None,
    }
}

fn transform_rotation_property(value: &str, rotation: Rotation, mirror: Mirror) -> Option<String> {
    let Ok(current) = value.parse::<i32>() else {
        return None;
    };
    if !(0..=15).contains(&current) {
        return None;
    }
    let mirrored = match mirror {
        Mirror::None => current,
        Mirror::FrontBack => (16 - current) % 16,
        Mirror::LeftRight => (8 + 16 - current) % 16,
    };
    let steps = match rotation {
        Rotation::None => 0,
        Rotation::Clockwise90 => 4,
        Rotation::Clockwise180 => 8,
        Rotation::Clockwise270 => 12,
    };
    let transformed = (mirrored + steps) % 16;
    if transformed == current {
        None
    } else {
        Some(transformed.to_string())
    }
}

fn toggle_left_right(value: &str) -> Option<&'static str> {
    match value {
        "left" => Some("right"),
        "right" => Some("left"),
        _ => None,
    }
}

fn transform_hinge(value: &str, mirror: Mirror) -> Option<&'static str> {
    if mirror == Mirror::None {
        return None;
    }
    toggle_left_right(value)
}

fn transform_chest_type(
    value: &str,
    mirror: Mirror,
    fix_chest_mirror: bool,
) -> Option<&'static str> {
    if !fix_chest_mirror || mirror == Mirror::None {
        return None;
    }
    toggle_left_right(value)
}

fn transform_stairs_shape(
    value: &str,
    mirror: Mirror,
    fix_stairs_mirror: bool,
    original_facing: Option<Horizontal>,
) -> Option<&'static str> {
    if mirror == Mirror::None {
        return None;
    }
    let swap = fix_stairs_mirror
        || matches!(
            (mirror, original_facing.map(Horizontal::axis)),
            (Mirror::LeftRight, Some(HorizontalAxis::Z))
                | (Mirror::FrontBack, Some(HorizontalAxis::X))
        );
    if !swap {
        return None;
    }
    // Vanilla's StairBlock.mirror leaves inner stairs unswapped for FrontBack.
    let outer_only = !fix_stairs_mirror && mirror == Mirror::FrontBack;
    match value {
        "inner_left" if !outer_only => Some("inner_right"),
        "inner_right" if !outer_only => Some("inner_left"),
        "outer_left" => Some("outer_right"),
        "outer_right" => Some("outer_left"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RailShape {
    NorthSouth,
    EastWest,
    AscendingNorth,
    AscendingEast,
    AscendingSouth,
    AscendingWest,
    SouthEast,
    SouthWest,
    NorthWest,
    NorthEast,
}

impl RailShape {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "north_south" => Some(Self::NorthSouth),
            "east_west" => Some(Self::EastWest),
            "ascending_north" => Some(Self::AscendingNorth),
            "ascending_east" => Some(Self::AscendingEast),
            "ascending_south" => Some(Self::AscendingSouth),
            "ascending_west" => Some(Self::AscendingWest),
            "south_east" => Some(Self::SouthEast),
            "south_west" => Some(Self::SouthWest),
            "north_west" => Some(Self::NorthWest),
            "north_east" => Some(Self::NorthEast),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::NorthSouth => "north_south",
            Self::EastWest => "east_west",
            Self::AscendingNorth => "ascending_north",
            Self::AscendingEast => "ascending_east",
            Self::AscendingSouth => "ascending_south",
            Self::AscendingWest => "ascending_west",
            Self::SouthEast => "south_east",
            Self::SouthWest => "south_west",
            Self::NorthWest => "north_west",
            Self::NorthEast => "north_east",
        }
    }

    fn mirror(self, mirror: Mirror) -> Self {
        match mirror {
            Mirror::None => self,
            Mirror::LeftRight => match self {
                Self::AscendingNorth => Self::AscendingSouth,
                Self::AscendingSouth => Self::AscendingNorth,
                Self::SouthEast => Self::NorthEast,
                Self::NorthEast => Self::SouthEast,
                Self::SouthWest => Self::NorthWest,
                Self::NorthWest => Self::SouthWest,
                other => other,
            },
            Mirror::FrontBack => match self {
                Self::AscendingEast => Self::AscendingWest,
                Self::AscendingWest => Self::AscendingEast,
                Self::SouthEast => Self::SouthWest,
                Self::SouthWest => Self::SouthEast,
                Self::NorthWest => Self::NorthEast,
                Self::NorthEast => Self::NorthWest,
                other => other,
            },
        }
    }

    fn rotate(self, rotation: Rotation) -> Self {
        match rotation {
            Rotation::None => self,
            Rotation::Clockwise90 => match self {
                Self::NorthSouth => Self::EastWest,
                Self::EastWest => Self::NorthSouth,
                Self::AscendingNorth => Self::AscendingEast,
                Self::AscendingEast => Self::AscendingSouth,
                Self::AscendingSouth => Self::AscendingWest,
                Self::AscendingWest => Self::AscendingNorth,
                Self::SouthEast => Self::SouthWest,
                Self::SouthWest => Self::NorthWest,
                Self::NorthWest => Self::NorthEast,
                Self::NorthEast => Self::SouthEast,
            },
            Rotation::Clockwise180 => match self {
                Self::NorthSouth => Self::NorthSouth,
                Self::EastWest => Self::EastWest,
                Self::AscendingNorth => Self::AscendingSouth,
                Self::AscendingSouth => Self::AscendingNorth,
                Self::AscendingEast => Self::AscendingWest,
                Self::AscendingWest => Self::AscendingEast,
                Self::SouthEast => Self::NorthWest,
                Self::NorthWest => Self::SouthEast,
                Self::SouthWest => Self::NorthEast,
                Self::NorthEast => Self::SouthWest,
            },
            Rotation::Clockwise270 => match self {
                Self::NorthSouth => Self::EastWest,
                Self::EastWest => Self::NorthSouth,
                Self::AscendingNorth => Self::AscendingWest,
                Self::AscendingWest => Self::AscendingSouth,
                Self::AscendingSouth => Self::AscendingEast,
                Self::AscendingEast => Self::AscendingNorth,
                Self::SouthEast => Self::NorthEast,
                Self::NorthEast => Self::NorthWest,
                Self::NorthWest => Self::SouthWest,
                Self::SouthWest => Self::SouthEast,
            },
        }
    }
}

fn transform_rail_shape(
    value: &str,
    rotation: Rotation,
    mirror: Mirror,
    rail_path: &str,
    fix_rail_rotations: bool,
) -> Option<String> {
    let parsed = RailShape::parse(value)?;
    let mirrored = parsed.mirror(mirror);
    let vanilla_cw180_bug = !fix_rail_rotations
        && rotation == Rotation::Clockwise180
        && matches!(
            rail_path,
            "powered_rail" | "activator_rail" | "detector_rail"
        );
    let rotated = if vanilla_cw180_bug {
        match mirrored {
            RailShape::NorthSouth => RailShape::EastWest,
            RailShape::EastWest => RailShape::NorthSouth,
            other => other.rotate(rotation),
        }
    } else {
        mirrored.rotate(rotation)
    };
    let transformed = rotated.name();
    if transformed == value {
        None
    } else {
        Some(transformed.to_owned())
    }
}

fn transform_orientation(value: &str, rotation: Rotation, mirror: Mirror) -> Option<String> {
    let (front, top) = value.split_once('_')?;
    if top.contains('_') {
        return None;
    }
    let front = transform_orientation_token(front, rotation, mirror)?;
    let top = transform_orientation_token(top, rotation, mirror)?;
    let transformed = format!("{front}_{top}");
    if transformed.as_str() == value {
        None
    } else {
        Some(transformed)
    }
}

fn transform_orientation_token(
    token: &str,
    rotation: Rotation,
    mirror: Mirror,
) -> Option<&'static str> {
    match token {
        "up" => Some("up"),
        "down" => Some("down"),
        other => Horizontal::parse(other)
            .map(|direction| direction.mirror(mirror).rotate(rotation).name()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::nbt::test_support::parse_network_exact;
    use super::super::nbt::write_network;
    use super::*;

    fn int_xyz(x: i32, y: i32, z: i32) -> Tag {
        Tag::compound([("x", Tag::int(x)), ("y", Tag::int(y)), ("z", Tag::int(z))])
    }

    fn state(name: &str, properties: &[(&str, &str)]) -> Tag {
        if properties.is_empty() {
            Tag::compound([("Name", Tag::string(name))])
        } else {
            let entries: Vec<(String, Tag)> = properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), Tag::string(*value)))
                .collect();
            Tag::compound([
                ("Name", Tag::string(name)),
                ("Properties", Tag::compound(entries)),
            ])
        }
    }

    fn network_roundtrip(tag: &Tag) -> Tag {
        parse_network_exact(&write_network(tag))
    }

    fn block_entry(name: &str, properties: &[(&str, &str)]) -> BlockStateEntry {
        BlockStateEntry {
            name: name.to_owned(),
            properties: properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    fn custom_name(tag: &Tag) -> Option<&str> {
        tag.get("CustomName").and_then(Tag::as_str)
    }

    fn parse_decoded(root: &Tag) -> Litematic {
        parse_litematic(&network_roundtrip(root)).unwrap()
    }

    fn base_settings() -> PlaceSettings {
        PlaceSettings::default()
    }

    fn bits_for(palette_len: usize) -> u32 {
        let mut bits = 2u32;
        while (1u64 << bits) < palette_len as u64 {
            bits += 1;
        }
        bits
    }

    fn encode_classic(values: &[u32], palette_len: usize) -> Vec<i64> {
        let bits = bits_for(palette_len);
        let per_long = (64 / bits) as usize;
        let mask = (1u64 << bits) - 1;
        let mut longs = vec![0u64; values.len().div_ceil(per_long)];
        for (index, &value) in values.iter().enumerate() {
            let shift = ((index % per_long) as u32) * bits;
            longs[index / per_long] |= (u64::from(value) & mask) << shift;
        }
        longs.into_iter().map(|value| value as i64).collect()
    }

    fn encode_compact(values: &[u32], palette_len: usize) -> Vec<i64> {
        let bits = bits_for(palette_len);
        let mask = (1u64 << bits) - 1;
        let total_bits = values.len() * bits as usize;
        let mut longs = vec![0u64; total_bits.div_ceil(64)];
        for (index, &value) in values.iter().enumerate() {
            let bit_index = index * bits as usize;
            let long_index = bit_index >> 6;
            let offset = (bit_index & 63) as u32;
            let value = u64::from(value) & mask;
            longs[long_index] |= value << offset;
            if offset + bits > 64 {
                longs[long_index + 1] |= value >> (64 - offset);
            }
        }
        longs.into_iter().map(|value| value as i64).collect()
    }

    fn sample_root() -> Tag {
        let indices = [0u32, 1, 2, 3, 1, 0, 2, 0];
        let longs = encode_classic(&indices, 4);
        Tag::compound([
            (
                "Metadata",
                Tag::compound([
                    ("Name", Tag::string("Test")),
                    ("Author", Tag::string("Alice")),
                    ("Description", Tag::string("A test schematic")),
                    ("EnclosingSize", int_xyz(2, 2, 2)),
                ]),
            ),
            (
                "Regions",
                Tag::compound([(
                    "Main",
                    Tag::compound([
                        ("Position", int_xyz(10, 64, 20)),
                        ("Size", int_xyz(2, 2, 2)),
                        (
                            "BlockStatePalette",
                            Tag::list(vec![
                                state("minecraft:air", &[]),
                                state("minecraft:stone", &[]),
                                state("minecraft:oak_log", &[("axis", "y")]),
                                state(
                                    "minecraft:oak_stairs",
                                    &[("facing", "north"), ("half", "bottom")],
                                ),
                            ]),
                        ),
                        ("BlockStates", Tag::long_array(longs)),
                        (
                            "TileEntities",
                            Tag::list(vec![Tag::compound([
                                (
                                    "pos",
                                    Tag::list(vec![Tag::int(1), Tag::int(0), Tag::int(0)]),
                                ),
                                (
                                    "nbt",
                                    Tag::compound([
                                        ("id", Tag::string("minecraft:chest")),
                                        ("x", Tag::int(99)),
                                    ]),
                                ),
                            ])]),
                        ),
                        (
                            "Entities",
                            Tag::list(vec![Tag::compound([
                                (
                                    "pos",
                                    Tag::list(vec![
                                        Tag::double(0.5),
                                        Tag::double(1.0),
                                        Tag::double(0.5),
                                    ]),
                                ),
                                ("nbt", Tag::compound([("id", Tag::string("minecraft:pig"))])),
                            ])]),
                        ),
                    ]),
                )]),
            ),
        ])
    }

    fn single_block_root(position: [i32; 3], block_name: &str) -> Tag {
        Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(position[0], position[1], position[2])),
                    ("Size", int_xyz(1, 1, 1)),
                    ("BlockStatePalette", Tag::list(vec![state(block_name, &[])])),
                ]),
            )]),
        )])
    }

    fn single_state_root(position: [i32; 3], block_name: &str, properties: &[(&str, &str)]) -> Tag {
        Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(position[0], position[1], position[2])),
                    ("Size", int_xyz(1, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state(block_name, properties)]),
                    ),
                ]),
            )]),
        )])
    }

    #[test]
    fn parses_metadata_regions_palette_and_entity_lists() {
        let litematic = parse_decoded(&sample_root());
        assert_eq!(
            litematic.metadata,
            LitematicMetadata {
                name: "Test".to_owned(),
                author: "Alice".to_owned(),
                description: "A test schematic".to_owned(),
                enclosing_size: Some([2, 2, 2]),
            }
        );
        assert_eq!(litematic.regions.len(), 1);
        let region = &litematic.regions[0];
        assert_eq!(region.name, "Main");
        assert_eq!(region.position, [10, 64, 20]);
        assert_eq!(region.size, [2, 2, 2]);
        assert_eq!(region.block_count(), Some(8));
        assert_eq!(region.palette.len(), 4);
        assert_eq!(region.palette[0].name, "minecraft:air");
        assert!(region.palette[0].properties.is_empty());
        assert_eq!(
            region.palette[2].properties,
            vec![("axis".to_owned(), "y".to_owned())]
        );
        assert_eq!(
            region.palette[3],
            BlockStateEntry {
                name: "minecraft:oak_stairs".to_owned(),
                properties: vec![
                    ("facing".to_owned(), "north".to_owned()),
                    ("half".to_owned(), "bottom".to_owned()),
                ],
            }
        );
        assert_eq!(
            region.block_states,
            encode_classic(&[0, 1, 2, 3, 1, 0, 2, 0], 4)
        );
        assert_eq!(region.tile_entities.len(), 1);
        assert_eq!(region.entities.len(), 1);
    }

    #[test]
    fn placement_follows_index_order_skips_air_and_can_replace_it() {
        let litematic = parse_decoded(&sample_root());
        let placement = litematic.placement(&base_settings());
        let positions: Vec<[i32; 3]> = placement.blocks.iter().map(|block| block.pos).collect();
        assert_eq!(
            positions,
            vec![
                [11, 64, 20],
                [10, 64, 21],
                [11, 64, 21],
                [10, 65, 20],
                [10, 65, 21],
            ]
        );
        let names: Vec<&str> = placement
            .blocks
            .iter()
            .map(|block| block.state.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "minecraft:stone",
                "minecraft:oak_log",
                "minecraft:oak_stairs",
                "minecraft:stone",
                "minecraft:oak_log",
            ]
        );
        let with_air = litematic.placement(&PlaceSettings {
            replace: ReplaceMode::All,
            ..base_settings()
        });
        assert_eq!(with_air.blocks.len(), 8);
        assert_eq!(with_air.blocks[0].pos, [10, 64, 20]);
        assert_eq!(with_air.blocks[0].state.name, "minecraft:air");
        assert_eq!(with_air.blocks[7].pos, [11, 65, 21]);
        assert_eq!(with_air.blocks[7].state.name, "minecraft:air");
    }

    #[test]
    fn placement_mirrors_then_rotates_around_the_origin_and_adds_the_origin() {
        let litematic = parse_decoded(&single_block_root([2, 5, 3], "minecraft:stone"));
        assert!(litematic.metadata.enclosing_size.is_none());
        assert_eq!(litematic.metadata.name, "");
        let cases = [
            (Rotation::None, Mirror::None, [102, 65, 203]),
            (Rotation::Clockwise90, Mirror::None, [97, 65, 202]),
            (Rotation::Clockwise180, Mirror::None, [98, 65, 197]),
            (Rotation::Clockwise270, Mirror::None, [103, 65, 198]),
            (Rotation::None, Mirror::LeftRight, [102, 65, 197]),
            (Rotation::None, Mirror::FrontBack, [98, 65, 203]),
            (Rotation::Clockwise90, Mirror::LeftRight, [103, 65, 202]),
            (Rotation::Clockwise90, Mirror::FrontBack, [97, 65, 198]),
        ];
        for (rotation, mirror, expected) in cases {
            let settings = PlaceSettings {
                origin: [100, 60, 200],
                rotation,
                mirror,
                ..base_settings()
            };
            let placement = litematic.placement(&settings);
            assert_eq!(
                placement.blocks.len(),
                1,
                "rotation {rotation:?} mirror {mirror:?}"
            );
            assert_eq!(
                placement.blocks[0].pos, expected,
                "rotation {rotation:?} mirror {mirror:?}"
            );
            assert_eq!(placement.blocks[0].state.name, "minecraft:stone");
        }
    }

    #[test]
    fn placement_skips_all_three_air_blocks_unless_replace_air_is_set() {
        let indices = [0u32, 1, 2, 3];
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(4, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![
                            state("minecraft:air", &[]),
                            state("minecraft:cave_air", &[]),
                            state("minecraft:void_air", &[]),
                            state("minecraft:stone", &[]),
                        ]),
                    ),
                    ("BlockStates", Tag::long_array(encode_classic(&indices, 4))),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let skip_origin = [10, 20, 30];
        let skipping = litematic.placement(&PlaceSettings {
            origin: skip_origin,
            ..base_settings()
        });
        assert_eq!(skipping.blocks.len(), 1);
        assert_eq!(skipping.blocks[0].pos, [13, 20, 30]);
        assert_eq!(skipping.blocks[0].state.name, "minecraft:stone");
        let keeping = litematic.placement(&PlaceSettings {
            origin: skip_origin,
            replace: ReplaceMode::All,
            ..base_settings()
        });
        assert_eq!(keeping.blocks.len(), 4);
        let names: Vec<&str> = keeping
            .blocks
            .iter()
            .map(|block| block.state.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "minecraft:air",
                "minecraft:cave_air",
                "minecraft:void_air",
                "minecraft:stone",
            ]
        );
    }

    #[test]
    fn placement_yields_no_blocks_for_missing_palette_or_undecodable_states() {
        let empty_palette = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(2, 1, 1)),
                    ("BlockStatePalette", Tag::list(vec![])),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&empty_palette);
        assert!(litematic.regions[0].palette.is_empty());
        assert!(litematic.placement(&base_settings()).blocks.is_empty());

        let bad_states = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(4, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![
                            state("minecraft:stone", &[]),
                            state("minecraft:dirt", &[]),
                        ]),
                    ),
                    // Every 2-bit value is 3, out of range for a two-entry palette.
                    ("BlockStates", Tag::long_array([-1i64])),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&bad_states);
        assert!(litematic.placement(&base_settings()).blocks.is_empty());
    }

    #[test]
    fn placement_transforms_tile_entities_and_entities_and_extracts_nested_nbt() {
        let nested_chest = Tag::compound([
            ("id", Tag::string("minecraft:chest")),
            ("x", Tag::int(999)),
            ("y", Tag::int(888)),
            ("z", Tag::int(777)),
        ]);
        let tile_1 = Tag::compound([
            (
                "pos",
                Tag::list(vec![Tag::int(1), Tag::int(0), Tag::int(2)]),
            ),
            ("nbt", nested_chest.clone()),
        ]);
        let tile_2 = Tag::compound([
            ("Pos", Tag::int_array([0, 1, 1])),
            ("id", Tag::string("minecraft:sign")),
        ]);
        let tile_no_pos = Tag::compound([(
            "nbt",
            Tag::compound([("id", Tag::string("minecraft:chest"))]),
        )]);
        let nested_pig = Tag::compound([("id", Tag::string("minecraft:pig"))]);
        let entity_1 = Tag::compound([
            (
                "pos",
                Tag::list(vec![Tag::double(0.5), Tag::double(1.0), Tag::double(0.5)]),
            ),
            ("nbt", nested_pig.clone()),
        ]);
        let entity_2 = Tag::compound([
            (
                "pos",
                Tag::list(vec![Tag::double(1.0), Tag::double(0.0), Tag::double(1.0)]),
            ),
            ("id", Tag::string("minecraft:cow")),
        ]);
        let entity_no_pos = Tag::compound([("nbt", nested_pig.clone())]);
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(10, 64, 20)),
                    ("Size", int_xyz(2, 2, 3)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state("minecraft:stone", &[])]),
                    ),
                    (
                        "TileEntities",
                        Tag::list(vec![tile_1, tile_2.clone(), tile_no_pos]),
                    ),
                    (
                        "Entities",
                        Tag::list(vec![entity_1, entity_2.clone(), entity_no_pos]),
                    ),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let placement = litematic.placement(&PlaceSettings {
            origin: [100, 70, 200],
            rotation: Rotation::Clockwise90,
            mirror: Mirror::None,
            ..base_settings()
        });
        // The tile entities sit inside the region's non-air blocks, so they
        // are eligible; the block states all come from palette index 0.
        assert_eq!(placement.blocks.len(), 12);
        assert_eq!(placement.block_entities.len(), 2);
        assert_eq!(placement.block_entities[0].0, [78, 134, 211]);
        assert_eq!(placement.block_entities[0].1, nested_chest);
        assert_eq!(placement.block_entities[1].0, [79, 135, 210]);
        assert_eq!(placement.block_entities[1].1, tile_2);
        assert_eq!(placement.entities.len(), 2);
        assert_eq!(placement.entities[0].0, [79.5, 135.0, 210.5]);
        assert_eq!(placement.entities[0].1, nested_pig);
        assert_eq!(placement.entities[1].0, [79.0, 134.0, 211.0]);
        assert_eq!(placement.entities[1].1, entity_2);
    }

    #[test]
    fn entity_position_keeps_fractions_after_the_transform() {
        let entity = Tag::compound([
            (
                "pos",
                Tag::list(vec![Tag::double(0.5), Tag::double(0.25), Tag::double(1.5)]),
            ),
            ("nbt", Tag::compound([("id", Tag::string("minecraft:bat"))])),
        ]);
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(1, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state("minecraft:air", &[])]),
                    ),
                    ("Entities", Tag::list(vec![entity])),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let placement = litematic.placement(&PlaceSettings {
            origin: [0, 0, 0],
            mirror: Mirror::FrontBack,
            ..base_settings()
        });
        assert_eq!(placement.entities.len(), 1);
        // FrontBack flips x, so 0.5 becomes -0.5; the fraction is kept, not floored.
        assert_eq!(placement.entities[0].0, [-0.5, 0.25, 1.5]);
    }

    #[test]
    fn render_layer_range_parses_modes_bounds_and_axes() {
        let range = |entries: Vec<(&str, Tag)>| RenderLayerRange::parse(&Tag::compound(entries));
        let all = range(vec![("mode", Tag::string("all"))]).unwrap();
        assert_eq!(all.axis, LayerAxis::Y);
        assert_eq!((all.min, all.max), (-30_000_000, 30_000_000));
        assert!(all.contains([0, -30_000_000, 0]));
        assert!(all.contains([0, 30_000_000, 0]));
        let single = range(vec![
            ("mode", Tag::string("single_layer")),
            ("axis", Tag::string("x")),
            ("layer_single", Tag::int(7)),
        ])
        .unwrap();
        assert_eq!((single.axis, single.min, single.max), (LayerAxis::X, 7, 7));
        assert!(single.contains([7, 0, 0]) && !single.contains([6, 0, 0]));
        let span = range(vec![
            ("mode", Tag::string("layer_range")),
            ("axis", Tag::string("z")),
            ("layer_range_min", Tag::int(-2)),
            ("layer_range_max", Tag::int(4)),
        ])
        .unwrap();
        assert_eq!((span.axis, span.min, span.max), (LayerAxis::Z, -2, 4));
        assert!(span.contains([0, 0, 4]) && !span.contains([0, 0, 5]));
        let above = range(vec![
            ("mode", Tag::string("all_above")),
            ("layer_above", Tag::int(60)),
        ])
        .unwrap();
        assert_eq!((above.min, above.max), (60, 30_000_000));
        let below = range(vec![
            ("mode", Tag::string("all_below")),
            ("layer_below", Tag::int(-10)),
        ])
        .unwrap();
        assert_eq!((below.min, below.max), (-30_000_000, -10));
        // Non-compound legacy fixtures and unknown modes leave the filter off.
        assert_eq!(RenderLayerRange::parse(&Tag::string("everything")), None);
        assert_eq!(range(vec![("mode", Tag::string("bogus"))]), None);
        assert_eq!(range(vec![("axis", Tag::string("y"))]), None);
        assert_eq!(
            PasteLayerBehavior::parse("rendered_only"),
            Some(PasteLayerBehavior::RenderedOnly)
        );
        assert_eq!(
            PasteLayerBehavior::parse("ALL"),
            Some(PasteLayerBehavior::All)
        );
        assert_eq!(PasteLayerBehavior::parse("other"), None);
    }

    #[test]
    fn rendered_only_layer_range_filters_blocks_and_floors_entities() {
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(1, 4, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state("minecraft:stone", &[])]),
                    ),
                    (
                        "Entities",
                        Tag::list(vec![Tag::compound([
                            (
                                "pos",
                                Tag::list(vec![
                                    Tag::double(0.9),
                                    Tag::double(1.9),
                                    Tag::double(0.2),
                                ]),
                            ),
                            ("nbt", Tag::compound([("id", Tag::string("minecraft:pig"))])),
                        ])]),
                    ),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let range = RenderLayerRange {
            axis: LayerAxis::Y,
            min: 1,
            max: 2,
        };
        let settings = PlaceSettings {
            paste_layer_behavior: PasteLayerBehavior::RenderedOnly,
            render_layer_range: Some(range),
            ..base_settings()
        };
        let placement = litematic.placement(&settings);
        let ys: Vec<i32> = placement.blocks.iter().map(|b| b.pos[1]).collect();
        assert_eq!(ys, vec![1, 2]);
        // The entity's final y is 1.9, floored to 1: inside [1, 2].
        assert_eq!(placement.entities.len(), 1);
        let single = PlaceSettings {
            paste_layer_behavior: PasteLayerBehavior::RenderedOnly,
            render_layer_range: Some(RenderLayerRange {
                axis: LayerAxis::Y,
                min: 2,
                max: 2,
            }),
            ..settings.clone()
        };
        let placement = litematic.placement(&single);
        assert_eq!(placement.blocks.len(), 1);
        assert_eq!(placement.blocks[0].pos, [0, 2, 0]);
        assert!(placement.entities.is_empty());
        // PasteLayerBehavior ALL ignores the range.
        let all = PlaceSettings {
            paste_layer_behavior: PasteLayerBehavior::All,
            ..single
        };
        let placement = litematic.placement(&all);
        assert_eq!(placement.blocks.len(), 4);
        assert_eq!(placement.entities.len(), 1);
    }

    #[test]
    fn subregions_override_position_transform_flags_and_filtering() {
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(5, 0, 5)),
                    ("Size", int_xyz(1, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state("minecraft:oak_stairs", &[("facing", "north")])]),
                    ),
                    (
                        "TileEntities",
                        Tag::list(vec![Tag::compound([
                            ("pos", Tag::int_array([0, 0, 0])),
                            (
                                "nbt",
                                Tag::compound([("id", Tag::string("minecraft:chest"))]),
                            ),
                        ])]),
                    ),
                    (
                        "Entities",
                        Tag::list(vec![Tag::compound([
                            (
                                "pos",
                                Tag::list(vec![
                                    Tag::double(0.5),
                                    Tag::double(0.0),
                                    Tag::double(0.5),
                                ]),
                            ),
                            ("nbt", Tag::compound([("id", Tag::string("minecraft:pig"))])),
                        ])]),
                    ),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let mut sub_regions = SubRegions::new();
        sub_regions.insert(
            "R".to_owned(),
            SubRegionSettings {
                name: None,
                position: Some([1, 2, 3]),
                rotation: Rotation::None,
                mirror: Mirror::LeftRight,
                enabled: true,
                ignore_entities: false,
            },
        );
        let settings = PlaceSettings {
            origin: [100, 64, 200],
            rotation: Rotation::Clockwise90,
            mirror: Mirror::None,
            sub_regions,
            ..base_settings()
        };
        let placement = litematic.placement(&settings);
        // Local [0,0,0] through rotation 90 then LeftRight is still [0,0,0];
        // Pos [1,2,3] through placement rotation 90 -> (-3,2,1), plus origin.
        assert_eq!(placement.blocks.len(), 1);
        assert_eq!(placement.blocks[0].pos, [97, 66, 201]);
        assert_eq!(
            placement.blocks[0].state.properties,
            vec![("facing".to_owned(), "east".to_owned())]
        );
        assert_eq!(placement.block_entities[0].0, [97, 66, 201]);
        // Local [0.5,0,0.5] -> rotation 90 (-0.5,0.5) -> LeftRight (-0.5,-0.5),
        // plus Pos (-3,2,1) and origin.
        assert_eq!(placement.entities[0].0, [96.5, 66.0, 200.5]);

        // Disabled regions vanish entirely; IgnoreEntities skips entities and
        // block entities (throw the block away too if only entities are hidden).
        let mut disabled = SubRegions::new();
        disabled.insert(
            "R".to_owned(),
            SubRegionSettings {
                enabled: false,
                ..SubRegionSettings::default()
            },
        );
        let placement = litematic.placement(&PlaceSettings {
            origin: [100, 64, 200],
            rotation: Rotation::Clockwise90,
            sub_regions: disabled,
            ..base_settings()
        });
        assert!(placement.blocks.is_empty());
        assert!(placement.block_entities.is_empty());
        assert!(placement.entities.is_empty());

        let mut ignored = SubRegions::new();
        ignored.insert(
            "R".to_owned(),
            SubRegionSettings {
                position: Some([1, 2, 3]),
                ignore_entities: true,
                ..SubRegionSettings::default()
            },
        );
        let placement = litematic.placement(&PlaceSettings {
            origin: [100, 64, 200],
            rotation: Rotation::Clockwise90,
            sub_regions: ignored,
            ..base_settings()
        });
        assert_eq!(placement.blocks.len(), 1);
        assert!(placement.block_entities.is_empty());
        assert!(placement.entities.is_empty());
    }

    #[test]
    fn signed_region_size_is_normalized_for_placement() {
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(5, 0, 0)),
                    ("Size", int_xyz(-2, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state("minecraft:stone", &[])]),
                    ),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        assert_eq!(litematic.regions[0].position, [4, 0, 0]);
        assert_eq!(litematic.regions[0].size, [2, 1, 1]);
        let blocks = litematic.placement(&base_settings()).blocks;
        let mut positions: Vec<[i32; 3]> = blocks.iter().map(|b| b.pos).collect();
        positions.sort();
        assert_eq!(positions, vec![[4, 0, 0], [5, 0, 0]]);
    }

    #[test]
    fn placement_reads_v2_tile_entities_v1_wrappers_direct_entity_pos_and_pending_ticks() {
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(2, 1, 2)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![state("minecraft:stone", &[])]),
                    ),
                    (
                        "TileEntities",
                        Tag::list(vec![
                            // v2 direct entry with local x/y/z.
                            Tag::compound([
                                ("id", Tag::string("minecraft:chest")),
                                ("x", Tag::int(1)),
                                ("y", Tag::int(0)),
                                ("z", Tag::int(0)),
                                ("LootTable", Tag::string("minecraft:chests/simple_dungeon")),
                            ]),
                            // v1 wrapper with TileNBT and a relative pos.
                            Tag::compound([
                                ("pos", Tag::int_array([0, 0, 1])),
                                (
                                    "TileNBT",
                                    Tag::compound([("id", Tag::string("minecraft:sign"))]),
                                ),
                            ]),
                        ]),
                    ),
                    (
                        "Entities",
                        Tag::list(vec![
                            // v1 EntityData wrapper whose Pos is inside it.
                            Tag::compound([(
                                "EntityData",
                                Tag::compound([
                                    ("id", Tag::string("minecraft:pig")),
                                    (
                                        "Pos",
                                        Tag::list(vec![
                                            Tag::double(0.25),
                                            Tag::double(0.5),
                                            Tag::double(0.75),
                                        ]),
                                    ),
                                ]),
                            )]),
                            // Direct entity NBT with a top-level Pos.
                            Tag::compound([
                                ("id", Tag::string("minecraft:cow")),
                                (
                                    "Pos",
                                    Tag::list(vec![
                                        Tag::double(1.0),
                                        Tag::double(0.0),
                                        Tag::double(1.0),
                                    ]),
                                ),
                            ]),
                        ]),
                    ),
                    (
                        "PendingBlockTicks",
                        Tag::list(vec![Tag::compound([("i", Tag::string("x"))])]),
                    ),
                    ("PendingFluidTicks", Tag::list(vec![])),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let region = &litematic.regions[0];
        assert_eq!(region.pending_block_ticks.len(), 1);
        assert!(region.pending_fluid_ticks.is_empty());
        let placement = litematic.placement(&base_settings());
        assert_eq!(placement.block_entities.len(), 2);
        let chest_pos = placement.block_entities[0].0;
        assert_eq!(chest_pos, [1, 0, 0]);
        assert_eq!(
            placement.block_entities[0]
                .1
                .get("LootTable")
                .and_then(Tag::as_str),
            Some("minecraft:chests/simple_dungeon")
        );
        assert_eq!(placement.block_entities[1].0, [0, 0, 1]);
        assert_eq!(
            placement.block_entities[1]
                .1
                .get("id")
                .and_then(Tag::as_str),
            Some("minecraft:sign")
        );
        assert_eq!(placement.entities.len(), 2);
        assert_eq!(placement.entities[0].0, [0.25, 0.5, 0.75]);
        assert_eq!(
            placement.entities[0].1.get("id").and_then(Tag::as_str),
            Some("minecraft:pig")
        );
        assert_eq!(placement.entities[1].0, [1.0, 0.0, 1.0]);
        assert_eq!(
            placement.entities[1].1.get("id").and_then(Tag::as_str),
            Some("minecraft:cow")
        );
    }

    #[test]
    fn placement_skips_structure_void_and_replace_modes_control_schematic_air() {
        let indices = [0u32, 1, 2];
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(3, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![
                            state("minecraft:air", &[]),
                            state("minecraft:structure_void", &[]),
                            state("minecraft:stone", &[]),
                        ]),
                    ),
                    ("BlockStates", Tag::long_array(encode_classic(&indices, 3))),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        for replace in [ReplaceMode::WithNonAir, ReplaceMode::None, ReplaceMode::All] {
            let blocks = litematic
                .placement(&PlaceSettings {
                    replace,
                    ..base_settings()
                })
                .blocks;
            let names: Vec<&str> = blocks.iter().map(|b| b.state.name.as_str()).collect();
            match replace {
                ReplaceMode::All => assert_eq!(names, vec!["minecraft:air", "minecraft:stone"]),
                _ => assert_eq!(names, vec!["minecraft:stone"]),
            }
        }
    }

    #[test]
    fn transform_state_rotation_properties() {
        let stairs = BlockStateEntry {
            name: "minecraft:oak_stairs".to_owned(),
            properties: vec![
                ("facing".to_owned(), "north".to_owned()),
                ("half".to_owned(), "bottom".to_owned()),
                ("axis".to_owned(), "x".to_owned()),
                ("rotation".to_owned(), "3".to_owned()),
                ("waterlogged".to_owned(), "true".to_owned()),
            ],
        };
        let transformed = transform_state(
            &stairs,
            Rotation::Clockwise90,
            Mirror::LeftRight,
            StateFixes::default(),
        );
        assert_eq!(transformed.name, "minecraft:oak_stairs");
        let props: Vec<(&str, &str)> = transformed
            .properties
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        assert_eq!(
            props,
            vec![
                ("facing", "west"),
                ("half", "bottom"),
                ("axis", "z"),
                ("rotation", "9"),
                ("waterlogged", "true"),
            ]
        );

        let facing = |value: &str, rotation: Rotation, mirror: Mirror| {
            transform_state(
                &BlockStateEntry {
                    name: "minecraft:oak_stairs".to_owned(),
                    properties: vec![("facing".to_owned(), value.to_owned())],
                },
                rotation,
                mirror,
                StateFixes::default(),
            )
            .properties[0]
                .1
                .clone()
        };
        assert_eq!(facing("north", Rotation::None, Mirror::None), "north");
        assert_eq!(facing("north", Rotation::Clockwise90, Mirror::None), "east");
        assert_eq!(
            facing("north", Rotation::Clockwise180, Mirror::None),
            "south"
        );
        assert_eq!(
            facing("north", Rotation::Clockwise270, Mirror::None),
            "west"
        );
        assert_eq!(facing("east", Rotation::Clockwise90, Mirror::None), "south");
        assert_eq!(facing("north", Rotation::None, Mirror::LeftRight), "south");
        assert_eq!(facing("east", Rotation::None, Mirror::LeftRight), "east");
        assert_eq!(facing("east", Rotation::None, Mirror::FrontBack), "west");
        assert_eq!(facing("south", Rotation::None, Mirror::FrontBack), "south");
        assert_eq!(
            facing("north", Rotation::Clockwise90, Mirror::FrontBack),
            "east"
        );
        assert_eq!(facing("up", Rotation::Clockwise90, Mirror::LeftRight), "up");
        assert_eq!(
            facing("sideways", Rotation::Clockwise90, Mirror::LeftRight),
            "sideways"
        );

        let axis = |value: &str, rotation: Rotation, mirror: Mirror| {
            transform_state(
                &BlockStateEntry {
                    name: "minecraft:oak_log".to_owned(),
                    properties: vec![("axis".to_owned(), value.to_owned())],
                },
                rotation,
                mirror,
                StateFixes::default(),
            )
            .properties[0]
                .1
                .clone()
        };
        assert_eq!(axis("x", Rotation::None, Mirror::None), "x");
        assert_eq!(axis("x", Rotation::Clockwise90, Mirror::None), "z");
        assert_eq!(axis("z", Rotation::Clockwise90, Mirror::None), "x");
        assert_eq!(axis("x", Rotation::Clockwise180, Mirror::None), "x");
        assert_eq!(axis("x", Rotation::Clockwise270, Mirror::None), "z");
        assert_eq!(axis("x", Rotation::None, Mirror::LeftRight), "x");
        assert_eq!(axis("x", Rotation::None, Mirror::FrontBack), "x");
        assert_eq!(axis("z", Rotation::Clockwise180, Mirror::LeftRight), "z");
        assert_eq!(axis("z", Rotation::Clockwise90, Mirror::LeftRight), "x");
        assert_eq!(axis("y", Rotation::Clockwise90, Mirror::LeftRight), "y");

        let rotation_prop = |value: &str, rotation: Rotation, mirror: Mirror| {
            transform_state(
                &BlockStateEntry {
                    name: "minecraft:white_banner".to_owned(),
                    properties: vec![("rotation".to_owned(), value.to_owned())],
                },
                rotation,
                mirror,
                StateFixes::default(),
            )
            .properties[0]
                .1
                .clone()
        };
        assert_eq!(rotation_prop("0", Rotation::Clockwise90, Mirror::None), "4");
        assert_eq!(
            rotation_prop("15", Rotation::Clockwise90, Mirror::None),
            "3"
        );
        assert_eq!(
            rotation_prop("2", Rotation::Clockwise180, Mirror::None),
            "10"
        );
        assert_eq!(
            rotation_prop("7", Rotation::Clockwise270, Mirror::None),
            "3"
        );
        assert_eq!(rotation_prop("3", Rotation::None, Mirror::LeftRight), "5");
        assert_eq!(rotation_prop("3", Rotation::None, Mirror::FrontBack), "13");
        assert_eq!(rotation_prop("8", Rotation::None, Mirror::LeftRight), "0");
        assert_eq!(rotation_prop("8", Rotation::None, Mirror::FrontBack), "8");
        assert_eq!(rotation_prop("0", Rotation::None, Mirror::LeftRight), "8");
        assert_eq!(
            rotation_prop("3", Rotation::Clockwise90, Mirror::LeftRight),
            "9"
        );
        assert_eq!(
            rotation_prop("2", Rotation::Clockwise180, Mirror::FrontBack),
            "6"
        );
        assert_eq!(
            rotation_prop("17", Rotation::Clockwise90, Mirror::None),
            "17"
        );
        assert_eq!(
            rotation_prop("abc", Rotation::Clockwise90, Mirror::None),
            "abc"
        );
    }

    #[test]
    fn transform_state_anvil_ignores_mirror_but_rotates_facing() {
        for name in [
            "minecraft:anvil",
            "minecraft:chipped_anvil",
            "minecraft:damaged_anvil",
        ] {
            let entry = block_entry(name, &[("facing", "north")]);
            for mirror in [Mirror::LeftRight, Mirror::FrontBack] {
                let out = transform_state(&entry, Rotation::None, mirror, StateFixes::default());
                assert_eq!(
                    property_value(&out, "facing"),
                    Some("north"),
                    "{name} {mirror:?}"
                );
            }
            let out = transform_state(
                &entry,
                Rotation::Clockwise90,
                Mirror::FrontBack,
                StateFixes::default(),
            );
            assert_eq!(property_value(&out, "facing"), Some("east"), "{name}");
            let out = transform_state(
                &entry,
                Rotation::Clockwise180,
                Mirror::LeftRight,
                StateFixes::default(),
            );
            assert_eq!(property_value(&out, "facing"), Some("south"), "{name}");
        }
    }

    #[test]
    fn transform_state_doors_toggle_hinge_on_mirrors_only() {
        let door = |name: &str, facing: &str, hinge: &str, rotation: Rotation, mirror: Mirror| {
            let entry = block_entry(
                name,
                &[
                    ("facing", facing),
                    ("hinge", hinge),
                    ("half", "lower"),
                    ("open", "false"),
                ],
            );
            let out = transform_state(&entry, rotation, mirror, StateFixes::default());
            (
                property_value(&out, "facing").unwrap().to_owned(),
                property_value(&out, "hinge").unwrap().to_owned(),
            )
        };
        assert_eq!(
            door(
                "minecraft:oak_door",
                "north",
                "left",
                Rotation::None,
                Mirror::None
            ),
            ("north".to_owned(), "left".to_owned())
        );
        assert_eq!(
            door(
                "minecraft:oak_door",
                "north",
                "left",
                Rotation::None,
                Mirror::LeftRight
            ),
            ("south".to_owned(), "right".to_owned())
        );
        assert_eq!(
            door(
                "minecraft:oak_door",
                "north",
                "left",
                Rotation::None,
                Mirror::FrontBack
            ),
            ("north".to_owned(), "right".to_owned())
        );
        assert_eq!(
            door(
                "minecraft:iron_door",
                "east",
                "right",
                Rotation::Clockwise90,
                Mirror::None
            ),
            ("south".to_owned(), "right".to_owned())
        );
        assert_eq!(
            door(
                "minecraft:copper_door",
                "north",
                "right",
                Rotation::Clockwise90,
                Mirror::LeftRight
            ),
            ("west".to_owned(), "left".to_owned())
        );
        assert_eq!(
            door(
                "minecraft:oak_door",
                "south",
                "left",
                Rotation::Clockwise180,
                Mirror::FrontBack
            ),
            ("north".to_owned(), "right".to_owned())
        );

        // Trapdoors end in `_trapdoor`, not `_door`: their hinge is not touched.
        let trapdoor = block_entry(
            "minecraft:oak_trapdoor",
            &[("facing", "north"), ("hinge", "left")],
        );
        let out = transform_state(
            &trapdoor,
            Rotation::None,
            Mirror::LeftRight,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "hinge"), Some("left"));
        assert_eq!(property_value(&out, "facing"), Some("south"));
    }

    #[test]
    fn transform_state_stairs_rotation_and_mirror_fix_flag() {
        let stairs = |name: &str,
                      facing: &str,
                      shape: &str,
                      rotation: Rotation,
                      mirror: Mirror,
                      fix: bool| {
            let entry = block_entry(
                name,
                &[("facing", facing), ("shape", shape), ("half", "bottom")],
            );
            let fixes = StateFixes {
                fix_stairs_mirror: fix,
                ..StateFixes::default()
            };
            let out = transform_state(&entry, rotation, mirror, fixes);
            (
                property_value(&out, "facing").unwrap().to_owned(),
                property_value(&out, "shape").unwrap().to_owned(),
            )
        };
        let fixed_cases = [
            (
                "north",
                "outer_left",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "outer_right",
            ),
            (
                "south",
                "inner_left",
                Rotation::None,
                Mirror::LeftRight,
                "north",
                "inner_right",
            ),
            (
                "east",
                "inner_left",
                Rotation::None,
                Mirror::LeftRight,
                "east",
                "inner_right",
            ),
            (
                "east",
                "inner_left",
                Rotation::None,
                Mirror::FrontBack,
                "west",
                "inner_right",
            ),
            (
                "north",
                "outer_right",
                Rotation::None,
                Mirror::FrontBack,
                "north",
                "outer_left",
            ),
            (
                "west",
                "outer_left",
                Rotation::None,
                Mirror::FrontBack,
                "east",
                "outer_right",
            ),
            (
                "north",
                "inner_left",
                Rotation::Clockwise90,
                Mirror::None,
                "east",
                "inner_left",
            ),
            (
                "north",
                "inner_left",
                Rotation::Clockwise90,
                Mirror::LeftRight,
                "west",
                "inner_right",
            ),
            (
                "north",
                "straight",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "straight",
            ),
            (
                "east",
                "straight",
                Rotation::None,
                Mirror::LeftRight,
                "east",
                "straight",
            ),
        ];
        for (facing, shape, rotation, mirror, expected_facing, expected_shape) in fixed_cases {
            assert_eq!(
                stairs(
                    "minecraft:oak_stairs",
                    facing,
                    shape,
                    rotation,
                    mirror,
                    true
                ),
                (expected_facing.to_owned(), expected_shape.to_owned()),
                "{facing} {shape} {rotation:?} {mirror:?}"
            );
        }
        // Rotation never changes the stair shape.
        assert_eq!(
            stairs(
                "minecraft:purpur_stairs",
                "north",
                "outer_right",
                Rotation::Clockwise270,
                Mirror::None,
                true
            ),
            ("west".to_owned(), "outer_right".to_owned())
        );

        let vanilla_cases = [
            (
                "north",
                "inner_left",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "inner_right",
            ),
            (
                "south",
                "outer_left",
                Rotation::None,
                Mirror::LeftRight,
                "north",
                "outer_right",
            ),
            (
                "north",
                "straight",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "straight",
            ),
            (
                "east",
                "inner_left",
                Rotation::None,
                Mirror::LeftRight,
                "east",
                "inner_left",
            ),
            (
                "east",
                "outer_left",
                Rotation::None,
                Mirror::LeftRight,
                "east",
                "outer_left",
            ),
            (
                "east",
                "inner_left",
                Rotation::None,
                Mirror::FrontBack,
                "west",
                "inner_left",
            ),
            (
                "east",
                "outer_left",
                Rotation::None,
                Mirror::FrontBack,
                "west",
                "outer_right",
            ),
            (
                "west",
                "outer_right",
                Rotation::None,
                Mirror::FrontBack,
                "east",
                "outer_left",
            ),
            (
                "north",
                "inner_left",
                Rotation::None,
                Mirror::FrontBack,
                "north",
                "inner_left",
            ),
            (
                "north",
                "inner_left",
                Rotation::Clockwise90,
                Mirror::LeftRight,
                "west",
                "inner_right",
            ),
            (
                "east",
                "inner_left",
                Rotation::Clockwise180,
                Mirror::None,
                "west",
                "inner_left",
            ),
            (
                "north",
                "outer_right",
                Rotation::Clockwise270,
                Mirror::None,
                "west",
                "outer_right",
            ),
        ];
        for (facing, shape, rotation, mirror, expected_facing, expected_shape) in vanilla_cases {
            assert_eq!(
                stairs(
                    "minecraft:oak_stairs",
                    facing,
                    shape,
                    rotation,
                    mirror,
                    false
                ),
                (expected_facing.to_owned(), expected_shape.to_owned()),
                "{facing} {shape} {rotation:?} {mirror:?}"
            );
        }
    }

    #[test]
    fn transform_state_chest_type_fix_flag() {
        let chest = |name: &str,
                     facing: &str,
                     chest_type: &str,
                     rotation: Rotation,
                     mirror: Mirror,
                     fix: bool| {
            let entry = block_entry(
                name,
                &[
                    ("facing", facing),
                    ("type", chest_type),
                    ("waterlogged", "false"),
                ],
            );
            let fixes = StateFixes {
                fix_chest_mirror: fix,
                ..StateFixes::default()
            };
            let out = transform_state(&entry, rotation, mirror, fixes);
            (
                property_value(&out, "facing").unwrap().to_owned(),
                property_value(&out, "type").unwrap().to_owned(),
            )
        };
        let fixed_cases = [
            (
                "minecraft:chest",
                "north",
                "left",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "right",
            ),
            (
                "minecraft:chest",
                "north",
                "left",
                Rotation::None,
                Mirror::FrontBack,
                "north",
                "right",
            ),
            (
                "minecraft:chest",
                "east",
                "right",
                Rotation::None,
                Mirror::FrontBack,
                "west",
                "left",
            ),
            (
                "minecraft:chest",
                "north",
                "left",
                Rotation::Clockwise90,
                Mirror::None,
                "east",
                "left",
            ),
            (
                "minecraft:chest",
                "north",
                "left",
                Rotation::Clockwise90,
                Mirror::LeftRight,
                "west",
                "right",
            ),
            (
                "minecraft:chest",
                "north",
                "single",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "single",
            ),
            (
                "minecraft:trapped_chest",
                "north",
                "right",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "left",
            ),
        ];
        for (name, facing, chest_type, rotation, mirror, expected_facing, expected_type) in
            fixed_cases
        {
            assert_eq!(
                chest(name, facing, chest_type, rotation, mirror, true),
                (expected_facing.to_owned(), expected_type.to_owned()),
                "{name} {facing} {chest_type} {rotation:?} {mirror:?}"
            );
        }
        let vanilla_cases = [
            (
                "minecraft:chest",
                "north",
                "left",
                Rotation::None,
                Mirror::LeftRight,
                "south",
                "left",
            ),
            (
                "minecraft:chest",
                "north",
                "right",
                Rotation::None,
                Mirror::FrontBack,
                "north",
                "right",
            ),
            (
                "minecraft:trapped_chest",
                "north",
                "left",
                Rotation::Clockwise90,
                Mirror::None,
                "east",
                "left",
            ),
            (
                "minecraft:chest",
                "north",
                "left",
                Rotation::Clockwise90,
                Mirror::LeftRight,
                "west",
                "left",
            ),
        ];
        for (name, facing, chest_type, rotation, mirror, expected_facing, expected_type) in
            vanilla_cases
        {
            assert_eq!(
                chest(name, facing, chest_type, rotation, mirror, false),
                (expected_facing.to_owned(), expected_type.to_owned()),
                "{name} {facing} {chest_type} {rotation:?} {mirror:?}"
            );
        }

        // Piston head `type` is not a chest type and stays untouched.
        let piston = block_entry(
            "minecraft:piston_head",
            &[("facing", "north"), ("type", "sticky"), ("short", "false")],
        );
        let out = transform_state(
            &piston,
            Rotation::None,
            Mirror::LeftRight,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "type"), Some("sticky"));
        assert_eq!(property_value(&out, "facing"), Some("south"));
        let piston_left = block_entry("minecraft:piston_head", &[("type", "left")]);
        let out = transform_state(
            &piston_left,
            Rotation::None,
            Mirror::LeftRight,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "type"), Some("left"));
    }

    #[test]
    fn transform_state_rails_rotation_mirror_and_cw180_fix() {
        let rail = |shape: &str, rotation: Rotation, mirror: Mirror, name: &str, fix: bool| {
            let entry = block_entry(name, &[("shape", shape), ("waterlogged", "false")]);
            let fixes = StateFixes {
                fix_rail_rotations: fix,
                ..StateFixes::default()
            };
            let out = transform_state(&entry, rotation, mirror, fixes);
            property_value(&out, "shape").unwrap().to_owned()
        };

        let cw90 = [
            ("north_south", "east_west"),
            ("east_west", "north_south"),
            ("ascending_east", "ascending_south"),
            ("ascending_south", "ascending_west"),
            ("ascending_west", "ascending_north"),
            ("ascending_north", "ascending_east"),
            ("south_east", "south_west"),
            ("south_west", "north_west"),
            ("north_west", "north_east"),
            ("north_east", "south_east"),
        ];
        for (input, expected) in cw90 {
            assert_eq!(
                rail(
                    input,
                    Rotation::Clockwise90,
                    Mirror::None,
                    "minecraft:rail",
                    true
                ),
                expected,
                "CW90 {input}"
            );
        }
        let cw180 = [
            ("north_south", "north_south"),
            ("east_west", "east_west"),
            ("ascending_east", "ascending_west"),
            ("ascending_west", "ascending_east"),
            ("ascending_north", "ascending_south"),
            ("ascending_south", "ascending_north"),
            ("south_east", "north_west"),
            ("north_west", "south_east"),
            ("south_west", "north_east"),
            ("north_east", "south_west"),
        ];
        for (input, expected) in cw180 {
            assert_eq!(
                rail(
                    input,
                    Rotation::Clockwise180,
                    Mirror::None,
                    "minecraft:rail",
                    true
                ),
                expected,
                "CW180 {input}"
            );
        }
        let cw270 = [
            ("north_south", "east_west"),
            ("east_west", "north_south"),
            ("ascending_east", "ascending_north"),
            ("ascending_north", "ascending_west"),
            ("ascending_west", "ascending_south"),
            ("ascending_south", "ascending_east"),
            ("south_east", "north_east"),
            ("north_east", "north_west"),
            ("north_west", "south_west"),
            ("south_west", "south_east"),
        ];
        for (input, expected) in cw270 {
            assert_eq!(
                rail(
                    input,
                    Rotation::Clockwise270,
                    Mirror::None,
                    "minecraft:rail",
                    true
                ),
                expected,
                "CW270 {input}"
            );
        }
        let left_right = [
            ("north_south", "north_south"),
            ("east_west", "east_west"),
            ("ascending_north", "ascending_south"),
            ("ascending_south", "ascending_north"),
            ("ascending_east", "ascending_east"),
            ("ascending_west", "ascending_west"),
            ("south_east", "north_east"),
            ("north_east", "south_east"),
            ("south_west", "north_west"),
            ("north_west", "south_west"),
        ];
        for (input, expected) in left_right {
            assert_eq!(
                rail(
                    input,
                    Rotation::None,
                    Mirror::LeftRight,
                    "minecraft:rail",
                    true
                ),
                expected,
                "LeftRight {input}"
            );
        }
        let front_back = [
            ("north_south", "north_south"),
            ("east_west", "east_west"),
            ("ascending_north", "ascending_north"),
            ("ascending_south", "ascending_south"),
            ("ascending_east", "ascending_west"),
            ("ascending_west", "ascending_east"),
            ("south_east", "south_west"),
            ("south_west", "south_east"),
            ("north_west", "north_east"),
            ("north_east", "north_west"),
        ];
        for (input, expected) in front_back {
            assert_eq!(
                rail(
                    input,
                    Rotation::None,
                    Mirror::FrontBack,
                    "minecraft:rail",
                    true
                ),
                expected,
                "FrontBack {input}"
            );
        }
        // Mirror first, then rotate.
        assert_eq!(
            rail(
                "north_east",
                Rotation::Clockwise90,
                Mirror::LeftRight,
                "minecraft:rail",
                true
            ),
            "south_west"
        );
        assert_eq!(
            rail(
                "ascending_north",
                Rotation::Clockwise90,
                Mirror::FrontBack,
                "minecraft:rail",
                true
            ),
            "ascending_east"
        );
        assert_eq!(
            rail(
                "diagonal",
                Rotation::Clockwise90,
                Mirror::LeftRight,
                "minecraft:rail",
                true
            ),
            "diagonal"
        );

        // With the fix off, powered/detector/activator rails have vanilla's CW180
        // straight-rail swap; plain rails stay correct either way.
        let buggy = [
            "minecraft:powered_rail",
            "minecraft:detector_rail",
            "minecraft:activator_rail",
        ];
        for name in buggy {
            assert_eq!(
                rail(
                    "north_south",
                    Rotation::Clockwise180,
                    Mirror::None,
                    name,
                    false
                ),
                "east_west",
                "{name}"
            );
            assert_eq!(
                rail(
                    "east_west",
                    Rotation::Clockwise180,
                    Mirror::None,
                    name,
                    false
                ),
                "north_south",
                "{name}"
            );
            assert_eq!(
                rail(
                    "north_south",
                    Rotation::Clockwise180,
                    Mirror::LeftRight,
                    name,
                    false
                ),
                "east_west",
                "{name}"
            );
            assert_eq!(
                rail(
                    "ascending_east",
                    Rotation::Clockwise180,
                    Mirror::None,
                    name,
                    false
                ),
                "ascending_west",
                "{name}"
            );
            assert_eq!(
                rail(
                    "north_south",
                    Rotation::Clockwise90,
                    Mirror::None,
                    name,
                    false
                ),
                "east_west",
                "{name}"
            );
            assert_eq!(
                rail(
                    "north_south",
                    Rotation::Clockwise180,
                    Mirror::None,
                    name,
                    true
                ),
                "north_south",
                "{name}"
            );
            assert_eq!(
                rail(
                    "east_west",
                    Rotation::Clockwise180,
                    Mirror::None,
                    name,
                    true
                ),
                "east_west",
                "{name}"
            );
        }
        assert_eq!(
            rail(
                "north_south",
                Rotation::Clockwise180,
                Mirror::None,
                "minecraft:rail",
                false
            ),
            "north_south"
        );
        assert_eq!(
            rail(
                "east_west",
                Rotation::Clockwise180,
                Mirror::None,
                "minecraft:rail",
                false
            ),
            "east_west"
        );
    }

    #[test]
    fn transform_state_directional_connections_permute() {
        let input = block_entry(
            "minecraft:cobblestone_wall",
            &[
                ("north", "a"),
                ("east", "b"),
                ("south", "c"),
                ("west", "d"),
                ("up", "true"),
                ("waterlogged", "false"),
            ],
        );
        let cases = [
            (Rotation::Clockwise90, Mirror::None, ["d", "a", "b", "c"]),
            (Rotation::Clockwise180, Mirror::None, ["c", "d", "a", "b"]),
            (Rotation::Clockwise270, Mirror::None, ["b", "c", "d", "a"]),
            (Rotation::None, Mirror::LeftRight, ["c", "b", "a", "d"]),
            (Rotation::None, Mirror::FrontBack, ["a", "d", "c", "b"]),
            (
                Rotation::Clockwise90,
                Mirror::LeftRight,
                ["d", "c", "b", "a"],
            ),
        ];
        for (rotation, mirror, expected) in cases {
            let out = transform_state(&input, rotation, mirror, StateFixes::default());
            let props: Vec<(&str, &str)> = out
                .properties
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            assert_eq!(
                props,
                vec![
                    ("north", expected[0]),
                    ("east", expected[1]),
                    ("south", expected[2]),
                    ("west", expected[3]),
                    ("up", "true"),
                    ("waterlogged", "false"),
                ],
                "{rotation:?} {mirror:?}"
            );
        }
    }

    #[test]
    fn transform_state_crafter_and_jigsaw_orientation() {
        let crafter = block_entry(
            "minecraft:crafter",
            &[
                ("orientation", "north_up"),
                ("crafting", "true"),
                ("triggered", "false"),
            ],
        );
        let cases = [
            (Rotation::Clockwise90, Mirror::None, "east_up"),
            (Rotation::Clockwise180, Mirror::None, "south_up"),
            (Rotation::Clockwise270, Mirror::None, "west_up"),
            (Rotation::None, Mirror::LeftRight, "south_up"),
            (Rotation::None, Mirror::FrontBack, "north_up"),
            (Rotation::Clockwise90, Mirror::LeftRight, "west_up"),
        ];
        for (rotation, mirror, expected) in cases {
            let out = transform_state(&crafter, rotation, mirror, StateFixes::default());
            assert_eq!(
                property_value(&out, "orientation"),
                Some(expected),
                "{rotation:?} {mirror:?}"
            );
            assert_eq!(property_value(&out, "crafting"), Some("true"));
            assert_eq!(property_value(&out, "triggered"), Some("false"));
        }

        let jigsaw = block_entry("minecraft:jigsaw", &[("orientation", "up_east")]);
        let out = transform_state(
            &jigsaw,
            Rotation::None,
            Mirror::FrontBack,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "orientation"), Some("up_west"));
        // LeftRight flips N/S, so E/W tokens are fixed.
        let out = transform_state(
            &jigsaw,
            Rotation::None,
            Mirror::LeftRight,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "orientation"), Some("up_east"));
        let out = transform_state(
            &jigsaw,
            Rotation::Clockwise90,
            Mirror::None,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "orientation"), Some("up_south"));

        let down_west = block_entry("minecraft:crafter", &[("orientation", "down_west")]);
        let out = transform_state(
            &down_west,
            Rotation::Clockwise90,
            Mirror::None,
            StateFixes::default(),
        );
        assert_eq!(property_value(&out, "orientation"), Some("down_north"));

        for malformed in ["north", "north_up_extra", "sideways_up"] {
            let entry = block_entry("minecraft:crafter", &[("orientation", malformed)]);
            let out = transform_state(
                &entry,
                Rotation::Clockwise90,
                Mirror::LeftRight,
                StateFixes::default(),
            );
            assert_eq!(
                property_value(&out, "orientation"),
                Some(malformed),
                "{malformed}"
            );
        }
    }

    #[test]
    fn place_settings_fix_flags_default_true_and_thread_into_placement() {
        let defaults = PlaceSettings::default();
        assert!(defaults.fix_rail_rotations);
        assert!(defaults.fix_stairs_mirror);
        assert!(defaults.fix_chest_mirror);
        assert_eq!(StateFixes::from_settings(&defaults), StateFixes::default());

        let litematic = parse_decoded(&single_state_root(
            [0, 0, 0],
            "minecraft:chest",
            &[("facing", "north"), ("type", "left")],
        ));
        let fixed = litematic.placement(&PlaceSettings {
            mirror: Mirror::LeftRight,
            ..PlaceSettings::default()
        });
        assert_eq!(
            property_value(&fixed.blocks[0].state, "type"),
            Some("right")
        );
        assert_eq!(
            property_value(&fixed.blocks[0].state, "facing"),
            Some("south")
        );
        let unflagged = litematic.placement(&PlaceSettings {
            mirror: Mirror::LeftRight,
            fix_chest_mirror: false,
            ..PlaceSettings::default()
        });
        assert_eq!(
            property_value(&unflagged.blocks[0].state, "type"),
            Some("left")
        );

        let litematic = parse_decoded(&single_state_root(
            [0, 0, 0],
            "minecraft:powered_rail",
            &[("shape", "north_south"), ("powered", "false")],
        ));
        let bugged = litematic.placement(&PlaceSettings {
            rotation: Rotation::Clockwise180,
            fix_rail_rotations: false,
            ..PlaceSettings::default()
        });
        assert_eq!(
            property_value(&bugged.blocks[0].state, "shape"),
            Some("east_west")
        );
        let fixed = litematic.placement(&PlaceSettings {
            rotation: Rotation::Clockwise180,
            fix_rail_rotations: true,
            ..PlaceSettings::default()
        });
        assert_eq!(
            property_value(&fixed.blocks[0].state, "shape"),
            Some("north_south")
        );

        let litematic = parse_decoded(&single_state_root(
            [0, 0, 0],
            "minecraft:oak_stairs",
            &[
                ("facing", "east"),
                ("shape", "inner_left"),
                ("half", "bottom"),
            ],
        ));
        let fixed = litematic.placement(&PlaceSettings {
            mirror: Mirror::LeftRight,
            fix_stairs_mirror: true,
            ..PlaceSettings::default()
        });
        assert_eq!(
            property_value(&fixed.blocks[0].state, "shape"),
            Some("inner_right")
        );
        let unflagged = litematic.placement(&PlaceSettings {
            mirror: Mirror::LeftRight,
            fix_stairs_mirror: false,
            ..PlaceSettings::default()
        });
        assert_eq!(
            property_value(&unflagged.blocks[0].state, "shape"),
            Some("inner_left")
        );
    }

    #[test]
    fn chest_mirror_fix_swaps_block_entity_data_for_placement_mirrors() {
        let chest_nbt = |name: &str| {
            Tag::compound([
                ("id", Tag::string("minecraft:chest")),
                ("CustomName", Tag::string(name)),
            ])
        };
        let tile = |pos: [i32; 3], name: &str| {
            Tag::compound([("pos", Tag::int_array(pos)), ("nbt", chest_nbt(name))])
        };
        let root = Tag::compound([(
            "Regions",
            Tag::compound([(
                "R",
                Tag::compound([
                    ("Position", int_xyz(0, 0, 0)),
                    ("Size", int_xyz(2, 1, 1)),
                    (
                        "BlockStatePalette",
                        Tag::list(vec![
                            state(
                                "minecraft:chest",
                                &[
                                    ("facing", "north"),
                                    ("type", "left"),
                                    ("waterlogged", "false"),
                                ],
                            ),
                            state(
                                "minecraft:chest",
                                &[
                                    ("facing", "north"),
                                    ("type", "right"),
                                    ("waterlogged", "false"),
                                ],
                            ),
                        ]),
                    ),
                    ("BlockStates", Tag::long_array(encode_classic(&[0, 1], 2))),
                    (
                        "TileEntities",
                        Tag::list(vec![tile([0, 0, 0], "left"), tile([1, 0, 0], "right")]),
                    ),
                ]),
            )]),
        )]);
        let litematic = parse_decoded(&root);
        let placement = litematic.placement(&PlaceSettings {
            origin: [10, 64, 20],
            mirror: Mirror::LeftRight,
            ..PlaceSettings::default()
        });
        assert_eq!(placement.blocks.len(), 2);
        assert_eq!(placement.block_entities.len(), 2);
        assert_eq!(placement.block_entities[0].0, [10, 64, 20]);
        assert_eq!(placement.block_entities[1].0, [11, 64, 20]);
        assert_eq!(custom_name(&placement.block_entities[0].1), Some("right"));
        assert_eq!(custom_name(&placement.block_entities[1].1), Some("left"));
        assert_eq!(
            property_value(&placement.blocks[0].state, "type"),
            Some("right")
        );
        assert_eq!(
            property_value(&placement.blocks[0].state, "facing"),
            Some("south")
        );
        assert_eq!(
            property_value(&placement.blocks[1].state, "type"),
            Some("left")
        );

        let unflagged = litematic.placement(&PlaceSettings {
            origin: [10, 64, 20],
            mirror: Mirror::LeftRight,
            fix_chest_mirror: false,
            ..PlaceSettings::default()
        });
        assert_eq!(custom_name(&unflagged.block_entities[0].1), Some("left"));
        assert_eq!(custom_name(&unflagged.block_entities[1].1), Some("right"));
        assert_eq!(
            property_value(&unflagged.blocks[0].state, "type"),
            Some("left")
        );

        let unmirrored = litematic.placement(&PlaceSettings {
            origin: [10, 64, 20],
            mirror: Mirror::None,
            ..PlaceSettings::default()
        });
        assert_eq!(custom_name(&unmirrored.block_entities[0].1), Some("left"));
        assert_eq!(custom_name(&unmirrored.block_entities[1].1), Some("right"));

        // A subregion-only mirror does not trigger the placement-level chest swap.
        let mut sub_regions = SubRegions::new();
        sub_regions.insert(
            "R".to_owned(),
            SubRegionSettings {
                mirror: Mirror::LeftRight,
                ..SubRegionSettings::default()
            },
        );
        let sub_only = litematic.placement(&PlaceSettings {
            origin: [10, 64, 20],
            sub_regions,
            ..PlaceSettings::default()
        });
        assert_eq!(custom_name(&sub_only.block_entities[0].1), Some("left"));
        assert_eq!(custom_name(&sub_only.block_entities[1].1), Some("right"));
        assert_eq!(
            property_value(&sub_only.blocks[0].state, "type"),
            Some("right")
        );
    }

    #[test]
    fn decode_block_states_reads_the_classic_packing() {
        let values: Vec<u32> = (0..45).map(|index| (index % 5) as u32).collect();
        let longs = encode_classic(&values, 5);
        assert_eq!(longs.len(), 3);
        assert_eq!(
            decode_block_states(&longs, 5, values.len()).unwrap(),
            values
        );
    }

    #[test]
    fn decode_block_states_falls_back_to_compact_cross_long_values() {
        // palette_len 5 -> bits 3; classic packs 21 values per long. In the compact stream
        // index 21 starts at bit 63 and spans long 0 bit 63 and long 1 bits 0..1.
        let mut values = vec![0u32; 24];
        values[0] = 1;
        values[21] = 2;
        values[22] = 1;
        values[23] = 4;
        let longs = encode_compact(&values, 5);
        assert_eq!(longs.len(), 2);
        // Classic reads long 1 offset 0 for index 21 and sees 5, out of range for the
        // palette, so the decoder must fall back to the compact stream.
        assert_eq!(
            decode_block_states(&longs, 5, values.len()).unwrap(),
            values
        );
    }

    #[test]
    fn decode_block_states_handles_five_bit_compact_boundaries() {
        // palette_len 17 -> bits 5; classic packs 12 values per long. Compact index 12
        // spans long 0 bits 60..63 and long 1 bit 0.
        let mut values = vec![0u32; 14];
        values[1] = 16;
        values[12] = 16;
        values[13] = 8;
        let longs = encode_compact(&values, 17);
        assert_eq!(longs.len(), 2);
        assert_eq!(
            decode_block_states(&longs, 17, values.len()).unwrap(),
            values
        );
    }

    #[test]
    fn decode_block_states_rejects_empty_palette_short_arrays_and_bad_indices() {
        assert_eq!(decode_block_states(&[], 5, 0).unwrap(), Vec::<u32>::new());
        assert!(decode_block_states(&[0], 0, 1).is_err());
        assert_eq!(decode_block_states(&[0], 1, 1).unwrap(), vec![0]);
        assert!(decode_block_states(&[1], 1, 1).is_err());
        assert!(decode_block_states(&[], 5, 1).is_err());
        assert!(decode_block_states(&[-1], 3, 3).is_err());
        let values = [0u32, 1, 2, 0];
        let longs = encode_classic(&values, 3);
        assert_eq!(decode_block_states(&longs, 3, 4).unwrap(), values.to_vec());
        assert!(decode_block_states(&longs[..0], 3, 4).is_err());
    }

    #[test]
    fn parse_rejects_malformed_litematics() {
        assert!(parse_litematic(&Tag::int(1)).is_err());
        assert!(parse_litematic(&Tag::compound(Vec::<(String, Tag)>::new())).is_err());
        assert!(parse_litematic(&Tag::compound([("Regions", Tag::int(1))])).is_err());
        assert!(
            parse_litematic(&Tag::compound([(
                "Regions",
                Tag::compound([("R", Tag::int(1))])
            )]))
            .is_err()
        );

        let root = |region: Tag| Tag::compound([("Regions", Tag::compound([("R", region)]))]);
        let entries: Vec<(&str, Tag)> = vec![
            ("Position", int_xyz(0, 0, 0)),
            ("Size", int_xyz(1, 1, 1)),
            (
                "BlockStatePalette",
                Tag::list(vec![state("minecraft:stone", &[])]),
            ),
        ];
        let without = |key: &str| -> Tag {
            Tag::compound(
                entries
                    .iter()
                    .filter(|(name, _)| *name != key)
                    .map(|(name, value)| ((*name).to_owned(), value.clone()))
                    .collect::<Vec<(String, Tag)>>(),
            )
        };
        assert!(parse_litematic(&root(without("Position"))).is_err());
        assert!(parse_litematic(&root(without("Size"))).is_err());
        assert!(parse_litematic(&root(without("BlockStatePalette"))).is_err());
        assert!(parse_litematic(&root(Tag::compound([("Size", int_xyz(1, 1, 1))]))).is_err());

        let replace = |key: &str, value: Tag| -> Tag {
            Tag::compound(
                entries
                    .iter()
                    .map(|(name, old)| {
                        if *name == key {
                            ((*name).to_owned(), value.clone())
                        } else {
                            ((*name).to_owned(), old.clone())
                        }
                    })
                    .collect::<Vec<(String, Tag)>>(),
            )
        };
        assert!(
            parse_litematic(&root(replace(
                "Position",
                Tag::compound([("x", Tag::int(0)), ("y", Tag::int(0))])
            )))
            .is_err()
        );
        assert!(
            parse_litematic(&root(replace(
                "Position",
                Tag::compound([
                    ("x", Tag::string("0")),
                    ("y", Tag::int(0)),
                    ("z", Tag::int(0)),
                ])
            )))
            .is_err()
        );
        assert!(parse_litematic(&root(replace("Size", int_xyz(0, 1, 1)))).is_err());
        // A signed size is normalised to a positive extent from its minimum corner.
        let negative = parse_litematic(&root(replace("Size", int_xyz(1, -1, 1)))).unwrap();
        assert_eq!(negative.regions[0].position, [0, 0, 0]);
        assert_eq!(negative.regions[0].size, [1, 1, 1]);
        assert!(parse_litematic(&root(replace("BlockStatePalette", Tag::int(1)))).is_err());
        assert!(
            parse_litematic(&root(replace(
                "BlockStatePalette",
                Tag::list(vec![Tag::int(1)])
            )))
            .is_err()
        );
        assert!(
            parse_litematic(&root(replace(
                "BlockStatePalette",
                Tag::list(vec![Tag::compound([("Name", Tag::int(1))])])
            )))
            .is_err()
        );
        assert!(
            parse_litematic(&root(replace(
                "BlockStatePalette",
                Tag::list(vec![Tag::compound([("Properties", Tag::int(1))])])
            )))
            .is_err()
        );
        assert!(
            parse_litematic(&root(replace(
                "BlockStatePalette",
                Tag::list(vec![Tag::compound([
                    ("Name", Tag::string("minecraft:stone")),
                    ("Properties", Tag::int(1)),
                ])])
            )))
            .is_err()
        );
        assert!(
            parse_litematic(&root(replace(
                "BlockStatePalette",
                Tag::list(vec![Tag::compound([
                    ("Name", Tag::string("minecraft:oak_stairs")),
                    ("Properties", Tag::compound([("facing", Tag::int(1))])),
                ])])
            )))
            .is_err()
        );

        let mut with_states = entries.clone();
        with_states.push(("BlockStates", Tag::string("not a long array")));
        assert!(parse_litematic(&root(Tag::compound(with_states))).is_err());
        let mut with_tiles = entries.clone();
        with_tiles.push(("TileEntities", Tag::list(vec![Tag::int(1)])));
        assert!(parse_litematic(&root(Tag::compound(with_tiles))).is_err());
        let mut with_tiles_not_list = entries.clone();
        with_tiles_not_list.push(("TileEntities", Tag::int(1)));
        assert!(parse_litematic(&root(Tag::compound(with_tiles_not_list))).is_err());
        let mut with_entities = entries.clone();
        with_entities.push(("Entities", Tag::list(vec![Tag::int(1)])));
        assert!(parse_litematic(&root(Tag::compound(with_entities))).is_err());
        let mut with_entities_not_list = entries.clone();
        with_entities_not_list.push(("Entities", Tag::int(1)));
        assert!(parse_litematic(&root(Tag::compound(with_entities_not_list))).is_err());

        let with_metadata = |metadata: Tag| -> Tag {
            Tag::compound([
                ("Metadata", metadata),
                (
                    "Regions",
                    Tag::compound([("R", Tag::compound(entries.clone()))]),
                ),
            ])
        };
        assert!(parse_litematic(&with_metadata(Tag::int(1))).is_err());
        assert!(parse_litematic(&with_metadata(Tag::compound([("Name", Tag::int(1))]))).is_err());
        assert!(
            parse_litematic(&with_metadata(Tag::compound([(
                "EnclosingSize",
                Tag::int(1)
            )])))
            .is_err()
        );
        assert!(
            parse_litematic(&with_metadata(Tag::compound([(
                "EnclosingSize",
                Tag::compound([("x", Tag::int(1)), ("y", Tag::int(2))])
            )])))
            .is_err()
        );
        assert!(
            parse_litematic(&with_metadata(Tag::compound([(
                "EnclosingSize",
                int_xyz(1, 2, 3)
            )])))
            .is_ok()
        );

        let minimal = network_roundtrip(&Tag::compound([(
            "Regions",
            Tag::compound([("R", Tag::compound(entries.clone()))]),
        )]));
        assert!(parse_litematic(&minimal).is_ok());
    }
}
