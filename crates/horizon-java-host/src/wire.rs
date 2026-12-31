//! The shared buffers Horizon and the Java side trade, all little-endian: the per-tick snapshot Horizon
//! writes (`dev.horizon.host.Bridge.SNAPSHOT`), the world block/fluid snapshot (`Bridge.WORLD`, read by
//! `dev.horizon.facade.HorizonWorld`), the draw list the mods fill each frame (`dev.horizon.facade.DrawList`),
//! the world draw list (`dev.horizon.facade.WorldDrawList`) and the outbox of clicks, messages and custom
//! payloads (`dev.horizon.facade.Outbox`). The Java classes document the same layouts; keep both sides in step.

/// Snapshot field offsets (`Bridge.S_*`), then the slot array, cooldown tail and optional
/// raw stack NBT tail.
///
/// Fixed header (192 bytes): `VERSION` 0, `FLAGS` 4, `POS` 8 (3 × f64), `OLD` 32 (3 × f64),
/// `ROT` 56 (2 × f32), `VEL` 64 (3 × f64), `TIME` 88 (2 × i64), `MODE` 104, `SELECTED` 108,
/// `CONTAINER` 112, `STATE` 116, `CARRIED` 120 (a 24-byte stack, 120..144), `HIT` 144 (`kind` at
/// 144, `pos` x/y/z at 148/152/156, `face` at 160), `ENTITIES` 164, `HIT_AT` 168 (3 × f64,
/// 168..192), `SLOTS` 192 (the slot count). `SLOTS + 4` starts the `STACK`-byte stacks, followed by
/// `int cooldown_tick`, `int cooldown_count` and per cooldown a `short` UTF-8 byte length, the
/// group bytes, `int start` and `int end`.
///
/// Format version 2 adds an optional sparse stack raw-NBT tail after the cooldowns, present when
/// `FLAGS` has `F_STACK_NBT`: `i32 count`, then per entry `u16 index` (0 = carried, `1 + i` =
/// `slots[i]`, strictly increasing and at most `slots.len()`), `u16 byte_len` and `byte_len`
/// network NBT bytes. A snapshot with no stack NBT is byte-for-byte the version 1 layout (only
/// `VERSION` differs), so `snapshot_len` stays unchanged.
pub mod snap {
    pub const VERSION: usize = 0;
    pub const FORMAT_VERSION: i32 = 2;
    pub const FLAGS: usize = 4;
    pub const POS: usize = 8;
    pub const OLD: usize = 32;
    pub const ROT: usize = 56;
    pub const VEL: usize = 64;
    pub const TIME: usize = 88;
    pub const MODE: usize = 104;
    pub const SELECTED: usize = 108;
    pub const CONTAINER: usize = 112;
    pub const STATE: usize = 116;
    pub const CARRIED: usize = 120;
    pub const HIT: usize = 144;
    pub const ENTITIES: usize = 164;
    pub const HIT_AT: usize = 168;
    pub const SLOTS: usize = 192;
    /// Bytes per stack: item index, count, own max stack size (0: the item's), components hash,
    /// damage, max damage (0: not damageable / the item's).
    pub const STACK: usize = 24;
    pub const F_GROUND: u32 = 1;
    pub const F_CROUCH: u32 = 2;
    pub const F_SPRINT: u32 = 4;
    /// The snapshot carries the sparse raw stack NBT tail after the cooldowns.
    pub const F_STACK_NBT: u32 = 8;
    /// Largest raw stack NBT byte array the tail may carry (same limit as item NBT).
    pub const MAX_STACK_NBT: usize = super::world::MAX_ITEM_NBT;
}

/// World snapshot header offsets and constants (`Bridge.WORLD`, `HorizonWorld`).
///
/// Format version 8 appends each entity's variant, ownership, leash and villager-XP fields
/// after `equipment`: `variant: u8`, `variant2: u8`, `variant3: u8`, `color: u8`, `size: i16`,
/// `variant_id: str` (may be empty), `owner_present: u8` (0/1; when 1 `owner_hi: u64`,
/// `owner_lo: u64`), `leash_holder: i32` (>= -1), `leash_pos_present: u8` (0/1; when 1
/// `x: i32`, `y: i32`, `z: i32`), `entity_flags: u8` (1 tame, 2 sitting, 4 sheared, 8 saddled,
/// 16 chested, 32 playerCreated, 64 charged, 128 lying) and `villager_xp: i32`. Version 7 added
/// each entity's component JSON name (`name_json`, another `str` after `name`) and the
/// raw-NBT-with-payload block entity payload kind (9). Version 6 added the entity extras after
/// `name` (velocity, pose, absorption, vehicle, passengers, effects and equipment) and extended
/// item records with damage, max damage and NBT. Version 5 moved `CHUNK_MASK` from a `u16` at
/// 52 to a `u32` at 84 (bytes 52..54 are zero padding now); every other header offset is
/// unchanged.
pub mod world {
    pub const VERSION: u32 = 8;
    /// Bytes of the fixed header (followed by palette, block sections, light sections, biome palette,
    /// biome sections, heightmaps, entity types, entities, block entity types, block entities).
    pub const HEADER: usize = 96;
    /// Capacity of `Bridge.WORLD`, in bytes.
    pub const BUFFER_LEN: usize = 16 << 20;
    /// Cells in one 16×16×16 section, ordered `(y << 8) | (z << 4) | x`.
    pub const SECTION_CELLS: usize = 4096;
    /// Quart cells in one section's 4×4×4 biome grid, ordered `(qy << 4) | (qz << 2) | qx`.
    pub const BIOME_SECTION_CELLS: usize = 64;
    pub const SECTION_UNIFORM: u8 = 0;
    pub const SECTION_RAW: u8 = 1;
    pub const SECTION_RLE: u8 = 2;

    pub const TOTAL_LEN: usize = 0;
    pub const FORMAT_VERSION: usize = 4;
    pub const SEQUENCE: usize = 8;
    pub const ORIGIN_X: usize = 16;
    pub const MIN_Y: usize = 20;
    pub const ORIGIN_Z: usize = 24;
    pub const SIZE_X: usize = 28;
    pub const SIZE_Z: usize = 32;
    pub const HEIGHT: usize = 36;
    pub const LOGICAL_HEIGHT: usize = 40;
    pub const AMBIENT_LIGHT: usize = 44;
    pub const CHUNKS_X: usize = 48;
    pub const CHUNKS_Z: usize = 50;
    pub const SECTION_COUNT_Y: usize = 54;
    pub const PALETTE_COUNT: usize = 56;
    pub const SECTION_COUNT: usize = 60;
    pub const HEIGHTMAP_COLUMNS: usize = 64;
    pub const DIM_FLAGS: usize = 68;
    pub const ENTITY_COUNT: usize = 72;
    pub const ENTITY_TYPE_COUNT: usize = 76;
    pub const BIOME_PALETTE_COUNT: usize = 80;
    /// `u32` chunk mask: bit `(cz * chunks_x + cx)` set when that chunk column is loaded (version 5;
    /// bytes 84..88 were padding before).
    pub const CHUNK_MASK: usize = 84;
    pub const BLOCK_ENTITY_TYPE_COUNT: usize = 88;
    pub const BLOCK_ENTITY_COUNT: usize = 92;

    /// `WorldBlock.flags`.
    pub const F_AIR: u8 = 1;
    pub const F_SOLID_RENDER: u8 = 2;
    pub const F_CAN_OCCLUDE: u8 = 4;
    pub const F_FULL_COLLISION: u8 = 8;
    pub const F_SKYLIGHT_DOWN: u8 = 16;
    pub const F_LEGACY_SOLID: u8 = 32;
    pub const F_BLOCK_ENTITY: u8 = 64;
    pub const F_SHAPE_OCCLUSION: u8 = 128;

    /// Header `DIM_FLAGS`.
    pub const DIM_SKYLIGHT: u8 = 1;
    pub const DIM_CEILING: u8 = 2;

    /// `WorldFluid` flags.
    pub const FLUID_SOURCE: u8 = 1;
    pub const FLUID_FALLING: u8 = 2;

    /// `WorldEntityType.flags`.
    pub const TYPE_FIRE_IMMUNE: u8 = 1;

    /// `WorldEntity.flags` (the Java facade mirrors these in `HorizonWorld`).
    pub const ENT_PLAYER: u32 = 1;
    pub const ENT_LIVING: u32 = 2;
    pub const ENT_SELF: u32 = 4;
    pub const ENT_SPECTATOR: u32 = 8;
    pub const ENT_CREATIVE: u32 = 16;
    pub const ENT_ALIVE: u32 = 32;
    pub const ENT_INVISIBLE: u32 = 64;
    pub const ENT_ON_GROUND: u32 = 128;
    pub const ENT_CROUCHING: u32 = 256;
    pub const ENT_SPRINTING: u32 = 512;
    pub const ENT_GLOWING: u32 = 1024;
    pub const ENT_BABY: u32 = 2048;
    pub const ENT_HAS_UUID: u32 = 4096;
    pub const ENT_REMOVED: u32 = 8192;

    /// Block entity payload kinds (the first byte of each record's payload). Each payload starts
    /// with `[kind, version]`; version 2 schemas are documented on [`super::WorldBlockEntityData`].
    pub const BE_KIND_EMPTY: u8 = 0;
    pub const BE_KIND_SIGN: u8 = 1;
    pub const BE_KIND_CONTAINER: u8 = 2;
    pub const BE_KIND_BANNER: u8 = 3;
    pub const BE_KIND_SPAWNER: u8 = 4;
    pub const BE_KIND_COMMAND_BLOCK: u8 = 5;
    pub const BE_KIND_BEEHIVE: u8 = 6;
    pub const BE_KIND_LECTERN: u8 = 7;
    /// Raw block entity NBT (`WorldBlockEntityData::RawNbt`): `[8, 2, nbt_len: u16, nbt bytes]`.
    pub const BE_KIND_RAW_NBT: u8 = 8;
    /// Raw block entity NBT plus the modelled payload (`WorldBlockEntityData::RawNbtWithPayload`):
    /// `[9, 2, raw_len: u16, raw NBT bytes, inner payload bytes]`, where the inner payload is a
    /// full payload record `[kind, version=2, fields...]` of a kind other than `RawNbt(8)` or
    /// `RawNbtWithPayload(9)`, and `raw_len` is 1..=`MAX_ITEM_NBT`.
    pub const BE_KIND_RAW_NBT_WITH_PAYLOAD: u8 = 9;
    pub const BE_PAYLOAD_VERSION: u8 = 2;
    /// Largest container slot count a payload may carry (vanilla's largest is 54).
    pub const BE_MAX_CONTAINER_SLOTS: u16 = 4096;
    /// Largest item NBT byte array or raw block entity NBT payload (standalone or in a wrapper)
    /// carried on the wire.
    pub const MAX_ITEM_NBT: usize = 32_768;
    /// Most passengers one entity may carry.
    pub const MAX_ENTITY_PASSENGERS: usize = 64;
    /// Most mob effects one entity may carry.
    pub const MAX_ENTITY_EFFECTS: usize = 64;
    /// `WorldEffect.flags`: ambient effect (`MobEffectInstance.isAmbient`).
    pub const EFFECT_AMBIENT: u8 = 1;
    /// `WorldEffect.flags`: visible particles (`MobEffectInstance.isVisible`).
    pub const EFFECT_VISIBLE: u8 = 2;
    /// `WorldEffect.flags`: show the HUD icon (`MobEffectInstance.showIcon`).
    pub const EFFECT_SHOW_ICON: u8 = 4;
}

/// Screen item feed (`Bridge.setScreenItems`, `HorizonScreenItems`). Each record is one op:
/// `1 CONTENT`: `i32 container_id, i32 state_id, u16 slot_count (0..=4096), slot_count ×
/// (u8 present, [item record if present]), u8 carried_present, [item record if carried_present]`;
/// `2 SLOT`: `i32 container_id, i32 state_id, i32 slot, u8 present, [item record if present]`;
/// `3 CURSOR`: `u8 present, [item record if present]`;
/// `4 INVENTORY`: `i32 slot (0..=40), u8 present, [item record if present]`;
/// `5 DATA`: `i32 container_id, i32 data_id, i32 value`.
/// An item record is `str item, u32 count, i32 components, i32 damage, i32 max_damage,
/// u16 nbt_len, nbt bytes` (the same record as [`WorldItemStack`]). The blob is a bare sequence
/// of ops with no outer count, read to the end.
pub mod screen {
    pub const CONTENT: u8 = 1;
    pub const SLOT: u8 = 2;
    pub const CURSOR: u8 = 3;
    pub const INVENTORY: u8 = 4;
    pub const DATA: u8 = 5;
    /// Most slots one `Content` op may carry (and the slot index bound of `Slot` ops).
    pub const MAX_SLOTS: usize = 4096;
    /// Highest player inventory slot (`SetPlayerInventory` 0..=40, off hand 40).
    pub const MAX_INVENTORY_SLOT: i32 = 40;
    /// Highest container id (vanilla menu ids are 0..=100; 0 is the inventory menu).
    pub const MAX_CONTAINER_ID: i32 = 255;
}

/// Creative tab feed (`Bridge.setCreativeTabs`, `HorizonCreativeTabs`).
///
/// Blob (little-endian): `i32 version` (1), `u8 has_permissions` (0/1), `i32 tab_count`
/// (0..=128), then per tab: `str id` (nonempty), `str title_key`, `str title_fallback`
/// (`title_key` or `title_fallback` nonempty), `str icon_item_id`, `u8 row` (0 TOP, 1 BOTTOM),
/// `u8 column` (0..=8), `u8 kind` (0 CATEGORY, 1 INVENTORY, 2 HOTBAR, 3 SEARCH), `u8 flags`
/// (bit0 operator-gated, bit1 hide title, bit2 no scroll, bit3 aligned right), `i32 item_count`
/// (0..=1_000_000), then per item: `str item_id` (nonempty), `i32 count` (> 0), `i32 components`,
/// `i32 damage` (>= 0), `i32 max_damage` (>= 0). `str` is a u16 byte length plus strict UTF-8.
pub mod creative {
    pub const FORMAT_VERSION: i32 = 1;
    pub const MAX_TABS: usize = 128;
    pub const MAX_ITEMS: usize = 1_000_000;
    pub const ROW_TOP: u8 = 0;
    pub const ROW_BOTTOM: u8 = 1;
    pub const KIND_CATEGORY: u8 = 0;
    pub const KIND_INVENTORY: u8 = 1;
    pub const KIND_HOTBAR: u8 = 2;
    pub const KIND_SEARCH: u8 = 3;
    pub const FLAG_OPERATOR_GATED: u8 = 1;
    pub const FLAG_HIDE_TITLE: u8 = 2;
    pub const FLAG_NO_SCROLL: u8 = 4;
    pub const FLAG_ALIGNED_RIGHT: u8 = 8;
    pub const FLAG_MASK: u8 = 0x0F;
}

/// One item stack of a creative tab in the feed (`Bridge.setCreativeTabs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaCreativeItem {
    /// Registry id (`minecraft:cobblestone`), nonempty.
    pub item: String,
    /// Stack count (> 0).
    pub count: i32,
    pub components: i32,
    /// Damage value (>= 0).
    pub damage: i32,
    /// Max damage (>= 0; 0 when not damageable).
    pub max_damage: i32,
}

/// One creative tab definition and its item stacks in the feed (`Bridge.setCreativeTabs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaCreativeTab {
    /// Tab id (`minecraft:building_blocks`), nonempty.
    pub id: String,
    /// Translation key of the title (`itemGroup.buildingBlocks`), may be empty.
    pub title_key: String,
    /// Fallback title text, may be empty (`title_key` or `title` must be nonempty).
    pub title: String,
    /// Icon item id (`minecraft:bricks`), may be empty.
    pub icon: String,
    /// 0 TOP, 1 BOTTOM.
    pub row: u8,
    /// 0..=8.
    pub column: u8,
    /// `creative::KIND_*`.
    pub kind: u8,
    /// `creative::FLAG_*` bits only.
    pub flags: u8,
    pub items: Vec<JavaCreativeItem>,
}
impl JavaCreativeTab {
    pub fn operator_gated(&self) -> bool {
        self.flags & creative::FLAG_OPERATOR_GATED != 0
    }
}

fn encode_creative_tab_option(tab: &JavaCreativeTab) -> Option<()> {
    if tab.id.is_empty() || (tab.title_key.is_empty() && tab.title.is_empty()) {
        return None;
    }
    if tab.row > creative::ROW_BOTTOM
        || tab.column > 8
        || tab.kind > creative::KIND_SEARCH
        || tab.flags & !creative::FLAG_MASK != 0
        || tab.items.len() > creative::MAX_ITEMS
    {
        return None;
    }
    Some(())
}

/// Encodes creative tabs for `Bridge.setCreativeTabs` (layout in [`creative`]). None when a tab
/// or item violates the layout's bounds (empty id, empty title, row/column/kind/flags, item
/// count, nonpositive count, negative damage, or a string over 64 KiB).
pub fn encode_creative_tabs(tabs: &[JavaCreativeTab], has_permissions: bool) -> Option<Vec<u8>> {
    if tabs.len() > creative::MAX_TABS {
        return None;
    }
    let mut buf = Vec::new();
    put_i32(&mut buf, creative::FORMAT_VERSION);
    buf.push(u8::from(has_permissions));
    put_i32(&mut buf, i32::try_from(tabs.len()).ok()?);
    for tab in tabs {
        encode_creative_tab_option(tab)?;
        put_str(&mut buf, &tab.id)?;
        put_str(&mut buf, &tab.title_key)?;
        put_str(&mut buf, &tab.title)?;
        put_str(&mut buf, &tab.icon)?;
        buf.push(tab.row);
        buf.push(tab.column);
        buf.push(tab.kind);
        buf.push(tab.flags);
        put_i32(&mut buf, i32::try_from(tab.items.len()).ok()?);
        for item in &tab.items {
            if item.item.is_empty() || item.count <= 0 || item.damage < 0 || item.max_damage < 0 {
                return None;
            }
            put_str(&mut buf, &item.item)?;
            put_i32(&mut buf, item.count);
            put_i32(&mut buf, item.components);
            put_i32(&mut buf, item.damage);
            put_i32(&mut buf, item.max_damage);
        }
    }
    Some(buf)
}

/// Decodes a creative tab feed from [`encode_creative_tabs`], validating every field and
/// rejecting unknown versions, truncation and trailing bytes.
pub fn decode_creative_tabs(buf: &[u8]) -> Result<(bool, Vec<JavaCreativeTab>), String> {
    const WHAT: &str = "creative tabs";
    let mut r = BlobReader::new(buf);
    let version = r.i32(WHAT)?;
    if version != creative::FORMAT_VERSION {
        return Err(format!(
            "{WHAT}: version {version} is not {}",
            creative::FORMAT_VERSION
        ));
    }
    let has_permissions = match r.u8(WHAT)? {
        0 => false,
        1 => true,
        other => return Err(format!("{WHAT}: has_permissions {other} is not 0 or 1")),
    };
    let tab_count = r.i32(WHAT)?;
    if !(0..=creative::MAX_TABS as i32).contains(&tab_count) {
        return Err(format!("{WHAT}: tab count {tab_count} is out of range"));
    }
    let tab_count = tab_count as usize;
    // Four strings (at least two bytes each), the 8-byte header fields and the item count are
    // at least 20 bytes per tab.
    if tab_count > r.remaining() / 20 {
        return Err(format!("{WHAT}: tab count {tab_count} exceeds the buffer"));
    }
    let mut tabs = Vec::with_capacity(tab_count);
    for t in 0..tab_count {
        let id = r.string(WHAT)?;
        let title_key = r.string(WHAT)?;
        let title = r.string(WHAT)?;
        let icon = r.string(WHAT)?;
        if id.is_empty() {
            return Err(format!("{WHAT}: tab {t} id is empty"));
        }
        if title_key.is_empty() && title.is_empty() {
            return Err(format!("{WHAT}: tab {t} title is empty"));
        }
        let row = r.u8(WHAT)?;
        let column = r.u8(WHAT)?;
        let kind = r.u8(WHAT)?;
        let flags = r.u8(WHAT)?;
        if row > creative::ROW_BOTTOM {
            return Err(format!("{WHAT}: tab {id} row {row} is not 0 or 1"));
        }
        if column > 8 {
            return Err(format!("{WHAT}: tab {id} column {column} is above 8"));
        }
        if kind > creative::KIND_SEARCH {
            return Err(format!("{WHAT}: tab {id} kind {kind} is out of range"));
        }
        if flags & !creative::FLAG_MASK != 0 {
            return Err(format!("{WHAT}: tab {id} flags {flags} have unknown bits"));
        }
        let item_count = r.i32(WHAT)?;
        if !(0..=creative::MAX_ITEMS as i32).contains(&item_count) {
            return Err(format!(
                "{WHAT}: tab {id} item count {item_count} is out of range"
            ));
        }
        let item_count = item_count as usize;
        // One item record is at least 18 bytes: a two-byte item id and four i32 fields.
        if item_count > r.remaining() / 18 {
            return Err(format!(
                "{WHAT}: tab {id} item count {item_count} exceeds the buffer"
            ));
        }
        let mut items = Vec::with_capacity(item_count);
        for _ in 0..item_count {
            let item = r.string(WHAT)?;
            if item.is_empty() {
                return Err(format!("{WHAT}: tab {id} has an empty item id"));
            }
            let count = r.i32(WHAT)?;
            if count <= 0 {
                return Err(format!("{WHAT}: tab {id} item {item} count {count} is not positive"));
            }
            let components = r.i32(WHAT)?;
            let damage = r.i32(WHAT)?;
            if damage < 0 {
                return Err(format!("{WHAT}: tab {id} item {item} damage {damage} is negative"));
            }
            let max_damage = r.i32(WHAT)?;
            if max_damage < 0 {
                return Err(format!(
                    "{WHAT}: tab {id} item {item} max damage {max_damage} is negative"
                ));
            }
            items.push(JavaCreativeItem {
                item,
                count,
                components,
                damage,
                max_damage,
            });
        }
        tabs.push(JavaCreativeTab {
            id,
            title_key,
            title,
            icon,
            row,
            column,
            kind,
            flags,
            items,
        });
    }
    r.finish(WHAT)?;
    Ok((has_permissions, tabs))
}

/// One screen-item operation sent to the facade (`Bridge.setScreenItems`, [`encode_screen_ops`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenOp {
    /// A full menu content snapshot (`1 CONTENT`): the container's dense slots and carried stack.
    Content {
        container_id: i32,
        state_id: i32,
        slots: Vec<Option<WorldItemStack>>,
        carried: Option<WorldItemStack>,
    },
    /// One of the open menu's slots (`2 SLOT`).
    Slot {
        container_id: i32,
        state_id: i32,
        slot: i32,
        stack: Option<WorldItemStack>,
    },
    /// The carried stack (`3 CURSOR`).
    Cursor { stack: Option<WorldItemStack> },
    /// One player inventory slot 0..=40 (`4 INVENTORY`).
    Inventory {
        slot: i32,
        stack: Option<WorldItemStack>,
    },
    /// One menu data value (`5 DATA`).
    Data {
        container_id: i32,
        data_id: i32,
        value: i32,
    },
}

/// World draw list op and topology bytes (`WorldDrawList.java`).
pub mod world_draw {
    pub const WORLD_MESH: u8 = 1;
    /// World mesh with UV-space info: after `line_width`, a `byte uv_space`, a `short texture_len`, the
    /// UTF-8 texture id and then the vertex count. UV spaces: 1 = global shared-atlas UVs (use u, v
    /// directly), 2 = sprite-local 0..1 UVs of `texture` (mapped through the shared atlas).
    pub const WORLD_MESH_UV: u8 = 2;
    /// Text drawn in the world: after the op byte, `float x, y, z` (a view-space anchor: the
    /// transformed top-left of the line), `float unit` (world units per font pixel), `int argb`,
    /// `byte flags` (`TEXT_SHADOW | TEXT_SEE_THROUGH | TEXT_BACKGROUND`), `short text_len` and
    /// the UTF-8 text bytes.
    pub const WORLD_TEXT: u8 = 3;
    /// Styled text drawn in the world: after the op byte, `float x, y, z` (the view-space anchor
    /// as in `WORLD_TEXT`), `float unit`, `int argb` (alpha in the top byte, the default RGB in
    /// the low 24 bits), `int bg_argb` (the background colour when `TEXT_BACKGROUND` is set),
    /// `byte flags` (`TEXT_*`) and `short run_count`, then per run: `byte style_flags` (`ST_*`),
    /// `int rgb`, `int shadow_argb`, `short text_len` and the UTF-8 text bytes (28-byte header,
    /// 11 + text_len bytes per run).
    pub const WORLD_TEXT_STYLED: u8 = 4;
    /// Topology bytes of a world mesh.
    pub const LINES: u8 = 0;
    pub const LINE_STRIP: u8 = 1;
    pub const TRIANGLES: u8 = 2;
    /// UV spaces of a world mesh (`WORLD_MESH` is untextured).
    pub const UV_ATLAS: u8 = 1;
    pub const UV_SPRITE: u8 = 2;
    /// `WORLD_TEXT` / `WORLD_TEXT_STYLED` flags.
    pub const TEXT_SHADOW: u8 = 1;
    pub const TEXT_SEE_THROUGH: u8 = 2;
    pub const TEXT_BACKGROUND: u8 = 4;
    pub const TEXT_FLAGS: u8 = TEXT_SHADOW | TEXT_SEE_THROUGH | TEXT_BACKGROUND;
    /// `WORLD_TEXT_STYLED` run style bits (`Style` fields a run sets).
    pub const ST_BOLD: u8 = 1;
    pub const ST_ITALIC: u8 = 2;
    pub const ST_UNDERLINED: u8 = 4;
    pub const ST_STRIKETHROUGH: u8 = 8;
    pub const ST_OBFUSCATED: u8 = 16;
    pub const ST_COLOR: u8 = 32;
    pub const ST_SHADOW_COLOR: u8 = 64;
    pub const ST_FLAGS: u8 = ST_BOLD
        | ST_ITALIC
        | ST_UNDERLINED
        | ST_STRIKETHROUGH
        | ST_OBFUSCATED
        | ST_COLOR
        | ST_SHADOW_COLOR;
}

/// HUD draw list op and flag bytes (`DrawList.java`).
pub mod draw {
    /// Styled text: after the op byte, `float x, float y`, `int argb` (alpha in the top byte,
    /// default RGB in the low 24 bits), `int bg_argb` (the background colour when
    /// `TEXT_BACKGROUND` is set), `byte flags` (`TEXT_*`) and `short run_count`, then per run:
    /// `byte style_flags` (`ST_*`), `int rgb`, `int shadow_argb`, `short text_len` and the UTF-8
    /// text bytes (20-byte header, 11 + text_len bytes per run).
    pub const TEXT_STYLED: u8 = 10;
    /// `TEXT_STYLED` flags.
    pub const TEXT_SHADOW: u8 = 1;
    pub const TEXT_SEE_THROUGH: u8 = 2;
    pub const TEXT_BACKGROUND: u8 = 4;
    pub const TEXT_FLAGS: u8 = TEXT_SHADOW | TEXT_SEE_THROUGH | TEXT_BACKGROUND;
    /// `TEXT_STYLED` run style bits (`Style` fields a run sets).
    pub const ST_BOLD: u8 = 1;
    pub const ST_ITALIC: u8 = 2;
    pub const ST_UNDERLINED: u8 = 4;
    pub const ST_STRIKETHROUGH: u8 = 8;
    pub const ST_OBFUSCATED: u8 = 16;
    pub const ST_COLOR: u8 = 32;
    pub const ST_SHADOW_COLOR: u8 = 64;
    pub const ST_FLAGS: u8 = ST_BOLD
        | ST_ITALIC
        | ST_UNDERLINED
        | ST_STRIKETHROUGH
        | ST_OBFUSCATED
        | ST_COLOR
        | ST_SHADOW_COLOR;
}

/// A non-empty fluid in a block state: its registry id and vanilla fluid-state facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldFluid {
    pub id: String,
    /// Fluid amount 1..=8 (8 = source or falling surface), as `FluidState.getAmount`.
    pub amount: u8,
    pub source: bool,
    pub falling: bool,
}

/// One distinct block state in the world snapshot's palette.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldBlock {
    /// Registry id (`minecraft:stone`).
    pub id: String,
    /// The state's properties, sorted by key, with their string values.
    pub properties: Vec<(String, String)>,
    pub fluid: Option<WorldFluid>,
    /// `world::F_*` flags.
    pub flags: u8,
    pub light_emission: u8,
    pub light_block: u8,
    /// 0 model, 1 invisible, 2 animated.
    pub render_shape: u8,
    /// The state's outline/pick shape as `[min_x, min_y, min_z, max_x, max_y, max_z]` boxes.
    pub outline: Vec<[f32; 6]>,
}

/// One distinct entity kind in the snapshot's entity-type palette.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldEntityType {
    /// Registry id (`minecraft:zombie`).
    pub id: String,
    /// Default entity dimensions of the type.
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    /// `MobCategory` ordinal: 0 monster, 1 creature, 2 ambient, 3 axolotls,
    /// 4 underground_water_creature, 5 water_creature, 6 water_ambient, 7 misc.
    pub category: u8,
    /// `world::TYPE_*` flags.
    pub flags: u8,
}

/// One equipped item stack of an entity (the wire mask bits are 0 mainhand, 1 offhand, 2 feet,
/// 3 legs, 4 chest, 5 head).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct WorldEquipment {
    pub mainhand: Option<WorldItemStack>,
    pub offhand: Option<WorldItemStack>,
    pub feet: Option<WorldItemStack>,
    pub legs: Option<WorldItemStack>,
    pub chest: Option<WorldItemStack>,
    pub head: Option<WorldItemStack>,
}

/// One active mob effect on an entity: its registry id, amplifier, duration in ticks and
/// `world::EFFECT_*` flags.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldEffect {
    /// Registry id (`minecraft:speed`), nonempty.
    pub id: String,
    pub amplifier: u8,
    pub duration: i32,
    /// `world::EFFECT_AMBIENT | world::EFFECT_VISIBLE | world::EFFECT_SHOW_ICON` bits only.
    pub flags: u8,
}

/// One entity in the local entity snapshot.
///
/// Wire fields after `name`: `name_json` (component JSON, empty when none), then
/// `velocity: 3×f64`, `pose: u8` (0..=17), `absorption: f32`,
/// `vehicle: i32` (-1 none, else entity network id), `passengers: u16 count + i32×count`
/// (at most `world::MAX_ENTITY_PASSENGERS`, each nonnegative and unique), `effects: u16 count +
/// (str id, u8 amplifier, i32 duration, u8 flags)*` (at most `world::MAX_ENTITY_EFFECTS`),
/// `equipment: u8 mask` (bits 0..=5 mainhand, offhand, feet, legs, chest, head) followed by one
/// item record for each set bit in that order, then the version 8 variant/ownership/leash
/// fields: `variant: u8`, `variant2: u8`, `variant3: u8`, `color: u8`, `size: i16`,
/// `variant_id: str` (may be empty), `owner_present: u8` (0/1) and when 1 `owner_hi: u64`,
/// `owner_lo: u64`, `leash_holder: i32` (-1 none, else entity network id), `leash_pos_present:
/// u8` (0/1) and when 1 `x: i32`, `y: i32`, `z: i32`, `entity_flags: u8` (1 tame, 2 sitting,
/// 4 sheared, 8 saddled, 16 chested, 32 playerCreated, 64 charged, 128 lying) and
/// `villager_xp: i32`.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldEntity {
    /// Network entity id.
    pub id: i32,
    /// Registry type id (`minecraft:pig`), present in [`WorldSnapshot::entity_types`].
    pub kind: String,
    /// Feet position `(x, y, z)`.
    pub position: [f64; 3],
    /// Absolute bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]`.
    pub bounds: [f64; 6],
    /// This entity's dimensions (baby, slime size, pose, ...).
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub body_yaw: f32,
    pub head_yaw: f32,
    pub health: f32,
    pub max_health: f32,
    pub uuid: Option<u128>,
    /// `world::ENT_*` flags.
    pub flags: u32,
    /// Player profile or custom name; empty for an unnamed entity.
    pub name: String,
    /// The entity's display name as a JSON text component; empty when only `name` is known.
    pub name_json: String,
    pub velocity: [f64; 3],
    /// Wire pose code 0..=17 (`Pose` ordinal).
    pub pose: u8,
    pub absorption: f32,
    /// -1 for none, else the vehicle entity's network id.
    pub vehicle: i32,
    pub passengers: Vec<i32>,
    pub effects: Vec<WorldEffect>,
    pub equipment: WorldEquipment,
    /// Primary numeric variant (cat/wolf/frog/pig/cow/chicken index, slime size, ...).
    pub variant: u8,
    /// Secondary numeric variant (horse markings, llama strength, villager profession, ...).
    pub variant2: u8,
    /// Tertiary numeric variant (villager level, tropical fish pattern colour, ...).
    pub variant3: u8,
    /// Dye colour id 0..=15 (sheep wool, collars).
    pub color: u8,
    /// Slime/magma cube size (0 unset), clamped to an `i16`.
    pub size: i16,
    /// Data-driven variant registry id (`minecraft:cold`), empty when numeric/unset.
    pub variant_id: String,
    /// Owner UUID for tamable animals and horses.
    pub owner: Option<u128>,
    /// Leash holder entity network id, or -1 when not leashed.
    pub leash_holder: i32,
    /// Delayed leash point (`x, y, z`), used when the holder entity is not in the snapshot.
    pub leash_pos: Option<[i32; 3]>,
    /// 1 tame, 2 sitting, 4 sheared, 8 saddled, 16 chested, 32 playerCreated, 64 charged,
    /// 128 lying.
    pub entity_flags: u8,
    /// Villager experience (`Villager.getVillagerXp`), 0 when not a villager.
    pub villager_xp: i32,
}
impl Default for WorldEntity {
    fn default() -> Self {
        Self {
            id: 0,
            kind: String::new(),
            position: [0.0; 3],
            bounds: [0.0; 6],
            width: 0.0,
            height: 0.0,
            eye_height: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            body_yaw: 0.0,
            head_yaw: 0.0,
            health: 0.0,
            max_health: 0.0,
            uuid: None,
            flags: 0,
            name: String::new(),
            name_json: String::new(),
            velocity: [0.0; 3],
            pose: 0,
            absorption: 0.0,
            vehicle: -1,
            passengers: Vec::new(),
            effects: Vec::new(),
            equipment: WorldEquipment::default(),
            variant: 0,
            variant2: 0,
            variant3: 0,
            color: 0,
            size: 0,
            variant_id: String::new(),
            owner: None,
            leash_holder: -1,
            leash_pos: None,
            entity_flags: 0,
            villager_xp: 0,
        }
    }
}

/// One 16×16×16 section's palette indices (into [`WorldSnapshot::palette`]).
#[derive(Clone, Debug, PartialEq)]
pub enum WorldSection {
    /// The whole section is one palette index.
    Uniform(u16),
    /// All 4096 cells in `(y << 8) | (z << 4) | x` order.
    Cells(Vec<u16>),
}

/// One 16×16×16 section's packed light values: sky light in the high nibble, block light in the low one
/// (what `Chunk::light` and vanilla's DataLayers use).
#[derive(Clone, Debug, PartialEq)]
pub enum WorldLightSection {
    /// The whole section is one packed value.
    Uniform(u8),
    /// All 4096 cells in `(y << 8) | (z << 4) | x` order.
    Cells(Vec<u8>),
}

/// One 16×16×16 section's biome grid (4×4×4 quart cells), indices into [`WorldSnapshot::biome_palette`].
#[derive(Clone, Debug, PartialEq)]
pub enum WorldBiomeSection {
    /// The whole section is one biome palette index.
    Uniform(u16),
    /// All 64 quart cells in `(qy << 4) | (qz << 2) | qx` order.
    Cells(Vec<u16>),
}

/// A non-empty item stack inside a block entity container, an equipment slot or a lectern: item
/// registry id, count, components hash (0 when none), damage, max damage (0 when not
/// damageable) and optional item NBT bytes (`world::MAX_ITEM_NBT` at most).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct WorldItemStack {
    /// Registry id (`minecraft:cobblestone`).
    pub item: String,
    pub count: u32,
    pub components: i32,
    pub damage: i32,
    pub max_damage: i32,
    pub nbt: Option<Vec<u8>>,
}

/// One occupied slot of a block entity container; empty slots are omitted from the payload.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldContainerSlot {
    pub slot: u16,
    pub stack: WorldItemStack,
}

/// A container block entity's slots (`WorldBlockEntityData::Container`, payload kind 2):
/// `[kind, version, size: u16, item_count: u16, (slot: u16, item: stack)*]`.
/// Slots are strictly ascending and below `size`; empty slots are absent. A `stack` is
/// `[item: str, count: u32, components: i32, damage: i32, max_damage: i32, nbt_len: u16, nbt
/// bytes]` (`nbt_len` 0 when there is no NBT, at most `world::MAX_ITEM_NBT`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldContainer {
    pub size: u16,
    pub items: Vec<WorldContainerSlot>,
}

/// One side of a sign (`SignText`): four lines, dye colour id 0..15 and glowing flag.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldSignSide {
    pub lines: [String; 4],
    pub color: u8,
    pub glowing: bool,
}

/// A sign or hanging sign (`WorldBlockEntityData::Sign`, payload kind 1):
/// `[kind, version, flags: u8 (bit0 waxed), front: side, back: side]`,
/// where a side is `[color: u8, flags: u8 (bit0 glowing), line0..line3: str]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldSign {
    pub waxed: bool,
    pub front: WorldSignSide,
    pub back: WorldSignSide,
}

/// One banner pattern layer: pattern registry id and dye colour id 0..15.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldBannerLayer {
    pub pattern: String,
    pub color: u8,
}

/// A banner (`WorldBlockEntityData::Banner`, payload kind 3):
/// `[kind, version, base_color: u8, layer_count: u16, (pattern: str, color: u8)*,
/// has_name: u8 (0/1), name: str when has_name == 1]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldBanner {
    pub base_color: u8,
    pub layers: Vec<WorldBannerLayer>,
    pub name: Option<String>,
}

/// A spawner's next entity id (`WorldBlockEntityData::Spawner`, payload kind 4):
/// `[kind, version, entity: str]`, the entity registry id or empty when none is set.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldSpawner {
    pub entity: String,
}

/// A command block (`WorldBlockEntityData::CommandBlock`, payload kind 5):
/// `[kind, version, command: str, flags: u8 (bit0 automatic, bit1 powered)]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldCommandBlock {
    pub command: String,
    pub auto: bool,
    pub powered: bool,
}

/// A beehive or bee nest (`WorldBlockEntityData::Beehive`, payload kind 6):
/// `[kind, version, occupants: u8 0..=3]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldBeehive {
    pub occupants: u8,
}

/// A lectern (`WorldBlockEntityData::Lectern`, payload kind 7): `[kind, version, page: i32,
/// has_book: u8 (0/1), stack: item record when has_book == 1]`, using the same item record as
/// [`WorldContainer`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldLectern {
    pub page: i32,
    pub book: Option<WorldItemStack>,
}

/// The type-specific payload of a block entity record.
///
/// Wire schema: each payload starts with `[kind: u8, version: u8]` (version 2), then the fields
/// documented on each variant's struct. Records in [`WorldSnapshot::block_entities`] are
/// `[x: i32, y: i32, z: i32, type_index: u16, payload_len: u16, payload: bytes]`, where
/// `type_index` indexes [`WorldSnapshot::block_entity_types`] (the block entity type palette).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WorldBlockEntityData {
    /// Known block entity with no extra fields we carry (`[0, 2]`).
    Empty,
    Sign(WorldSign),
    Container(WorldContainer),
    Banner(WorldBanner),
    Spawner(WorldSpawner),
    CommandBlock(WorldCommandBlock),
    Beehive(WorldBeehive),
    Lectern(WorldLectern),
    /// Fallback raw NBT for block entities we do not model (`[8, 2, nbt_len: u16, nbt bytes]`,
    /// 1..=`world::MAX_ITEM_NBT` bytes).
    RawNbt(Vec<u8>),
    /// Raw NBT plus the modelled payload (`[9, 2, raw_len: u16, raw NBT bytes, inner payload
    /// bytes]`): `raw` is 1..=`world::MAX_ITEM_NBT` network NBT bytes and `inner` is a full
    /// payload record of a kind other than `RawNbt` or `RawNbtWithPayload`.
    RawNbtWithPayload {
        raw: Vec<u8>,
        inner: Box<WorldBlockEntityData>,
    },
}
impl WorldBlockEntityData {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Empty => world::BE_KIND_EMPTY,
            Self::Sign(_) => world::BE_KIND_SIGN,
            Self::Container(_) => world::BE_KIND_CONTAINER,
            Self::Banner(_) => world::BE_KIND_BANNER,
            Self::Spawner(_) => world::BE_KIND_SPAWNER,
            Self::CommandBlock(_) => world::BE_KIND_COMMAND_BLOCK,
            Self::Beehive(_) => world::BE_KIND_BEEHIVE,
            Self::Lectern(_) => world::BE_KIND_LECTERN,
            Self::RawNbt(_) => world::BE_KIND_RAW_NBT,
            Self::RawNbtWithPayload { .. } => world::BE_KIND_RAW_NBT_WITH_PAYLOAD,
        }
    }
}

/// One block entity in the local world region.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldBlockEntity {
    /// World block position.
    pub pos: [i32; 3],
    /// Block entity type registry id (`minecraft:chest`), present in
    /// [`WorldSnapshot::block_entity_types`].
    pub kind: String,
    pub data: WorldBlockEntityData,
}

/// The player's loaded chunk region around them: a palette of block states, the section grids,
/// sky/block light and biome grids per section and surface/motion-blocking heightmaps, sent only
/// when the region or a block in it changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldSnapshot {
    pub sequence: u64,
    /// Block position of the region's minimum corner (x, z) and its lowest build Y.
    pub origin_x: i32,
    pub origin_z: i32,
    pub size_x: i32,
    pub size_z: i32,
    pub min_y: i32,
    pub height: i32,
    pub logical_height: i32,
    pub ambient_light: f32,
    pub has_skylight: bool,
    pub has_ceiling: bool,
    /// Bit `(cz * chunks_x + cx)` set when that chunk column is loaded (up to 32 chunks).
    pub chunk_mask: u32,
    pub palette: Vec<WorldBlock>,
    /// Sections ordered `((cz * chunks_x + cx) * section_count_y) + sy`.
    pub sections: Vec<WorldSection>,
    /// Packed light (`sky << 4 | block`) per section, same order as [`Self::sections`]. Unloaded
    /// chunks and missing sections are uniform 0.
    pub light_sections: Vec<WorldLightSection>,
    /// Biome ids indexed by biome palette indices; index 0 is the empty placeholder (`""`) used for
    /// unloaded chunks and missing sections.
    pub biome_palette: Vec<String>,
    /// Biome grids per section, same order as [`Self::sections`].
    pub biome_sections: Vec<WorldBiomeSection>,
    /// `WORLD_SURFACE` height per column, order `(z - origin_z) * size_x + (x - origin_x)`.
    pub surface_heights: Vec<i32>,
    /// `MOTION_BLOCKING` height per column, same order.
    pub motion_heights: Vec<i32>,
    /// Entity type facts referenced by [`Self::entities`].
    pub entity_types: Vec<WorldEntityType>,
    /// Entities near the player, replaced in full by each snapshot.
    pub entities: Vec<WorldEntity>,
    /// Block entity type ids referenced by [`Self::block_entities`] (a palette of registry ids).
    pub block_entity_types: Vec<String>,
    /// Block entities in the region, replaced in full by each snapshot.
    pub block_entities: Vec<WorldBlockEntity>,
}

/// An item stack as the facade sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stack {
    /// Horizon's item index (the list sent with `set_items`), -1 for an empty slot.
    pub item: i32,
    pub count: i32,
    /// The stack's own max stack size, 0 when it is the item's.
    pub max_stack: i32,
    /// A hash of the stack's components, 0 when it has none: stacks that differ only here never merge.
    pub components: i32,
    /// `ItemStack.getDamageValue`.
    pub damage: i32,
    /// `ItemStack.getMaxDamage`, 0 when the item is not damageable.
    pub max_damage: i32,
}
impl Stack {
    pub const EMPTY: Stack = Stack {
        item: -1,
        count: 0,
        max_stack: 0,
        components: 0,
        damage: 0,
        max_damage: 0,
    };
}

/// What the player looks at (`Minecraft.hitResult`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Target {
    /// 0 nothing, 1 a block.
    pub kind: i32,
    pub pos: [i32; 3],
    /// `Direction.get3DDataValue`: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east.
    pub face: i32,
    pub point: [f64; 3],
}

/// The player, world, inventory and item cooldowns once per tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub flags: u32,
    pub pos: [f64; 3],
    /// Where the player was at the start of the tick (`xo`, `yo`, `zo`).
    pub old: [f64; 3],
    /// Yaw, pitch.
    pub rot: [f32; 2],
    pub velocity: [f64; 3],
    pub game_time: i64,
    pub day_time: i64,
    /// `GameType.getId`.
    pub game_mode: i32,
    pub selected: i32,
    /// The open menu's id and state id (0 and the inventory's when none is open).
    pub container: i32,
    pub state_id: i32,
    pub carried: Stack,
    pub target: Target,
    pub entities: i32,
    /// `Inventory` slots: 0-8 hotbar, 9-35 main, 36-39 feet, legs, chest, head, 40 off hand.
    pub slots: Vec<Stack>,
    /// Sparse raw network NBT for non-empty stacks, only when some stack has components:
    /// `(index, bytes)` with index 0 the carried stack and `1 + i` `slots[i]`, strictly increasing
    /// and at most `slots.len()`. Each byte array is 1..=`snap::MAX_STACK_NBT` bytes.
    pub stack_nbt: Vec<(u16, Vec<u8>)>,
    /// `ItemCooldowns.tickCount`: the cooldown counter (`cooldown_tick` on the wire).
    pub cooldown_tick: i32,
    /// `Player.getCooldowns()` entries (group, start tick, end tick), after the slots on the wire.
    pub cooldowns: Vec<Cooldown>,
}

/// One running item cooldown (`ItemCooldowns` entry): its group and the ticks it runs between.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cooldown {
    pub group: String,
    pub start: i32,
    pub end: i32,
}

fn put(buf: &mut [u8], at: usize, bytes: &[u8]) {
    buf[at..at + bytes.len()].copy_from_slice(bytes);
}
fn put_stack(buf: &mut [u8], at: usize, s: Stack) {
    put(buf, at, &s.item.to_le_bytes());
    put(buf, at + 4, &s.count.to_le_bytes());
    put(buf, at + 8, &s.max_stack.to_le_bytes());
    put(buf, at + 12, &s.components.to_le_bytes());
    put(buf, at + 16, &s.damage.to_le_bytes());
    put(buf, at + 20, &s.max_damage.to_le_bytes());
}

/// Bytes `write_snapshot` needs for `slots` stacks with no cooldown entries and no stack NBT.
pub fn snapshot_len(slots: usize) -> usize {
    snap::SLOTS + 4 + slots * snap::STACK + 8
}

/// Writes `s` into the snapshot buffer. False (nothing written) when it does not fit, a cooldown
/// group is longer than a `short` holds, or the stack raw-NBT tail is malformed (an index out of
/// range or not strictly increasing, or a byte length outside 1..=`snap::MAX_STACK_NBT`).
pub fn write_snapshot(buf: &mut [u8], s: &Snapshot) -> bool {
    let base = snapshot_len(s.slots.len());
    let mut cooldowns_len = 0usize;
    for c in &s.cooldowns {
        if c.group.len() > i16::MAX as usize {
            return false;
        }
        let Some(next) = cooldowns_len.checked_add(2 + c.group.len() + 8) else {
            return false;
        };
        cooldowns_len = next;
    }
    let mut stack_nbt_len = 0usize;
    if !s.stack_nbt.is_empty() {
        if s.stack_nbt.len() > i32::MAX as usize {
            return false;
        }
        stack_nbt_len = 4;
        let mut last: Option<u16> = None;
        for (index, nbt) in &s.stack_nbt {
            if *index as usize > s.slots.len() || last.is_some_and(|l| *index <= l) {
                return false;
            }
            if nbt.is_empty() || nbt.len() > snap::MAX_STACK_NBT {
                return false;
            }
            let Some(next) = stack_nbt_len.checked_add(4 + nbt.len()) else {
                return false;
            };
            stack_nbt_len = next;
            last = Some(*index);
        }
    }
    let Some(total) = base
        .checked_add(cooldowns_len)
        .and_then(|n| n.checked_add(stack_nbt_len))
    else {
        return false;
    };
    if s.cooldowns.len() > i32::MAX as usize || buf.len() < total {
        return false;
    }
    use snap::*;
    put(buf, VERSION, &FORMAT_VERSION.to_le_bytes());
    let flags = if s.stack_nbt.is_empty() {
        s.flags
    } else {
        s.flags | F_STACK_NBT
    };
    put(buf, FLAGS, &flags.to_le_bytes());
    for i in 0..3 {
        put(buf, POS + i * 8, &s.pos[i].to_le_bytes());
        put(buf, OLD + i * 8, &s.old[i].to_le_bytes());
        put(buf, VEL + i * 8, &s.velocity[i].to_le_bytes());
        put(buf, HIT + 4 + i * 4, &s.target.pos[i].to_le_bytes());
        put(buf, HIT_AT + i * 8, &s.target.point[i].to_le_bytes());
    }
    put(buf, ROT, &s.rot[0].to_le_bytes());
    put(buf, ROT + 4, &s.rot[1].to_le_bytes());
    put(buf, TIME, &s.game_time.to_le_bytes());
    put(buf, TIME + 8, &s.day_time.to_le_bytes());
    put(buf, MODE, &s.game_mode.to_le_bytes());
    put(buf, SELECTED, &s.selected.to_le_bytes());
    put(buf, CONTAINER, &s.container.to_le_bytes());
    put(buf, STATE, &s.state_id.to_le_bytes());
    put_stack(buf, CARRIED, s.carried);
    put(buf, HIT, &s.target.kind.to_le_bytes());
    put(buf, HIT + 16, &s.target.face.to_le_bytes());
    put(buf, ENTITIES, &s.entities.to_le_bytes());
    put(buf, SLOTS, &(s.slots.len() as i32).to_le_bytes());
    let mut at = SLOTS + 4 + s.slots.len() * STACK;
    for (i, st) in s.slots.iter().enumerate() {
        put_stack(buf, SLOTS + 4 + i * STACK, *st);
    }
    put(buf, at, &s.cooldown_tick.to_le_bytes());
    put(buf, at + 4, &(s.cooldowns.len() as i32).to_le_bytes());
    at += 8;
    for c in &s.cooldowns {
        put(buf, at, &(c.group.len() as i16).to_le_bytes());
        at += 2;
        put(buf, at, c.group.as_bytes());
        at += c.group.len();
        put(buf, at, &c.start.to_le_bytes());
        at += 4;
        put(buf, at, &c.end.to_le_bytes());
        at += 4;
    }
    if !s.stack_nbt.is_empty() {
        put(buf, at, &(s.stack_nbt.len() as i32).to_le_bytes());
        at += 4;
        for (index, nbt) in &s.stack_nbt {
            put(buf, at, &index.to_le_bytes());
            at += 2;
            put(buf, at, &(nbt.len() as u16).to_le_bytes());
            at += 2;
            put(buf, at, nbt);
            at += nbt.len();
        }
    }
    true
}

fn put_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_i16(buf: &mut Vec<u8>, v: i16) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_f64(buf: &mut Vec<u8>, v: f64) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_str(buf: &mut Vec<u8>, s: &str) -> Option<()> {
    let len = u16::try_from(s.len()).ok()?;
    put_u16(buf, len);
    buf.extend_from_slice(s.as_bytes());
    Some(())
}

/// The payload kind a well-known block entity type must carry (None allows any payload kind, so
/// new types can reuse a schema or stay empty). A raw-NBT wrapper (`BE_KIND_RAW_NBT_WITH_PAYLOAD`)
/// is accepted when its inner payload has that kind.
pub fn expected_payload_kind(kind: &str) -> Option<u8> {
    use world::*;
    Some(match kind {
        "minecraft:sign" | "minecraft:hanging_sign" => BE_KIND_SIGN,
        "minecraft:chest"
        | "minecraft:trapped_chest"
        | "minecraft:barrel"
        | "minecraft:hopper"
        | "minecraft:dispenser"
        | "minecraft:dropper"
        | "minecraft:shulker_box"
        | "minecraft:furnace"
        | "minecraft:blast_furnace"
        | "minecraft:smoker"
        | "minecraft:brewing_stand"
        | "minecraft:jukebox"
        | "minecraft:crafter"
        | "minecraft:campfire"
        | "minecraft:chiseled_bookshelf"
        | "minecraft:shelf" => BE_KIND_CONTAINER,
        "minecraft:banner" => BE_KIND_BANNER,
        "minecraft:mob_spawner" => BE_KIND_SPAWNER,
        "minecraft:command_block" => BE_KIND_COMMAND_BLOCK,
        "minecraft:beehive" => BE_KIND_BEEHIVE,
        "minecraft:lectern" => BE_KIND_LECTERN,
        _ => return None,
    })
}

/// Whether `data` matches a known block entity type's `expected` payload kind: its own kind is
/// that kind, or it is a raw-NBT wrapper whose inner payload has that kind.
fn payload_matches_expected(data: &WorldBlockEntityData, expected: u8) -> bool {
    match data {
        WorldBlockEntityData::RawNbtWithPayload { inner, .. } => inner.kind() == expected,
        _ => data.kind() == expected,
    }
}

fn put_item(buf: &mut Vec<u8>, stack: &WorldItemStack) -> Option<()> {
    if stack.item.is_empty() || stack.count == 0 || stack.damage < 0 || stack.max_damage < 0 {
        return None;
    }
    put_str(buf, &stack.item)?;
    put_u32(buf, stack.count);
    put_i32(buf, stack.components);
    put_i32(buf, stack.damage);
    put_i32(buf, stack.max_damage);
    let nbt = stack.nbt.as_deref().unwrap_or(&[]);
    if nbt.len() > world::MAX_ITEM_NBT {
        return None;
    }
    put_u16(buf, u16::try_from(nbt.len()).ok()?);
    buf.extend_from_slice(nbt);
    Some(())
}

fn encode_sign_side(buf: &mut Vec<u8>, side: &WorldSignSide) -> Option<()> {
    if side.color >= 16 {
        return None;
    }
    buf.push(side.color);
    buf.push(u8::from(side.glowing));
    for line in &side.lines {
        put_str(buf, line)?;
    }
    Some(())
}

/// Encodes one block entity payload (`[kind, version, fields...]`), validating every field.
fn encode_block_entity_payload(data: &WorldBlockEntityData) -> Option<Vec<u8>> {
    use world::*;
    let mut p = Vec::with_capacity(24);
    p.push(data.kind());
    p.push(BE_PAYLOAD_VERSION);
    match data {
        WorldBlockEntityData::Empty => {}
        WorldBlockEntityData::Sign(s) => {
            p.push(u8::from(s.waxed));
            encode_sign_side(&mut p, &s.front)?;
            encode_sign_side(&mut p, &s.back)?;
        }
        WorldBlockEntityData::Container(c) => {
            if c.size == 0 || c.size > BE_MAX_CONTAINER_SLOTS || c.items.len() > c.size as usize {
                return None;
            }
            let mut last: Option<u16> = None;
            for slot in &c.items {
                if slot.slot >= c.size || last.is_some_and(|l| slot.slot <= l) {
                    return None;
                }
                last = Some(slot.slot);
                if slot.stack.item.is_empty() || slot.stack.count == 0 {
                    return None;
                }
            }
            put_u16(&mut p, c.size);
            put_u16(&mut p, u16::try_from(c.items.len()).ok()?);
            for slot in &c.items {
                put_u16(&mut p, slot.slot);
                put_item(&mut p, &slot.stack)?;
            }
        }
        WorldBlockEntityData::Banner(b) => {
            if b.base_color >= 16 || b.layers.len() > 64 {
                return None;
            }
            p.push(b.base_color);
            put_u16(&mut p, u16::try_from(b.layers.len()).ok()?);
            for layer in &b.layers {
                if layer.pattern.is_empty() || layer.color >= 16 {
                    return None;
                }
                put_str(&mut p, &layer.pattern)?;
                p.push(layer.color);
            }
            match &b.name {
                Some(name) => {
                    p.push(1);
                    put_str(&mut p, name)?;
                }
                None => p.push(0),
            }
        }
        WorldBlockEntityData::Spawner(s) => {
            put_str(&mut p, &s.entity)?;
        }
        WorldBlockEntityData::CommandBlock(c) => {
            put_str(&mut p, &c.command)?;
            p.push(u8::from(c.auto) | (u8::from(c.powered) << 1));
        }
        WorldBlockEntityData::Beehive(b) => {
            if b.occupants > 3 {
                return None;
            }
            p.push(b.occupants);
        }
        WorldBlockEntityData::Lectern(l) => {
            put_i32(&mut p, l.page);
            match &l.book {
                Some(book) => {
                    p.push(1);
                    put_item(&mut p, book)?;
                }
                None => p.push(0),
            }
        }
        WorldBlockEntityData::RawNbt(nbt) => {
            if nbt.is_empty() || nbt.len() > MAX_ITEM_NBT {
                return None;
            }
            put_u16(&mut p, u16::try_from(nbt.len()).ok()?);
            p.extend_from_slice(nbt);
        }
        WorldBlockEntityData::RawNbtWithPayload { raw, inner } => {
            if raw.is_empty() || raw.len() > MAX_ITEM_NBT {
                return None;
            }
            if matches!(
                inner.as_ref(),
                WorldBlockEntityData::RawNbt(_) | WorldBlockEntityData::RawNbtWithPayload { .. }
            ) {
                return None;
            }
            put_u16(&mut p, u16::try_from(raw.len()).ok()?);
            p.extend_from_slice(raw);
            let inner = encode_block_entity_payload(inner)?;
            p.extend_from_slice(&inner);
        }
    }
    Some(p)
}

/// The bytes one [`WorldSnapshot`] encodes to, or None when it is malformed or cannot fit the u16/u8
/// fields of the wire format (palette over 65535 states, a string over 64 KiB, a shape over 255 boxes).
pub fn encode_world(s: &WorldSnapshot) -> Option<Vec<u8>> {
    use world::*;
    if s.size_x <= 0
        || s.size_z <= 0
        || s.height <= 0
        || s.size_x % 16 != 0
        || s.size_z % 16 != 0
        || s.height % 16 != 0
        || s.palette.len() > u16::MAX as usize
        || s.biome_palette.is_empty()
        || s.biome_palette.len() > u16::MAX as usize
        || u32::try_from(s.entity_types.len()).is_err()
        || u32::try_from(s.entities.len()).is_err()
        || s.block_entity_types.len() > u16::MAX as usize
        || u32::try_from(s.block_entities.len()).is_err()
    {
        return None;
    }
    let mut type_indices: std::collections::HashMap<&str, u32> =
        std::collections::HashMap::with_capacity(s.entity_types.len());
    for (i, ty) in s.entity_types.iter().enumerate() {
        let i = u32::try_from(i).ok()?;
        if type_indices.insert(ty.id.as_str(), i).is_some() {
            return None;
        }
    }
    let entity_type_indices: Vec<u32> = s
        .entities
        .iter()
        .map(|e| type_indices.get(e.kind.as_str()).copied())
        .collect::<Option<_>>()?;
    let mut be_type_indices: std::collections::HashMap<&str, u16> =
        std::collections::HashMap::with_capacity(s.block_entity_types.len());
    for (i, id) in s.block_entity_types.iter().enumerate() {
        if id.is_empty() {
            return None;
        }
        if be_type_indices
            .insert(id.as_str(), u16::try_from(i).ok()?)
            .is_some()
        {
            return None;
        }
    }
    let mut be_positions: std::collections::HashSet<[i32; 3]> =
        std::collections::HashSet::with_capacity(s.block_entities.len());
    let mut be_payloads: Vec<(u16, Vec<u8>)> = Vec::with_capacity(s.block_entities.len());
    for be in &s.block_entities {
        let type_index = *be_type_indices.get(be.kind.as_str())?;
        if !be_positions.insert(be.pos) {
            return None;
        }
        if let Some(expected) = expected_payload_kind(&be.kind)
            && !payload_matches_expected(&be.data, expected)
        {
            return None;
        }
        let payload = encode_block_entity_payload(&be.data)?;
        u16::try_from(payload.len()).ok()?;
        be_payloads.push((type_index, payload));
    }
    let chunks_x = usize::try_from(s.size_x / 16).ok()?;
    let chunks_z = usize::try_from(s.size_z / 16).ok()?;
    let sections_y = usize::try_from(s.height / 16).ok()?;
    if chunks_x > u16::MAX as usize
        || chunks_z > u16::MAX as usize
        || sections_y > u16::MAX as usize
        || s.sections.len() != chunks_x.checked_mul(chunks_z)?.checked_mul(sections_y)?
        || s.light_sections.len() != s.sections.len()
        || s.biome_sections.len() != s.sections.len()
        || s.surface_heights.len()
            != usize::try_from(s.size_x)
                .ok()?
                .checked_mul(usize::try_from(s.size_z).ok()?)?
        || s.motion_heights.len() != s.surface_heights.len()
    {
        return None;
    }
    let chunk_bits = chunks_x.checked_mul(chunks_z)?;
    if chunk_bits < 32 && s.chunk_mask & !((1u32 << chunk_bits) - 1) != 0 {
        return None;
    }
    let palette_len = u16::try_from(s.palette.len()).ok()?;
    for sec in &s.sections {
        match sec {
            WorldSection::Uniform(i) if *i >= palette_len => return None,
            WorldSection::Cells(cells)
                if cells.len() != SECTION_CELLS || cells.iter().any(|&i| i >= palette_len) =>
            {
                return None;
            }
            _ => {}
        }
    }
    for sec in &s.light_sections {
        if let WorldLightSection::Cells(cells) = sec
            && cells.len() != SECTION_CELLS
        {
            return None;
        }
    }
    let biome_palette_len = u16::try_from(s.biome_palette.len()).ok()?;
    for sec in &s.biome_sections {
        match sec {
            WorldBiomeSection::Uniform(i) if *i >= biome_palette_len => return None,
            WorldBiomeSection::Cells(cells)
                if cells.len() != BIOME_SECTION_CELLS
                    || cells.iter().any(|&i| i >= biome_palette_len) =>
            {
                return None;
            }
            _ => {}
        }
    }

    let mut buf = Vec::with_capacity(HEADER + 4096);
    buf.resize(HEADER, 0);
    for b in &s.palette {
        put_str(&mut buf, &b.id)?;
        buf.push(b.flags);
        buf.push(b.light_emission);
        buf.push(b.light_block);
        buf.push(b.render_shape);
        put_u16(&mut buf, u16::try_from(b.properties.len()).ok()?);
        for (k, v) in &b.properties {
            put_str(&mut buf, k)?;
            put_str(&mut buf, v)?;
        }
        match &b.fluid {
            Some(f) => {
                put_str(&mut buf, &f.id)?;
                buf.push(f.amount);
                buf.push(
                    (if f.source { FLUID_SOURCE } else { 0 })
                        | (if f.falling { FLUID_FALLING } else { 0 }),
                );
            }
            None => {
                put_u16(&mut buf, 0);
                buf.push(0);
                buf.push(0);
            }
        }
        let n = u8::try_from(b.outline.len()).ok()?;
        buf.push(n);
        for box6 in &b.outline {
            for v in *box6 {
                put_f32(&mut buf, v);
            }
        }
    }
    for sec in &s.sections {
        match sec {
            WorldSection::Uniform(i) => {
                buf.push(SECTION_UNIFORM);
                put_u16(&mut buf, *i);
            }
            WorldSection::Cells(cells) => {
                if let Some(&first) = cells.first()
                    && cells.iter().all(|&v| v == first)
                {
                    buf.push(SECTION_UNIFORM);
                    put_u16(&mut buf, first);
                    continue;
                }
                let mut runs: Vec<(u16, u16)> = Vec::new();
                for &v in cells {
                    if let Some(last) = runs.last_mut()
                        && last.1 == v
                    {
                        last.0 += 1;
                    } else {
                        runs.push((1, v));
                    }
                }
                let rle_size = 1 + 2 + runs.len() * 4;
                let raw_size = 1 + SECTION_CELLS * 2;
                if rle_size < raw_size {
                    buf.push(SECTION_RLE);
                    put_u16(&mut buf, u16::try_from(runs.len()).ok()?);
                    for (count, idx) in runs {
                        put_u16(&mut buf, count);
                        put_u16(&mut buf, idx);
                    }
                } else {
                    buf.push(SECTION_RAW);
                    for &v in cells {
                        put_u16(&mut buf, v);
                    }
                }
            }
        }
    }
    for sec in &s.light_sections {
        match sec {
            WorldLightSection::Uniform(v) => {
                buf.push(SECTION_UNIFORM);
                buf.push(*v);
            }
            WorldLightSection::Cells(cells) => {
                if let Some(&first) = cells.first()
                    && cells.iter().all(|&v| v == first)
                {
                    buf.push(SECTION_UNIFORM);
                    buf.push(first);
                    continue;
                }
                let mut runs: Vec<(u16, u8)> = Vec::new();
                for &v in cells {
                    if let Some(last) = runs.last_mut()
                        && last.1 == v
                    {
                        last.0 += 1;
                    } else {
                        runs.push((1, v));
                    }
                }
                let rle_size = 1 + 2 + runs.len() * 3;
                let raw_size = 1 + SECTION_CELLS;
                if rle_size < raw_size {
                    buf.push(SECTION_RLE);
                    put_u16(&mut buf, u16::try_from(runs.len()).ok()?);
                    for (count, v) in runs {
                        put_u16(&mut buf, count);
                        buf.push(v);
                    }
                } else {
                    buf.push(SECTION_RAW);
                    buf.extend_from_slice(cells);
                }
            }
        }
    }
    for id in &s.biome_palette {
        put_str(&mut buf, id)?;
    }
    for sec in &s.biome_sections {
        match sec {
            WorldBiomeSection::Uniform(i) => {
                buf.push(SECTION_UNIFORM);
                put_u16(&mut buf, *i);
            }
            WorldBiomeSection::Cells(cells) => {
                if let Some(&first) = cells.first()
                    && cells.iter().all(|&v| v == first)
                {
                    buf.push(SECTION_UNIFORM);
                    put_u16(&mut buf, first);
                    continue;
                }
                let mut runs: Vec<(u16, u16)> = Vec::new();
                for &v in cells {
                    if let Some(last) = runs.last_mut()
                        && last.1 == v
                    {
                        last.0 += 1;
                    } else {
                        runs.push((1, v));
                    }
                }
                let rle_size = 1 + 2 + runs.len() * 4;
                let raw_size = 1 + BIOME_SECTION_CELLS * 2;
                if rle_size < raw_size {
                    buf.push(SECTION_RLE);
                    put_u16(&mut buf, u16::try_from(runs.len()).ok()?);
                    for (count, idx) in runs {
                        put_u16(&mut buf, count);
                        put_u16(&mut buf, idx);
                    }
                } else {
                    buf.push(SECTION_RAW);
                    for &v in cells {
                        put_u16(&mut buf, v);
                    }
                }
            }
        }
    }
    for &h in s.surface_heights.iter().chain(&s.motion_heights) {
        put_i32(&mut buf, h);
    }
    for ty in &s.entity_types {
        put_str(&mut buf, &ty.id)?;
        put_f32(&mut buf, ty.width);
        put_f32(&mut buf, ty.height);
        put_f32(&mut buf, ty.eye_height);
        buf.push(ty.category);
        buf.push(ty.flags);
    }
    for (e, type_index) in s.entities.iter().zip(entity_type_indices) {
        put_i32(&mut buf, e.id);
        put_u32(&mut buf, type_index);
        for v in e.position {
            put_f64(&mut buf, v);
        }
        for v in e.bounds {
            put_f64(&mut buf, v);
        }
        for v in [
            e.width,
            e.height,
            e.eye_height,
            e.yaw,
            e.pitch,
            e.body_yaw,
            e.head_yaw,
            e.health,
            e.max_health,
        ] {
            put_f32(&mut buf, v);
        }
        let (hi, lo) = e.uuid.map_or((0, 0), |u| ((u >> 64) as u64, u as u64));
        put_u64(&mut buf, hi);
        put_u64(&mut buf, lo);
        put_u32(&mut buf, e.flags);
        put_str(&mut buf, &e.name)?;
        put_str(&mut buf, &e.name_json)?;
        for v in e.velocity {
            put_f64(&mut buf, v);
        }
        if e.pose > 17
            || e.vehicle < -1
            || e.passengers.len() > MAX_ENTITY_PASSENGERS
            || e.effects.len() > MAX_ENTITY_EFFECTS
        {
            return None;
        }
        buf.push(e.pose);
        put_f32(&mut buf, e.absorption);
        put_i32(&mut buf, e.vehicle);
        put_u16(&mut buf, u16::try_from(e.passengers.len()).ok()?);
        for (i, &id) in e.passengers.iter().enumerate() {
            if id < 0 || e.passengers[..i].contains(&id) {
                return None;
            }
            put_i32(&mut buf, id);
        }
        put_u16(&mut buf, u16::try_from(e.effects.len()).ok()?);
        for fx in &e.effects {
            if fx.id.is_empty() || fx.flags & !7 != 0 {
                return None;
            }
            put_str(&mut buf, &fx.id)?;
            buf.push(fx.amplifier);
            put_i32(&mut buf, fx.duration);
            buf.push(fx.flags);
        }
        let mut mask = 0u8;
        let slots = [
            &e.equipment.mainhand,
            &e.equipment.offhand,
            &e.equipment.feet,
            &e.equipment.legs,
            &e.equipment.chest,
            &e.equipment.head,
        ];
        for (bit, slot) in slots.into_iter().enumerate() {
            if slot.is_some() {
                mask |= 1 << bit;
            }
        }
        buf.push(mask);
        for slot in slots.into_iter().flatten() {
            put_item(&mut buf, slot)?;
        }
        if e.leash_holder < -1 {
            return None;
        }
        buf.push(e.variant);
        buf.push(e.variant2);
        buf.push(e.variant3);
        buf.push(e.color);
        put_i16(&mut buf, e.size);
        put_str(&mut buf, &e.variant_id)?;
        match e.owner {
            Some(owner) => {
                buf.push(1);
                put_u64(&mut buf, (owner >> 64) as u64);
                put_u64(&mut buf, owner as u64);
            }
            None => buf.push(0),
        }
        put_i32(&mut buf, e.leash_holder);
        match e.leash_pos {
            Some([x, y, z]) => {
                buf.push(1);
                put_i32(&mut buf, x);
                put_i32(&mut buf, y);
                put_i32(&mut buf, z);
            }
            None => buf.push(0),
        }
        buf.push(e.entity_flags);
        put_i32(&mut buf, e.villager_xp);
    }
    for id in &s.block_entity_types {
        put_str(&mut buf, id)?;
    }
    for (be, (type_index, payload)) in s.block_entities.iter().zip(be_payloads) {
        put_i32(&mut buf, be.pos[0]);
        put_i32(&mut buf, be.pos[1]);
        put_i32(&mut buf, be.pos[2]);
        put_u16(&mut buf, type_index);
        put_u16(&mut buf, u16::try_from(payload.len()).ok()?);
        buf.extend_from_slice(&payload);
    }
    let total = u32::try_from(buf.len()).ok()?;
    if total as usize > BUFFER_LEN {
        return None;
    }
    buf[..HEADER].fill(0);
    let mut hdr = |at: usize, bytes: &[u8]| buf[at..at + bytes.len()].copy_from_slice(bytes);
    hdr(TOTAL_LEN, &total.to_le_bytes());
    hdr(FORMAT_VERSION, &VERSION.to_le_bytes());
    hdr(SEQUENCE, &s.sequence.to_le_bytes());
    hdr(ORIGIN_X, &s.origin_x.to_le_bytes());
    hdr(MIN_Y, &s.min_y.to_le_bytes());
    hdr(ORIGIN_Z, &s.origin_z.to_le_bytes());
    hdr(SIZE_X, &s.size_x.to_le_bytes());
    hdr(SIZE_Z, &s.size_z.to_le_bytes());
    hdr(HEIGHT, &s.height.to_le_bytes());
    hdr(LOGICAL_HEIGHT, &s.logical_height.to_le_bytes());
    hdr(AMBIENT_LIGHT, &s.ambient_light.to_le_bytes());
    hdr(CHUNKS_X, &(chunks_x as u16).to_le_bytes());
    hdr(CHUNKS_Z, &(chunks_z as u16).to_le_bytes());
    hdr(CHUNK_MASK, &s.chunk_mask.to_le_bytes());
    hdr(SECTION_COUNT_Y, &(sections_y as u16).to_le_bytes());
    hdr(PALETTE_COUNT, &(s.palette.len() as u32).to_le_bytes());
    hdr(SECTION_COUNT, &(s.sections.len() as u32).to_le_bytes());
    hdr(
        HEIGHTMAP_COLUMNS,
        &(s.surface_heights.len() as u32).to_le_bytes(),
    );
    let dim_flags = (if s.has_skylight { DIM_SKYLIGHT } else { 0 })
        | (if s.has_ceiling { DIM_CEILING } else { 0 });
    hdr(DIM_FLAGS, &[dim_flags]);
    hdr(ENTITY_COUNT, &(s.entities.len() as u32).to_le_bytes());
    hdr(
        ENTITY_TYPE_COUNT,
        &(s.entity_types.len() as u32).to_le_bytes(),
    );
    hdr(
        BIOME_PALETTE_COUNT,
        &(s.biome_palette.len() as u32).to_le_bytes(),
    );
    hdr(
        BLOCK_ENTITY_TYPE_COUNT,
        &(s.block_entity_types.len() as u32).to_le_bytes(),
    );
    hdr(
        BLOCK_ENTITY_COUNT,
        &(s.block_entities.len() as u32).to_le_bytes(),
    );
    Some(buf)
}

/// Writes `s` into the world snapshot buffer (`Bridge.WORLD`). False (nothing written) when it does not
/// fit or is malformed.
pub fn write_world(buf: &mut [u8], s: &WorldSnapshot) -> bool {
    let Some(bytes) = encode_world(s) else {
        return false;
    };
    if bytes.len() > buf.len() {
        return false;
    }
    buf[..bytes.len()].copy_from_slice(&bytes);
    true
}

struct WorldReader<'a> {
    b: &'a [u8],
    at: usize,
}
impl<'a> WorldReader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| "world snapshot offset overflow".to_owned())?;
        let s = self
            .b
            .get(self.at..end)
            .ok_or_else(|| format!("world snapshot truncated at byte {}", self.at))?;
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        let bytes = self.take(n)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| "world snapshot string is not UTF-8".to_owned())
    }
}

fn read_item(r: &mut WorldReader) -> Result<WorldItemStack, String> {
    let item = r.string()?;
    if item.is_empty() {
        return Err("world snapshot block entity item id is empty".to_owned());
    }
    let count = r.u32()?;
    if count == 0 {
        return Err("world snapshot block entity item count is zero".to_owned());
    }
    let components = r.i32()?;
    let damage = r.i32()?;
    if damage < 0 {
        return Err(format!("world snapshot item damage {damage} is negative"));
    }
    let max_damage = r.i32()?;
    if max_damage < 0 {
        return Err(format!(
            "world snapshot item max damage {max_damage} is negative"
        ));
    }
    let nbt_len = r.u16()? as usize;
    if nbt_len > world::MAX_ITEM_NBT {
        return Err(format!(
            "world snapshot item nbt length {nbt_len} exceeds {}",
            world::MAX_ITEM_NBT
        ));
    }
    let nbt = if nbt_len == 0 {
        None
    } else {
        Some(r.take(nbt_len)?.to_vec())
    };
    Ok(WorldItemStack {
        item,
        count,
        components,
        damage,
        max_damage,
        nbt,
    })
}

fn read_sign_side(r: &mut WorldReader) -> Result<WorldSignSide, String> {
    let color = r.u8()?;
    if color >= 16 {
        return Err(format!(
            "world snapshot sign colour {color} is out of range"
        ));
    }
    let flags = r.u8()?;
    if flags & !1 != 0 {
        return Err(format!(
            "world snapshot sign flags {flags} have unknown bits"
        ));
    }
    let lines = [r.string()?, r.string()?, r.string()?, r.string()?];
    Ok(WorldSignSide {
        lines,
        color,
        glowing: flags & 1 != 0,
    })
}

/// Decodes one block entity payload (`[kind, version, fields...]`), checking bounds, lengths,
/// enumerations and that no payload bytes are left over.
fn decode_block_entity_payload(payload: &[u8]) -> Result<WorldBlockEntityData, String> {
    use world::*;
    if payload.len() < 2 {
        return Err("world snapshot block entity payload is truncated".to_owned());
    }
    let kind = payload[0];
    let version = payload[1];
    if version != BE_PAYLOAD_VERSION {
        return Err(format!(
            "world snapshot block entity payload version {version} is not {BE_PAYLOAD_VERSION}"
        ));
    }
    let mut r = WorldReader { b: payload, at: 2 };
    let data = match kind {
        BE_KIND_EMPTY => WorldBlockEntityData::Empty,
        BE_KIND_SIGN => {
            let flags = r.u8()?;
            if flags & !1 != 0 {
                return Err(format!(
                    "world snapshot sign flags {flags} have unknown bits"
                ));
            }
            let front = read_sign_side(&mut r)?;
            let back = read_sign_side(&mut r)?;
            WorldBlockEntityData::Sign(WorldSign {
                waxed: flags & 1 != 0,
                front,
                back,
            })
        }
        BE_KIND_CONTAINER => {
            let size = r.u16()?;
            if size == 0 || size > BE_MAX_CONTAINER_SLOTS {
                return Err(format!(
                    "world snapshot container size {size} is out of range"
                ));
            }
            let item_count = r.u16()? as usize;
            if item_count > size as usize {
                return Err("world snapshot container item count exceeds its size".to_owned());
            }
            let mut items = Vec::with_capacity(item_count);
            let mut last: Option<u16> = None;
            for _ in 0..item_count {
                let slot = r.u16()?;
                if slot >= size || last.is_some_and(|l| slot <= l) {
                    return Err(
                        "world snapshot container slots are out of range or unsorted".to_owned(),
                    );
                }
                last = Some(slot);
                items.push(WorldContainerSlot {
                    slot,
                    stack: read_item(&mut r)?,
                });
            }
            WorldBlockEntityData::Container(WorldContainer { size, items })
        }
        BE_KIND_BANNER => {
            let base_color = r.u8()?;
            if base_color >= 16 {
                return Err(format!(
                    "world snapshot banner colour {base_color} is out of range"
                ));
            }
            let layer_count = r.u16()? as usize;
            if layer_count > 64 {
                return Err("world snapshot banner has too many layers".to_owned());
            }
            let mut layers = Vec::with_capacity(layer_count);
            for _ in 0..layer_count {
                let pattern = r.string()?;
                if pattern.is_empty() {
                    return Err("world snapshot banner pattern is empty".to_owned());
                }
                let color = r.u8()?;
                if color >= 16 {
                    return Err(format!(
                        "world snapshot banner layer colour {color} is out of range"
                    ));
                }
                layers.push(WorldBannerLayer { pattern, color });
            }
            let name = match r.u8()? {
                0 => None,
                1 => Some(r.string()?),
                other => {
                    return Err(format!(
                        "world snapshot banner has_name flag {other} is not 0 or 1"
                    ));
                }
            };
            WorldBlockEntityData::Banner(WorldBanner {
                base_color,
                layers,
                name,
            })
        }
        BE_KIND_SPAWNER => WorldBlockEntityData::Spawner(WorldSpawner {
            entity: r.string()?,
        }),
        BE_KIND_COMMAND_BLOCK => {
            let command = r.string()?;
            let flags = r.u8()?;
            if flags & !3 != 0 {
                return Err(format!(
                    "world snapshot command block flags {flags} have unknown bits"
                ));
            }
            WorldBlockEntityData::CommandBlock(WorldCommandBlock {
                command,
                auto: flags & 1 != 0,
                powered: flags & 2 != 0,
            })
        }
        BE_KIND_BEEHIVE => {
            let occupants = r.u8()?;
            if occupants > 3 {
                return Err(format!(
                    "world snapshot beehive occupant count {occupants} is out of range"
                ));
            }
            WorldBlockEntityData::Beehive(WorldBeehive { occupants })
        }
        BE_KIND_LECTERN => {
            let page = r.i32()?;
            let book = match r.u8()? {
                0 => None,
                1 => Some(read_item(&mut r)?),
                other => {
                    return Err(format!(
                        "world snapshot lectern has_book flag {other} is not 0 or 1"
                    ));
                }
            };
            WorldBlockEntityData::Lectern(WorldLectern { page, book })
        }
        BE_KIND_RAW_NBT => {
            let nbt_len = r.u16()? as usize;
            if nbt_len == 0 || nbt_len > MAX_ITEM_NBT {
                return Err(format!(
                    "world snapshot raw NBT payload length {nbt_len} is out of range"
                ));
            }
            WorldBlockEntityData::RawNbt(r.take(nbt_len)?.to_vec())
        }
        BE_KIND_RAW_NBT_WITH_PAYLOAD => {
            let raw_len = r.u16()? as usize;
            if raw_len == 0 || raw_len > MAX_ITEM_NBT {
                return Err(format!(
                    "world snapshot raw NBT wrapper length {raw_len} is out of range"
                ));
            }
            let raw = r.take(raw_len)?.to_vec();
            let inner_start = r.at;
            match payload.get(inner_start).copied() {
                None => {
                    return Err("world snapshot raw NBT wrapper has no inner payload".to_owned());
                }
                Some(BE_KIND_RAW_NBT | BE_KIND_RAW_NBT_WITH_PAYLOAD) => {
                    return Err(
                        "world snapshot raw NBT wrapper inner payload cannot be raw NBT".to_owned(),
                    );
                }
                Some(_) => {}
            }
            let inner = decode_block_entity_payload(&payload[inner_start..])?;
            r.at = payload.len();
            WorldBlockEntityData::RawNbtWithPayload {
                raw,
                inner: Box::new(inner),
            }
        }
        other => {
            return Err(format!(
                "world snapshot has unknown block entity payload kind {other}"
            ));
        }
    };
    if r.at != payload.len() {
        return Err(format!(
            "world snapshot block entity payload has {} trailing bytes",
            payload.len() - r.at
        ));
    }
    Ok(data)
}

/// Decodes a world snapshot buffer (its total length at offset 0), checking every index and count.
pub fn decode_world(buf: &[u8]) -> Result<WorldSnapshot, String> {
    use world::*;
    let mut head = WorldReader { b: buf, at: 0 };
    let total = head.u32()? as usize;
    if total < HEADER || total > buf.len() {
        return Err(format!(
            "world snapshot length {total} is outside the buffer"
        ));
    }
    let data = &buf[..total];
    let hdr = |at: usize| -> &[u8] { &data[at..] };
    let u32_at = |at: usize| u32::from_le_bytes(hdr(at)[..4].try_into().unwrap());
    let i32_at = |at: usize| i32::from_le_bytes(hdr(at)[..4].try_into().unwrap());
    let u16_at = |at: usize| u16::from_le_bytes(hdr(at)[..2].try_into().unwrap());
    let version = u32_at(FORMAT_VERSION);
    if version != VERSION {
        return Err(format!("world snapshot version {version} is not {VERSION}"));
    }
    let sequence = u64::from_le_bytes(hdr(SEQUENCE)[..8].try_into().unwrap());
    let origin_x = i32_at(ORIGIN_X);
    let min_y = i32_at(MIN_Y);
    let origin_z = i32_at(ORIGIN_Z);
    let size_x = i32_at(SIZE_X);
    let size_z = i32_at(SIZE_Z);
    let height = i32_at(HEIGHT);
    let logical_height = i32_at(LOGICAL_HEIGHT);
    let ambient_light = f32::from_le_bytes(hdr(AMBIENT_LIGHT)[..4].try_into().unwrap());
    let chunks_x = u16_at(CHUNKS_X);
    let chunks_z = u16_at(CHUNKS_Z);
    let chunk_mask = u32_at(CHUNK_MASK);
    let sections_y = u16_at(SECTION_COUNT_Y);
    let palette_count = u32_at(PALETTE_COUNT) as usize;
    let section_count = u32_at(SECTION_COUNT) as usize;
    let columns = u32_at(HEIGHTMAP_COLUMNS) as usize;
    let dim_flags = data[DIM_FLAGS];
    let entity_count = u32_at(ENTITY_COUNT) as usize;
    let entity_type_count = u32_at(ENTITY_TYPE_COUNT) as usize;
    let biome_palette_count = u32_at(BIOME_PALETTE_COUNT) as usize;
    let block_entity_type_count = u32_at(BLOCK_ENTITY_TYPE_COUNT) as usize;
    let block_entity_count = u32_at(BLOCK_ENTITY_COUNT) as usize;
    if size_x <= 0
        || size_z <= 0
        || height <= 0
        || size_x % 16 != 0
        || size_z % 16 != 0
        || height % 16 != 0
        || chunks_x as i32 * 16 != size_x
        || chunks_z as i32 * 16 != size_z
        || sections_y as i32 * 16 != height
        || palette_count > u16::MAX as usize
        || biome_palette_count == 0
        || biome_palette_count > u16::MAX as usize
        || section_count != chunks_x as usize * chunks_z as usize * sections_y as usize
        || columns != size_x as usize * size_z as usize
        || block_entity_type_count > u16::MAX as usize
        || block_entity_type_count > total / 2
        || block_entity_count > total / 16
    {
        return Err("world snapshot header is inconsistent".to_owned());
    }
    let chunk_bits = chunks_x as usize * chunks_z as usize;
    if chunk_bits < 32 && chunk_mask & !((1u32 << chunk_bits) - 1) != 0 {
        return Err("world snapshot chunk mask has bits outside the chunk grid".to_owned());
    }
    let mut r = WorldReader {
        b: data,
        at: HEADER,
    };
    let mut palette = Vec::with_capacity(palette_count.min(4096));
    for _ in 0..palette_count {
        let id = r.string()?;
        let flags = r.u8()?;
        let light_emission = r.u8()?;
        let light_block = r.u8()?;
        let render_shape = r.u8()?;
        let prop_count = r.u16()? as usize;
        let mut properties = Vec::with_capacity(prop_count.min(64));
        for _ in 0..prop_count {
            properties.push((r.string()?, r.string()?));
        }
        let fluid_id = r.string()?;
        let amount = r.u8()?;
        let fflags = r.u8()?;
        let fluid = if fluid_id.is_empty() {
            None
        } else {
            Some(WorldFluid {
                id: fluid_id,
                amount,
                source: fflags & FLUID_SOURCE != 0,
                falling: fflags & FLUID_FALLING != 0,
            })
        };
        let outline_count = r.u8()? as usize;
        let mut outline = Vec::with_capacity(outline_count);
        for _ in 0..outline_count {
            outline.push([r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?]);
        }
        palette.push(WorldBlock {
            id,
            properties,
            fluid,
            flags,
            light_emission,
            light_block,
            render_shape,
            outline,
        });
    }
    let palette_len = palette_count as u16;
    let mut sections = Vec::with_capacity(section_count.min(4096));
    for _ in 0..section_count {
        let kind = r.u8()?;
        match kind {
            SECTION_UNIFORM => {
                let i = r.u16()?;
                if i >= palette_len {
                    return Err("world snapshot uniform palette index is out of range".to_owned());
                }
                sections.push(WorldSection::Uniform(i));
            }
            SECTION_RAW => {
                let mut cells = Vec::with_capacity(SECTION_CELLS);
                for _ in 0..SECTION_CELLS {
                    let i = r.u16()?;
                    if i >= palette_len {
                        return Err("world snapshot raw palette index is out of range".to_owned());
                    }
                    cells.push(i);
                }
                sections.push(WorldSection::Cells(cells));
            }
            SECTION_RLE => {
                let runs = r.u16()? as usize;
                let mut cells = Vec::with_capacity(SECTION_CELLS);
                for _ in 0..runs {
                    let count = r.u16()? as usize;
                    let i = r.u16()?;
                    if i >= palette_len || cells.len() + count > SECTION_CELLS {
                        return Err("world snapshot RLE run is out of range".to_owned());
                    }
                    cells.extend(std::iter::repeat_n(i, count));
                }
                if cells.len() != SECTION_CELLS {
                    return Err("world snapshot RLE runs do not fill a section".to_owned());
                }
                sections.push(WorldSection::Cells(cells));
            }
            other => return Err(format!("world snapshot has unknown section kind {other}")),
        }
    }
    let mut light_sections = Vec::with_capacity(section_count.min(4096));
    for _ in 0..section_count {
        let kind = r.u8()?;
        match kind {
            SECTION_UNIFORM => light_sections.push(WorldLightSection::Uniform(r.u8()?)),
            SECTION_RAW => {
                let mut cells = Vec::with_capacity(SECTION_CELLS);
                for _ in 0..SECTION_CELLS {
                    cells.push(r.u8()?);
                }
                light_sections.push(WorldLightSection::Cells(cells));
            }
            SECTION_RLE => {
                let runs = r.u16()? as usize;
                let mut cells = Vec::with_capacity(SECTION_CELLS);
                for _ in 0..runs {
                    let count = r.u16()? as usize;
                    let v = r.u8()?;
                    if cells.len() + count > SECTION_CELLS {
                        return Err("world snapshot light RLE run is out of range".to_owned());
                    }
                    cells.extend(std::iter::repeat_n(v, count));
                }
                if cells.len() != SECTION_CELLS {
                    return Err("world snapshot light RLE runs do not fill a section".to_owned());
                }
                light_sections.push(WorldLightSection::Cells(cells));
            }
            other => {
                return Err(format!(
                    "world snapshot has unknown light section kind {other}"
                ));
            }
        }
    }
    let mut biome_palette = Vec::with_capacity(biome_palette_count.min(1024));
    for _ in 0..biome_palette_count {
        biome_palette.push(r.string()?);
    }
    let biome_palette_len = biome_palette_count as u16;
    let mut biome_sections = Vec::with_capacity(section_count.min(4096));
    for _ in 0..section_count {
        let kind = r.u8()?;
        match kind {
            SECTION_UNIFORM => {
                let i = r.u16()?;
                if i >= biome_palette_len {
                    return Err(
                        "world snapshot uniform biome palette index is out of range".to_owned()
                    );
                }
                biome_sections.push(WorldBiomeSection::Uniform(i));
            }
            SECTION_RAW => {
                let mut cells = Vec::with_capacity(BIOME_SECTION_CELLS);
                for _ in 0..BIOME_SECTION_CELLS {
                    let i = r.u16()?;
                    if i >= biome_palette_len {
                        return Err(
                            "world snapshot raw biome palette index is out of range".to_owned()
                        );
                    }
                    cells.push(i);
                }
                biome_sections.push(WorldBiomeSection::Cells(cells));
            }
            SECTION_RLE => {
                let runs = r.u16()? as usize;
                let mut cells = Vec::with_capacity(BIOME_SECTION_CELLS);
                for _ in 0..runs {
                    let count = r.u16()? as usize;
                    let i = r.u16()?;
                    if i >= biome_palette_len || cells.len() + count > BIOME_SECTION_CELLS {
                        return Err("world snapshot biome RLE run is out of range".to_owned());
                    }
                    cells.extend(std::iter::repeat_n(i, count));
                }
                if cells.len() != BIOME_SECTION_CELLS {
                    return Err("world snapshot biome RLE runs do not fill a section".to_owned());
                }
                biome_sections.push(WorldBiomeSection::Cells(cells));
            }
            other => {
                return Err(format!(
                    "world snapshot has unknown biome section kind {other}"
                ));
            }
        }
    }
    let heights = |src: &mut WorldReader| -> Result<Vec<i32>, String> {
        let mut v = Vec::with_capacity(columns);
        for _ in 0..columns {
            v.push(src.i32()?);
        }
        Ok(v)
    };
    let surface_heights = heights(&mut r)?;
    let motion_heights = heights(&mut r)?;
    let mut entity_types = Vec::with_capacity(entity_type_count.min(1024));
    for _ in 0..entity_type_count {
        entity_types.push(WorldEntityType {
            id: r.string()?,
            width: r.f32()?,
            height: r.f32()?,
            eye_height: r.f32()?,
            category: r.u8()?,
            flags: r.u8()?,
        });
    }
    let mut entities = Vec::with_capacity(entity_count.min(4096));
    for _ in 0..entity_count {
        let id = r.i32()?;
        let type_index = r.u32()? as usize;
        let Some(kind) = entity_types.get(type_index).map(|t| t.id.clone()) else {
            return Err(format!(
                "world snapshot entity type index {type_index} is out of range"
            ));
        };
        let position = [r.f64()?, r.f64()?, r.f64()?];
        let bounds = [r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?];
        let width = r.f32()?;
        let height = r.f32()?;
        let eye_height = r.f32()?;
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        let body_yaw = r.f32()?;
        let head_yaw = r.f32()?;
        let health = r.f32()?;
        let max_health = r.f32()?;
        let hi = r.u64()?;
        let lo = r.u64()?;
        let uuid = (hi != 0 || lo != 0).then(|| (u128::from(hi) << 64) | u128::from(lo));
        let flags = r.u32()?;
        let name = r.string()?;
        let name_json = r.string()?;
        let velocity = [r.f64()?, r.f64()?, r.f64()?];
        let pose = r.u8()?;
        if pose > 17 {
            return Err(format!("world snapshot entity pose {pose} is out of range"));
        }
        let absorption = r.f32()?;
        let vehicle = r.i32()?;
        if vehicle < -1 {
            return Err(format!(
                "world snapshot entity vehicle {vehicle} is out of range"
            ));
        }
        let passenger_count = r.u16()? as usize;
        if passenger_count > MAX_ENTITY_PASSENGERS {
            return Err(format!(
                "world snapshot entity has {passenger_count} passengers, above {MAX_ENTITY_PASSENGERS}"
            ));
        }
        let mut passengers: Vec<i32> = Vec::with_capacity(passenger_count);
        for _ in 0..passenger_count {
            let p = r.i32()?;
            if p < 0 {
                return Err(format!(
                    "world snapshot entity passenger id {p} is negative"
                ));
            }
            if passengers.contains(&p) {
                return Err(format!("world snapshot entity has duplicate passenger {p}"));
            }
            passengers.push(p);
        }
        let effect_count = r.u16()? as usize;
        if effect_count > MAX_ENTITY_EFFECTS {
            return Err(format!(
                "world snapshot entity has {effect_count} effects, above {MAX_ENTITY_EFFECTS}"
            ));
        }
        let mut effects = Vec::with_capacity(effect_count.min(MAX_ENTITY_EFFECTS));
        for _ in 0..effect_count {
            let id = r.string()?;
            if id.is_empty() {
                return Err("world snapshot entity effect id is empty".to_owned());
            }
            let amplifier = r.u8()?;
            let duration = r.i32()?;
            let flags = r.u8()?;
            if flags & !7 != 0 {
                return Err(format!(
                    "world snapshot entity effect flags {flags} have unknown bits"
                ));
            }
            effects.push(WorldEffect {
                id,
                amplifier,
                duration,
                flags,
            });
        }
        let mask = r.u8()?;
        if mask & !0x3f != 0 {
            return Err(format!(
                "world snapshot entity equipment mask {mask} has unknown bits"
            ));
        }
        let mut slot = |bit: u8| -> Result<Option<WorldItemStack>, String> {
            if mask & (1 << bit) != 0 {
                Ok(Some(read_item(&mut r)?))
            } else {
                Ok(None)
            }
        };
        let equipment = WorldEquipment {
            mainhand: slot(0)?,
            offhand: slot(1)?,
            feet: slot(2)?,
            legs: slot(3)?,
            chest: slot(4)?,
            head: slot(5)?,
        };
        let variant = r.u8()?;
        let variant2 = r.u8()?;
        let variant3 = r.u8()?;
        let color = r.u8()?;
        let size = r.i16()?;
        let variant_id = r.string()?;
        let owner = match r.u8()? {
            0 => None,
            1 => {
                let hi = r.u64()?;
                let lo = r.u64()?;
                Some((u128::from(hi) << 64) | u128::from(lo))
            }
            other => {
                return Err(format!(
                    "world snapshot entity owner_present flag {other} is not 0 or 1"
                ));
            }
        };
        let leash_holder = r.i32()?;
        if leash_holder < -1 {
            return Err(format!(
                "world snapshot entity leash holder {leash_holder} is out of range"
            ));
        }
        let leash_pos = match r.u8()? {
            0 => None,
            1 => Some([r.i32()?, r.i32()?, r.i32()?]),
            other => {
                return Err(format!(
                    "world snapshot entity leash_pos_present flag {other} is not 0 or 1"
                ));
            }
        };
        let entity_flags = r.u8()?;
        let villager_xp = r.i32()?;
        entities.push(WorldEntity {
            id,
            kind,
            position,
            bounds,
            width,
            height,
            eye_height,
            yaw,
            pitch,
            body_yaw,
            head_yaw,
            health,
            max_health,
            uuid,
            flags,
            name,
            name_json,
            velocity,
            pose,
            absorption,
            vehicle,
            passengers,
            effects,
            equipment,
            variant,
            variant2,
            variant3,
            color,
            size,
            variant_id,
            owner,
            leash_holder,
            leash_pos,
            entity_flags,
            villager_xp,
        });
    }
    let mut block_entity_types = Vec::with_capacity(block_entity_type_count.min(64));
    for _ in 0..block_entity_type_count {
        let id = r.string()?;
        if id.is_empty() || block_entity_types.contains(&id) {
            return Err("world snapshot block entity type ids are empty or duplicated".to_owned());
        }
        block_entity_types.push(id);
    }
    let mut block_entities = Vec::with_capacity(block_entity_count.min(1024));
    let mut block_entity_positions = std::collections::HashSet::new();
    for _ in 0..block_entity_count {
        let pos = [r.i32()?, r.i32()?, r.i32()?];
        if !block_entity_positions.insert(pos) {
            return Err("world snapshot has two block entities at one position".to_owned());
        }
        let type_index = r.u16()? as usize;
        let Some(kind) = block_entity_types.get(type_index) else {
            return Err(format!(
                "world snapshot block entity type index {type_index} is out of range"
            ));
        };
        let payload_len = r.u16()? as usize;
        let payload = r.take(payload_len)?;
        let data = decode_block_entity_payload(payload)?;
        if let Some(expected) = expected_payload_kind(kind)
            && !payload_matches_expected(&data, expected)
        {
            return Err(format!(
                "world snapshot block entity {kind} has payload kind {} but expected {expected}",
                data.kind()
            ));
        }
        block_entities.push(WorldBlockEntity {
            pos,
            kind: kind.clone(),
            data,
        });
    }
    if r.at != total {
        return Err(format!(
            "world snapshot has {} trailing bytes",
            total - r.at
        ));
    }
    Ok(WorldSnapshot {
        sequence,
        origin_x,
        origin_z,
        size_x,
        size_z,
        min_y,
        height,
        logical_height,
        ambient_light,
        has_skylight: dim_flags & DIM_SKYLIGHT != 0,
        has_ceiling: dim_flags & DIM_CEILING != 0,
        chunk_mask,
        palette,
        sections,
        light_sections,
        biome_palette,
        biome_sections,
        surface_heights,
        motion_heights,
        entity_types,
        entities,
        block_entity_types,
        block_entities,
    })
}

/// How a mesh's vertices make shapes (`DrawList` modes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshMode {
    Quads,
    Triangles,
    TriangleStrip,
    TriangleFan,
    Lines,
    DebugLines,
    DebugLineStrip,
}
impl MeshMode {
    fn from_wire(b: u8) -> Option<Self> {
        Some(match b {
            0 => Self::Quads,
            1 => Self::Triangles,
            2 => Self::TriangleStrip,
            3 => Self::TriangleFan,
            4 => Self::Lines,
            5 => Self::DebugLines,
            6 => Self::DebugLineStrip,
            _ => return None,
        })
    }
}

/// One vertex of a recorded mesh, the mod's model-view and shader colour applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub argb: u32,
}

/// One vertex of a `TexturedMesh` HUD draw: GUI position, `0xAARRGGBB` colour and texture
/// coordinates (read as `uv_space` says).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexturedVertex {
    pub pos: [f32; 3],
    pub argb: u32,
    pub uv: [f32; 2],
}

/// One styled run of a [`DrawOp::TextStyled`] HUD text op.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub text: String,
    /// `draw::ST_*` bits only.
    pub style_flags: u8,
    /// The run's RGB colour; inherited from the op's default RGB when `ST_COLOR` is unset.
    pub rgb: i32,
    /// The run's `shadow_color` ARGB when `ST_SHADOW_COLOR` is set.
    pub shadow_argb: i32,
}

/// One thing the mods drew, in GUI coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp<'a> {
    /// `GuiGraphics.drawString`: legacy `§` codes are formatting.
    Text {
        x: f32,
        y: f32,
        argb: u32,
        shadow: bool,
        text: &'a str,
    },
    Fill {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        argb: u32,
    },
    Mesh {
        pipeline: i32,
        mode: MeshMode,
        vertices: Vec<Vertex>,
    },
    Item {
        x: f32,
        y: f32,
        item: i32,
        count: i32,
    },
    /// `GuiGraphics.fillGradient`: `top_argb` at `y1`, `bottom_argb` at `y2`.
    Gradient {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        top_argb: u32,
        bottom_argb: u32,
    },
    /// `GuiGraphics.blitSprite`: `sprite` is the sprite's resource id (`minecraft:widget/button`), drawn
    /// at `x, y` size `w × h` in `argb`.
    Sprite {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        argb: u32,
        sprite: &'a str,
    },
    /// `GuiGraphics.blit`: `texture` is the texture's resource id (`minecraft:textures/gui/x.png`), the
    /// `src_w × src_h` texel region at `u, v` of a `tex_w × tex_h` texture drawn at `x, y` size `w × h`.
    Texture {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u: f32,
        v: f32,
        src_w: f32,
        src_h: f32,
        tex_w: f32,
        tex_h: f32,
        argb: u32,
        texture: &'a str,
    },
    /// `DrawList.texturedMesh`: `vertices` drawn on the HUD over the shared atlas texture. `mode`
    /// says how they make shapes (quads and triangles are drawn), `uv_space` how their `u, v` are
    /// read: 0 = the white texel, 1 = shared-atlas UVs, 2 = sprite-local 0..1 UVs of `texture`;
    /// `texture` is a texture or sprite resource id (empty when unneeded).
    TexturedMesh {
        mode: MeshMode,
        uv_space: u8,
        texture: &'a str,
        vertices: Vec<TexturedVertex>,
    },
    /// `GuiGraphics.blitSprite` with a region: the `src_w × src_h` texel region at `u, v` of the
    /// sprite `sprite` (`tex_w × tex_h` texels) drawn at `x, y` size `w × h` in `argb`.
    SpriteRegion {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u: f32,
        v: f32,
        src_w: f32,
        src_h: f32,
        tex_w: f32,
        tex_h: f32,
        argb: u32,
        sprite: &'a str,
    },
    /// `DrawList.textStyled`: styled text spans (`draw::TEXT_STYLED`). `argb` is the default
    /// colour with alpha in its top byte, `bg_argb` the background colour when
    /// `draw::TEXT_BACKGROUND` is set, `flags` a mask of `draw::TEXT_*` and `runs` the styled
    /// runs (`draw::ST_*` bits).
    TextStyled {
        x: f32,
        y: f32,
        argb: i32,
        bg_argb: i32,
        flags: u8,
        runs: Vec<TextRun>,
    },
}

/// A little-endian reader that never panics: every read is checked.
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn i16(&mut self) -> Option<i16> {
        Some(i16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn str(&mut self, n: usize) -> Option<&'a str> {
        std::str::from_utf8(self.take(n)?).ok()
    }
}

/// The ops of a draw list buffer (its 4-byte header included). Unknown op bytes, unknown
/// flag/style bits, non-finite styled-text coordinates, lengths past the buffer and non-UTF-8
/// strings are errors, never panics.
pub fn draw_ops(buf: &[u8]) -> Result<Vec<DrawOp<'_>>, String> {
    let used = used(buf);
    let mut r = Reader {
        b: &buf[..used],
        at: 4,
    };
    let mut ops = Vec::new();
    while r.at < used {
        let start = r.at;
        let op = (|| {
            Some(match r.u8()? {
                1 => {
                    let (x, y, argb) = (r.f32()?, r.f32()?, r.i32()? as u32);
                    let shadow = r.u8()? != 0;
                    let n = r.i16()?.max(0) as usize;
                    DrawOp::Text {
                        x,
                        y,
                        argb,
                        shadow,
                        text: r.str(n)?,
                    }
                }
                2 => DrawOp::Fill {
                    x1: r.f32()?,
                    y1: r.f32()?,
                    x2: r.f32()?,
                    y2: r.f32()?,
                    argb: r.i32()? as u32,
                },
                3 => {
                    let pipeline = r.i32()?;
                    let mode = MeshMode::from_wire(r.u8()?)?;
                    let n = r.i32()?.max(0) as usize;
                    let mut vertices = Vec::with_capacity(n.min(65536));
                    for _ in 0..n {
                        vertices.push(Vertex {
                            pos: [r.f32()?, r.f32()?, r.f32()?],
                            argb: r.i32()? as u32,
                        });
                    }
                    DrawOp::Mesh {
                        pipeline,
                        mode,
                        vertices,
                    }
                }
                4 => DrawOp::Item {
                    x: r.f32()?,
                    y: r.f32()?,
                    item: r.i32()?,
                    count: r.i32()?,
                },
                5 => DrawOp::Gradient {
                    x1: r.f32()?,
                    y1: r.f32()?,
                    x2: r.f32()?,
                    y2: r.f32()?,
                    top_argb: r.i32()? as u32,
                    bottom_argb: r.i32()? as u32,
                },
                // DrawList.sprite: op 6, x/y/w/h floats, argb, short byte length, UTF-8 sprite id.
                6 => {
                    let (x, y, w, h) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
                    let argb = r.i32()? as u32;
                    let n = r.i16()?;
                    if n < 0 {
                        return None;
                    }
                    DrawOp::Sprite {
                        x,
                        y,
                        w,
                        h,
                        argb,
                        sprite: r.str(n as usize)?,
                    }
                }
                // DrawList.texture: op 7, x/y/w/h, u/v/src_w/src_h/tex_w/tex_h floats, argb, short
                // byte length, UTF-8 texture id.
                7 => {
                    let (x, y, w, h) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
                    let (u, v, src_w, src_h, tex_w, tex_h) =
                        (r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?);
                    let argb = r.i32()? as u32;
                    let n = r.i16()?;
                    if n < 0 {
                        return None;
                    }
                    DrawOp::Texture {
                        x,
                        y,
                        w,
                        h,
                        u,
                        v,
                        src_w,
                        src_h,
                        tex_w,
                        tex_h,
                        argb,
                        texture: r.str(n as usize)?,
                    }
                }
                // DrawList.texturedMesh: op 8, mode byte, uv_space byte, short texture byte
                // length, UTF-8 texture id, int vertex count, then (x, y, z, argb, u, v) 24 bytes
                // per vertex.
                8 => {
                    let mode = MeshMode::from_wire(r.u8()?)?;
                    let uv_space = r.u8()?;
                    if uv_space > 2 {
                        return None;
                    }
                    let tex_len = r.i16()?;
                    if tex_len < 0 {
                        return None;
                    }
                    let texture = r.str(tex_len as usize)?;
                    let count = r.i32()?;
                    if count < 0 {
                        return None;
                    }
                    let count = count as usize;
                    // Check the vertices fit `used` before allocating (24 bytes each).
                    if used.saturating_sub(r.at) < count.checked_mul(24)? {
                        return None;
                    }
                    let mut vertices = Vec::with_capacity(count);
                    for _ in 0..count {
                        vertices.push(TexturedVertex {
                            pos: [r.f32()?, r.f32()?, r.f32()?],
                            argb: r.i32()? as u32,
                            uv: [r.f32()?, r.f32()?],
                        });
                    }
                    DrawOp::TexturedMesh {
                        mode,
                        uv_space,
                        texture,
                        vertices,
                    }
                }
                // DrawList.spriteRegion: op 9, x/y/w/h, u/v/src_w/src_h/tex_w/tex_h floats, argb,
                // short byte length, UTF-8 sprite id (47 fixed bytes + the sprite id).
                9 => {
                    let (x, y, w, h) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
                    let (u, v, src_w, src_h, tex_w, tex_h) =
                        (r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?);
                    let argb = r.i32()? as u32;
                    let n = r.i16()?;
                    if n < 0 {
                        return None;
                    }
                    DrawOp::SpriteRegion {
                        x,
                        y,
                        w,
                        h,
                        u,
                        v,
                        src_w,
                        src_h,
                        tex_w,
                        tex_h,
                        argb,
                        sprite: r.str(n as usize)?,
                    }
                }
                // DrawList.textStyled: op 10, see `draw::TEXT_STYLED`: float x, y, int argb,
                // int bg_argb, byte flags, short run_count, then per run byte style_flags,
                // int rgb, int shadow_argb, short text_len and text_len UTF-8 bytes.
                draw::TEXT_STYLED => {
                    let (x, y) = (r.f32()?, r.f32()?);
                    if !x.is_finite() || !y.is_finite() {
                        return None;
                    }
                    let argb = r.i32()?;
                    let bg_argb = r.i32()?;
                    let flags = r.u8()?;
                    if flags & !draw::TEXT_FLAGS != 0 {
                        return None;
                    }
                    let run_count = r.u16()?;
                    if run_count > 32767 {
                        return None;
                    }
                    let run_count = run_count as usize;
                    // Every run is at least 11 bytes: reject a count past the buffer before
                    // allocating.
                    if run_count > used.saturating_sub(r.at) / 11 {
                        return None;
                    }
                    let mut runs = Vec::with_capacity(run_count.min(1024));
                    for _ in 0..run_count {
                        let style_flags = r.u8()?;
                        if style_flags & !draw::ST_FLAGS != 0 {
                            return None;
                        }
                        let rgb = r.i32()?;
                        let shadow_argb = r.i32()?;
                        let n = r.u16()? as usize;
                        if n > used.saturating_sub(r.at) {
                            return None;
                        }
                        runs.push(TextRun {
                            text: r.str(n)?.to_owned(),
                            style_flags,
                            rgb,
                            shadow_argb,
                        });
                    }
                    DrawOp::TextStyled {
                        x,
                        y,
                        argb,
                        bg_argb,
                        flags,
                        runs,
                    }
                }
                _ => return None,
            })
        })();
        match op {
            Some(op) => ops.push(op),
            None => return Err(format!("draw list: bad op at byte {start}")),
        }
    }
    Ok(ops)
}

/// How a world mesh's vertices make shapes (`WorldDrawList` topologies).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldTopology {
    /// Pairs of vertices, each one line segment.
    Lines,
    /// Every pair of adjacent vertices, one continuous strip.
    LineStrip,
    /// Every three vertices, one triangle.
    Triangles,
}
impl WorldTopology {
    fn from_wire(b: u8) -> Option<Self> {
        Some(match b {
            world_draw::LINES => Self::Lines,
            world_draw::LINE_STRIP => Self::LineStrip,
            world_draw::TRIANGLES => Self::Triangles,
            _ => return None,
        })
    }
}

/// One vertex of a world mesh: a view-space position (the camera-relative world point with the
/// camera's view rotation and the mod's pose applied), `0xAARRGGBB` colour and texture coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldVertex {
    pub pos: [f32; 3],
    pub argb: u32,
    pub uv: [f32; 2],
}

/// How a world mesh's UVs are interpreted (`WorldDrawList.java`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldUv<'a> {
    /// Untextured: sample the white texel.
    None,
    /// The vertex u, v are already global UVs of Horizon's shared atlas (`TextureAtlasSprite`).
    Atlas,
    /// The vertex u, v are sprite-local 0..1 coordinates of the named texture id; map them through
    /// the shared atlas sprite rect (or fall back to the white texel).
    Sprite(&'a str),
}

/// One styled run of `WORLD_TEXT_STYLED` text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldTextRun<'a> {
    pub text: &'a str,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub strikethrough: bool,
    pub obfuscated: bool,
    /// Explicit RGB colour (`0xRRGGBB`), None to inherit the op's default RGB.
    pub color: Option<u32>,
    /// Explicit `shadow_color` as packed ARGB, None for the default.
    pub shadow_color: Option<u32>,
}

/// One thing the mods drew in the world this frame (`WorldDrawList`).
#[derive(Clone, Debug, PartialEq)]
pub enum WorldDrawOp<'a> {
    /// One mesh under the recorded pipeline's name (`malilib:...`, `lines`, `debug_line`,
    /// `entity_cutout:<texture>`, ...). Line meshes carry a width in pixels. Quads and strips are
    /// already expanded to triangles by the Java recorders.
    Mesh {
        pipeline: &'a str,
        topology: WorldTopology,
        line_width: f32,
        uv: WorldUv<'a>,
        vertices: Vec<WorldVertex>,
    },
    /// A line of text drawn in the world (`WORLD_TEXT`): `pos` is the view-space anchor (the
    /// transformed top-left of the line, as in vanilla's `Font.drawInBatch`), `unit` is one font
    /// pixel in world blocks (the transformed x-axis basis length), `argb` is `0xAARRGGBB` and
    /// `flags` is a mask of `world_draw::TEXT_*`.
    Text {
        text: &'a str,
        pos: [f32; 3],
        unit: f32,
        argb: u32,
        flags: u8,
    },
    /// Styled text drawn in the world (`WORLD_TEXT_STYLED`): `pos` is the view-space anchor as
    /// in [`Self::Text`], `unit` one font pixel in blocks, `argb` is `0xAARRGGBB` (its low 24
    /// bits the default RGB runs inherit), `bg_argb` the background colour when `flags` has
    /// `TEXT_BACKGROUND`, `flags` a mask of `world_draw::TEXT_*`, and `runs` the styled spans.
    TextStyled {
        pos: [f32; 3],
        unit: f32,
        argb: u32,
        bg_argb: u32,
        flags: u8,
        runs: Vec<WorldTextRun<'a>>,
    },
}

/// The ops of a world draw list buffer (its 4-byte header included). Negative lengths, lengths past
/// the buffer, unknown op/topology/flag bytes, unknown UV spaces and non-UTF-8 strings are errors,
/// never panics.
pub fn world_draw_ops(buf: &[u8]) -> Result<Vec<WorldDrawOp<'_>>, String> {
    let used = used(buf);
    let mut r = Reader {
        b: &buf[..used],
        at: 4,
    };
    let mut ops = Vec::new();
    while r.at < used {
        let start = r.at;
        let op = (|| {
            Some(match r.u8()? {
                // WorldDrawList.WORLD_MESH: short name length, UTF-8 pipeline name, topology byte,
                // float line width, int vertex count, then (x, y, z, argb, u, v) per vertex.
                // WORLD_MESH_UV adds a byte uv_space and a short + bytes texture id before the count.
                op @ (world_draw::WORLD_MESH | world_draw::WORLD_MESH_UV) => {
                    let n = r.i16()?;
                    if n < 0 {
                        return None;
                    }
                    let pipeline = r.str(n as usize)?;
                    let topology = WorldTopology::from_wire(r.u8()?)?;
                    let line_width = r.f32()?;
                    let uv = if op == world_draw::WORLD_MESH_UV {
                        let space = r.u8()?;
                        if space != world_draw::UV_ATLAS && space != world_draw::UV_SPRITE {
                            return None;
                        }
                        let tex_len = r.i16()?;
                        if tex_len < 0 {
                            return None;
                        }
                        let texture = r.str(tex_len as usize)?;
                        if space == world_draw::UV_ATLAS {
                            WorldUv::Atlas
                        } else {
                            WorldUv::Sprite(texture)
                        }
                    } else {
                        WorldUv::None
                    };
                    let count = r.i32()?;
                    if count < 0 {
                        return None;
                    }
                    let count = count as usize;
                    // Check the vertices fit `used` before allocating (24 bytes each).
                    if used.saturating_sub(r.at) < count.checked_mul(24)? {
                        return None;
                    }
                    let mut vertices = Vec::with_capacity(count);
                    for _ in 0..count {
                        vertices.push(WorldVertex {
                            pos: [r.f32()?, r.f32()?, r.f32()?],
                            argb: r.i32()? as u32,
                            uv: [r.f32()?, r.f32()?],
                        });
                    }
                    WorldDrawOp::Mesh {
                        pipeline,
                        topology,
                        line_width,
                        uv,
                        vertices,
                    }
                }
                // WorldDrawList.WORLD_TEXT: float x, y, z, float unit, int argb, byte flags,
                // short text_len, text_len bytes UTF-8 text.
                world_draw::WORLD_TEXT => {
                    let pos = [r.f32()?, r.f32()?, r.f32()?];
                    let unit = r.f32()?;
                    let argb = r.i32()? as u32;
                    let flags = r.u8()?;
                    if flags & !world_draw::TEXT_FLAGS != 0 {
                        return None;
                    }
                    let n = r.i16()?;
                    if n < 0 {
                        return None;
                    }
                    let n = n as usize;
                    if used.saturating_sub(r.at) < n {
                        return None;
                    }
                    let text = r.str(n)?;
                    WorldDrawOp::Text {
                        text,
                        pos,
                        unit,
                        argb,
                        flags,
                    }
                }
                // WorldDrawList.WORLD_TEXT_STYLED: float x, y, z, float unit, int argb,
                // int bg_argb, byte flags, short run_count, then per run: byte style_flags,
                // int rgb, int shadow_argb, short text_len, text_len bytes UTF-8 text.
                world_draw::WORLD_TEXT_STYLED => {
                    let pos = [r.f32()?, r.f32()?, r.f32()?];
                    let unit = r.f32()?;
                    let argb = r.i32()? as u32;
                    let bg_argb = r.i32()? as u32;
                    let flags = r.u8()?;
                    if flags & !world_draw::TEXT_FLAGS != 0 {
                        return None;
                    }
                    let run_count = r.i16()?;
                    if run_count < 0 {
                        return None;
                    }
                    let run_count = run_count as usize;
                    // Every run is at least 11 bytes: reject a count past the buffer before
                    // allocating.
                    if run_count > used.saturating_sub(r.at) / 11 {
                        return None;
                    }
                    let mut runs = Vec::with_capacity(run_count);
                    for _ in 0..run_count {
                        let style = r.u8()?;
                        if style & !world_draw::ST_FLAGS != 0 {
                            return None;
                        }
                        let rgb = r.i32()? as u32;
                        let shadow_argb = r.i32()? as u32;
                        let n = r.i16()?;
                        if n < 0 {
                            return None;
                        }
                        let n = n as usize;
                        if used.saturating_sub(r.at) < n {
                            return None;
                        }
                        runs.push(WorldTextRun {
                            text: r.str(n)?,
                            bold: style & world_draw::ST_BOLD != 0,
                            italic: style & world_draw::ST_ITALIC != 0,
                            underlined: style & world_draw::ST_UNDERLINED != 0,
                            strikethrough: style & world_draw::ST_STRIKETHROUGH != 0,
                            obfuscated: style & world_draw::ST_OBFUSCATED != 0,
                            color: (style & world_draw::ST_COLOR != 0).then_some(rgb & 0x00FF_FFFF),
                            shadow_color: (style & world_draw::ST_SHADOW_COLOR != 0)
                                .then_some(shadow_argb),
                        });
                    }
                    WorldDrawOp::TextStyled {
                        pos,
                        unit,
                        argb,
                        bg_argb,
                        flags,
                        runs,
                    }
                }
                _ => return None,
            })
        })();
        match op {
            Some(op) => ops.push(op),
            None => return Err(format!("world draw list: bad op at byte {start}")),
        }
    }
    Ok(ops)
}

/// What a mod asked Horizon to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutboxOp {
    /// A `ServerboundContainerClickPacket` the facade predicted: Horizon predicts it again on its own
    /// menu and sends it with the real state id and hashed stacks.
    ContainerClick {
        container: i32,
        state_id: i32,
        slot: i16,
        button: i8,
        /// `ClickType.ordinal()`: PICKUP, QUICK_MOVE, SWAP, CLONE, THROW, QUICK_CRAFT, PICKUP_ALL.
        click_type: u8,
    },
    /// 0: the action bar (`Gui.setOverlayMessage`), 1: a chat line.
    Message { kind: u8, text: String },
    /// 4: a `ServerboundCustomPayloadPacket` (`Outbox.java`): the plugin channel id and its data
    /// bytes, which Horizon sends as a play custom payload when it is joined (data at most
    /// `ServerboundCustomPayloadPacket.MAX_PAYLOAD_SIZE`, else it is dropped).
    CustomPayload { channel: String, data: Vec<u8> },
    /// 5: a `ServerboundSelectTradePacket` (`Outbox.java`: `[5, i32 item]`), the selected
    /// villager trade index.
    SelectTrade { item: i32 },
    /// 6: a `ServerboundPlaceRecipePacket` (`Outbox.java`: `[6, i32 container, i32 recipe, u8
    /// use_max]`, `use_max` 0 or 1), placing a recipe in a crafting menu.
    PlaceRecipe {
        container: i32,
        recipe: i32,
        use_max: bool,
    },
    /// 7: a `ServerboundRecipeBookChangeSettingsPacket` (`Outbox.java`: `[7, i32 book_type
    /// (0..=3), u8 open, u8 filtering]`, the flags 0 or 1), the active book's open and
    /// filtering flags for `RecipeBookType` ordinal 0 crafting, 1 furnace, 2 blast furnace,
    /// 3 smoker.
    RecipeBookChangeSettings {
        book_type: i32,
        open: bool,
        filtering: bool,
    },
    /// 8: a `ServerboundRecipeBookSeenRecipePacket` (`Outbox.java`: `[8, i32 recipe]`), the
    /// recipe display id the player has looked at.
    RecipeBookSeenRecipe { recipe: i32 },
    /// A packet class Horizon cannot send yet.
    Unsupported(String),
}

/// The header's used byte count, clamped to the buffer.
pub fn used(buf: &[u8]) -> usize {
    let n = buf
        .get(..4)
        .map_or(0, |h| i32::from_le_bytes([h[0], h[1], h[2], h[3]]));
    (n.max(4) as usize).min(buf.len())
}

/// The ops of an outbox buffer (its 4-byte header included).
pub fn outbox_ops(buf: &[u8]) -> Result<Vec<OutboxOp>, String> {
    let used = used(buf);
    let mut r = Reader {
        b: &buf[..used],
        at: 4,
    };
    let mut ops = Vec::new();
    while r.at < used {
        let start = r.at;
        let op = (|| {
            Some(match r.u8()? {
                1 => OutboxOp::ContainerClick {
                    container: r.i32()?,
                    state_id: r.i32()?,
                    slot: r.i16()?,
                    button: r.u8()? as i8,
                    click_type: r.u8()?,
                },
                2 => {
                    let kind = r.u8()?;
                    let n = r.i16()?.max(0) as usize;
                    OutboxOp::Message {
                        kind,
                        text: r.str(n)?.to_owned(),
                    }
                }
                3 => {
                    let n = r.i16()?.max(0) as usize;
                    OutboxOp::Unsupported(r.str(n)?.to_owned())
                }
                // Outbox.CUSTOM_PAYLOAD: short channel length, UTF-8 channel bytes, int data
                // length, data bytes. Both lengths are checked: negative ones and lengths past
                // the buffer are a bad op, never a panic or a read past `used`.
                4 => {
                    let n = r.i16()?;
                    if n < 0 {
                        return None;
                    }
                    let channel = r.str(n as usize)?.to_owned();
                    let m = r.i32()?;
                    if m < 0 {
                        return None;
                    }
                    OutboxOp::CustomPayload {
                        channel,
                        data: r.take(m as usize)?.to_vec(),
                    }
                }
                // Outbox.SELECT_TRADE: op 5, int item (trade index).
                5 => OutboxOp::SelectTrade { item: r.i32()? },
                // Outbox.PLACE_RECIPE: op 6, int container, int recipe, byte use_max (0 or 1).
                6 => {
                    let container = r.i32()?;
                    let recipe = r.i32()?;
                    let use_max = r.u8()?;
                    if use_max > 1 {
                        return None;
                    }
                    OutboxOp::PlaceRecipe {
                        container,
                        recipe,
                        use_max: use_max == 1,
                    }
                }
                // Outbox.RECIPE_BOOK_CHANGE_SETTINGS: op 7, int book_type (0..=3), byte open,
                // byte filtering (each 0 or 1).
                7 => {
                    let book_type = r.i32()?;
                    if !(0..=3).contains(&book_type) {
                        return None;
                    }
                    let open = r.u8()?;
                    if open > 1 {
                        return None;
                    }
                    let filtering = r.u8()?;
                    if filtering > 1 {
                        return None;
                    }
                    OutboxOp::RecipeBookChangeSettings {
                        book_type,
                        open: open == 1,
                        filtering: filtering == 1,
                    }
                }
                // Outbox.RECIPE_BOOK_SEEN_RECIPE: op 8, int recipe (the display id).
                8 => OutboxOp::RecipeBookSeenRecipe { recipe: r.i32()? },
                _ => return None,
            })
        })();
        match op {
            Some(op) => ops.push(op),
            None => return Err(format!("outbox: bad op at byte {start}")),
        }
    }
    Ok(ops)
}

/// Whether a screen op's container id is in range (0..=255).
fn screen_container_ok(id: i32) -> bool {
    (0..=screen::MAX_CONTAINER_ID).contains(&id)
}

fn put_screen_item(buf: &mut Vec<u8>, stack: &WorldItemStack) -> Option<()> {
    put_item(buf, stack)
}

fn put_screen_optional_item(buf: &mut Vec<u8>, stack: &Option<WorldItemStack>) -> Option<()> {
    match stack {
        Some(stack) => {
            buf.push(1);
            put_screen_item(buf, stack)?;
        }
        None => buf.push(0),
    }
    Some(())
}

/// Encodes screen item ops for `Bridge.setScreenItems` (layout in [`screen`]). None when an op
/// is out of range (container id, state id, slot, data id), a `Content` carries more than
/// [`screen::MAX_SLOTS`] slots, or an item record is malformed (empty item, zero count, negative
/// damage, NBT over `world::MAX_ITEM_NBT` or a string too long for `u16`).
pub fn encode_screen_ops(ops: &[ScreenOp]) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    for op in ops {
        match op {
            ScreenOp::Content {
                container_id,
                state_id,
                slots,
                carried,
            } => {
                if !screen_container_ok(*container_id)
                    || *state_id < 0
                    || slots.len() > screen::MAX_SLOTS
                {
                    return None;
                }
                buf.push(screen::CONTENT);
                put_i32(&mut buf, *container_id);
                put_i32(&mut buf, *state_id);
                put_u16(&mut buf, u16::try_from(slots.len()).ok()?);
                for slot in slots {
                    put_screen_optional_item(&mut buf, slot)?;
                }
                put_screen_optional_item(&mut buf, carried)?;
            }
            ScreenOp::Slot {
                container_id,
                state_id,
                slot,
                stack,
            } => {
                if !screen_container_ok(*container_id)
                    || *state_id < 0
                    || *slot < 0
                    || *slot as usize >= screen::MAX_SLOTS
                {
                    return None;
                }
                buf.push(screen::SLOT);
                put_i32(&mut buf, *container_id);
                put_i32(&mut buf, *state_id);
                put_i32(&mut buf, *slot);
                put_screen_optional_item(&mut buf, stack)?;
            }
            ScreenOp::Cursor { stack } => {
                buf.push(screen::CURSOR);
                put_screen_optional_item(&mut buf, stack)?;
            }
            ScreenOp::Inventory { slot, stack } => {
                if !(0..=screen::MAX_INVENTORY_SLOT).contains(slot) {
                    return None;
                }
                buf.push(screen::INVENTORY);
                put_i32(&mut buf, *slot);
                put_screen_optional_item(&mut buf, stack)?;
            }
            ScreenOp::Data {
                container_id,
                data_id,
                value,
            } => {
                if !screen_container_ok(*container_id) || *data_id < 0 {
                    return None;
                }
                buf.push(screen::DATA);
                put_i32(&mut buf, *container_id);
                put_i32(&mut buf, *data_id);
                put_i32(&mut buf, *value);
            }
        }
    }
    Some(buf)
}

fn read_screen_item(r: &mut BlobReader, what: &str) -> Result<WorldItemStack, String> {
    let item = r.string(what)?;
    if item.is_empty() {
        return Err(format!("{what}: item id is empty"));
    }
    let count = r.u32(what)?;
    if count == 0 {
        return Err(format!("{what}: item count is zero"));
    }
    let components = r.i32(what)?;
    let damage = r.i32(what)?;
    if damage < 0 {
        return Err(format!("{what}: item damage {damage} is negative"));
    }
    let max_damage = r.i32(what)?;
    if max_damage < 0 {
        return Err(format!("{what}: item max damage {max_damage} is negative"));
    }
    let nbt_len = r.u16(what)? as usize;
    if nbt_len > world::MAX_ITEM_NBT {
        return Err(format!(
            "{what}: item nbt length {nbt_len} exceeds {}",
            world::MAX_ITEM_NBT
        ));
    }
    let nbt = if nbt_len == 0 {
        None
    } else {
        Some(r.take(nbt_len, what)?.to_vec())
    };
    Ok(WorldItemStack {
        item,
        count,
        components,
        damage,
        max_damage,
        nbt,
    })
}

fn read_screen_optional_item(
    r: &mut BlobReader,
    what: &str,
) -> Result<Option<WorldItemStack>, String> {
    match r.u8(what)? {
        0 => Ok(None),
        1 => Ok(Some(read_screen_item(r, what)?)),
        other => Err(format!("{what}: present flag {other} is not 0 or 1")),
    }
}

/// Decodes screen item ops from [`encode_screen_ops`], validating every field, slot, count,
/// present flag and item record and rejecting unknown ops, truncation and trailing bytes.
pub fn decode_screen_ops(buf: &[u8]) -> Result<Vec<ScreenOp>, String> {
    const WHAT: &str = "screen items";
    let mut r = BlobReader::new(buf);
    let mut ops = Vec::new();
    while r.remaining() > 0 {
        let op = r.u8(WHAT)?;
        match op {
            screen::CONTENT => {
                let container_id = r.i32(WHAT)?;
                if !screen_container_ok(container_id) {
                    return Err(format!(
                        "{WHAT}: container id {container_id} is out of range"
                    ));
                }
                let state_id = r.i32(WHAT)?;
                if state_id < 0 {
                    return Err(format!("{WHAT}: state id {state_id} is negative"));
                }
                let count = r.u16(WHAT)? as usize;
                if count > screen::MAX_SLOTS {
                    return Err(format!(
                        "{WHAT}: slot count {count} exceeds {}",
                        screen::MAX_SLOTS
                    ));
                }
                if count > r.remaining() {
                    return Err(format!("{WHAT}: slot count {count} exceeds the buffer"));
                }
                let mut slots = Vec::with_capacity(count);
                for _ in 0..count {
                    slots.push(read_screen_optional_item(&mut r, WHAT)?);
                }
                let carried = read_screen_optional_item(&mut r, WHAT)?;
                ops.push(ScreenOp::Content {
                    container_id,
                    state_id,
                    slots,
                    carried,
                });
            }
            screen::SLOT => {
                let container_id = r.i32(WHAT)?;
                if !screen_container_ok(container_id) {
                    return Err(format!(
                        "{WHAT}: container id {container_id} is out of range"
                    ));
                }
                let state_id = r.i32(WHAT)?;
                if state_id < 0 {
                    return Err(format!("{WHAT}: state id {state_id} is negative"));
                }
                let slot = r.i32(WHAT)?;
                if slot < 0 || slot as usize >= screen::MAX_SLOTS {
                    return Err(format!("{WHAT}: slot {slot} is out of range"));
                }
                let stack = read_screen_optional_item(&mut r, WHAT)?;
                ops.push(ScreenOp::Slot {
                    container_id,
                    state_id,
                    slot,
                    stack,
                });
            }
            screen::CURSOR => {
                let stack = read_screen_optional_item(&mut r, WHAT)?;
                ops.push(ScreenOp::Cursor { stack });
            }
            screen::INVENTORY => {
                let slot = r.i32(WHAT)?;
                if !(0..=screen::MAX_INVENTORY_SLOT).contains(&slot) {
                    return Err(format!("{WHAT}: inventory slot {slot} is out of range"));
                }
                let stack = read_screen_optional_item(&mut r, WHAT)?;
                ops.push(ScreenOp::Inventory { slot, stack });
            }
            screen::DATA => {
                let container_id = r.i32(WHAT)?;
                if !screen_container_ok(container_id) {
                    return Err(format!(
                        "{WHAT}: container id {container_id} is out of range"
                    ));
                }
                let data_id = r.i32(WHAT)?;
                if data_id < 0 {
                    return Err(format!("{WHAT}: data id {data_id} is negative"));
                }
                let value = r.i32(WHAT)?;
                ops.push(ScreenOp::Data {
                    container_id,
                    data_id,
                    value,
                });
            }
            other => return Err(format!("{WHAT}: unknown op {other}")),
        }
    }
    Ok(ops)
}

/// A crafting recipe sent to the facade (`Bridge.setRecipes`, [`encode_recipes`]), recipe wire v2.
///
/// Wire record: `i32 id, u8 kind (0 shaped, 1 shapeless, 2 furnace), u8 width (<=9), u8 height
/// (<=9), i32 category (0..=12, index into RecipeBookCategories.allCategories(): 0
/// crafting_building_blocks, 1 crafting_redstone, 2 crafting_equipment, 3 crafting_misc, 4
/// furnace_blocks, 5 furnace_food, 6 furnace_misc, 7 blast_furnace_blocks, 8 blast_furnace_misc,
/// 9 smoker_food, 10 stonecutter, 11 smithing, 12 campfire), i32 group (>=0, 0 none), u16
/// cell_count (<=81; shaped must equal width*height with width and height > 0; shapeless and
/// furnace need at least one cell), cell_count cells, str result (nonempty), u32 result_count
/// (>=1), u16 requirement_count (<=81), requirement_count requirements`. A cell is
/// `u16 option_count (0..=256; 0 = empty cell), option_count x str item_id (nonempty)`; a
/// requirement is `u16 option_count (1..=256), option_count x str item_id (nonempty)`. `str` is
/// a u16 byte length plus UTF-8 bytes. The blob starts with `i32 count`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaRecipe {
    /// Unique display id.
    pub id: i32,
    /// 0 shaped, 1 shapeless, 2 furnace.
    pub kind: u8,
    /// Shaped grid width (1..=9), else 0..=9.
    pub width: u8,
    /// Shaped grid height (1..=9), else 0..=9.
    pub height: u8,
    /// Index into `RecipeBookCategories.allCategories()` (0..=12).
    pub category: i32,
    /// Recipe group (>= 0; 0 = none).
    pub group: i32,
    /// Ingredient cells; each lists alternative item ids (0..=256; empty = empty cell).
    pub cells: Vec<Vec<String>>,
    /// Result item id (nonempty).
    pub result: String,
    /// Result count (at least 1).
    pub result_count: u32,
    /// Craftable-filter requirements; each lists 1..=256 alternative item ids.
    pub requirements: Vec<Vec<String>>,
}

/// Most alternative item ids one cell or requirement option list may carry.
pub const MAX_RECIPE_OPTIONS: usize = 256;
/// Most cells or requirements one recipe may carry (vanilla's largest grid is 9x9).
pub const MAX_RECIPE_SLOTS: usize = 81;

fn put_str_checked(buf: &mut Vec<u8>, s: &str, what: &str) {
    if put_str(buf, s).is_none() {
        panic!("{what} is longer than 65535 bytes");
    }
}

fn validate_recipe(recipe: &JavaRecipe) {
    assert!(
        recipe.kind <= 2,
        "recipe {} has invalid kind {}",
        recipe.id,
        recipe.kind
    );
    assert!(
        recipe.width <= 9 && recipe.height <= 9,
        "recipe {} grid {}x{} exceeds 9x9",
        recipe.id,
        recipe.width,
        recipe.height
    );
    assert!(
        (0..=12).contains(&recipe.category),
        "recipe {} category {} is outside 0..=12",
        recipe.id,
        recipe.category
    );
    assert!(
        recipe.group >= 0,
        "recipe {} group {} is negative",
        recipe.id,
        recipe.group
    );
    assert!(
        recipe.cells.len() <= MAX_RECIPE_SLOTS,
        "recipe {} has {} cells, above {}",
        recipe.id,
        recipe.cells.len(),
        MAX_RECIPE_SLOTS
    );
    if recipe.kind == 0 {
        assert!(
            recipe.width > 0 && recipe.height > 0,
            "shaped recipe {} has an empty grid",
            recipe.id
        );
        assert_eq!(
            recipe.cells.len(),
            recipe.width as usize * recipe.height as usize,
            "shaped recipe {} cells do not fill its {}x{} grid",
            recipe.id,
            recipe.width,
            recipe.height
        );
    } else {
        assert!(
            !recipe.cells.is_empty(),
            "shapeless/furnace recipe {} has no cells",
            recipe.id
        );
    }
    for cell in &recipe.cells {
        assert!(
            cell.len() <= MAX_RECIPE_OPTIONS,
            "recipe {} cell has {} options, above {}",
            recipe.id,
            cell.len(),
            MAX_RECIPE_OPTIONS
        );
        for item in cell {
            assert!(
                !item.is_empty(),
                "recipe {} cell option item is empty",
                recipe.id
            );
        }
    }
    assert!(
        !recipe.result.is_empty(),
        "recipe {} result item is empty",
        recipe.id
    );
    assert!(
        recipe.result_count >= 1,
        "recipe {} result count is zero",
        recipe.id
    );
    assert!(
        recipe.requirements.len() <= MAX_RECIPE_SLOTS,
        "recipe {} has {} requirements, above {}",
        recipe.id,
        recipe.requirements.len(),
        MAX_RECIPE_SLOTS
    );
    for requirement in &recipe.requirements {
        assert!(
            !requirement.is_empty() && requirement.len() <= MAX_RECIPE_OPTIONS,
            "recipe {} requirement has {} options, outside 1..={}",
            recipe.id,
            requirement.len(),
            MAX_RECIPE_OPTIONS
        );
        for item in requirement {
            assert!(
                !item.is_empty(),
                "recipe {} requirement option item is empty",
                recipe.id
            );
        }
    }
}

fn put_recipe_options(buf: &mut Vec<u8>, options: &[String], what: &str) {
    put_u16(
        buf,
        u16::try_from(options.len()).expect("too many recipe options"),
    );
    for item in options {
        put_str_checked(buf, item, what);
    }
}

/// Writes one recipe record's body after its id: `kind, width, height, category, group, cells,
/// result, result_count, requirements`.
fn put_recipe_body(buf: &mut Vec<u8>, recipe: &JavaRecipe) {
    buf.push(recipe.kind);
    buf.push(recipe.width);
    buf.push(recipe.height);
    put_i32(buf, recipe.category);
    put_i32(buf, recipe.group);
    put_u16(
        buf,
        u16::try_from(recipe.cells.len()).expect("too many recipe cells"),
    );
    for cell in &recipe.cells {
        put_recipe_options(buf, cell, "recipe cell option");
    }
    put_str_checked(buf, &recipe.result, "recipe result");
    put_u32(buf, recipe.result_count);
    put_u16(
        buf,
        u16::try_from(recipe.requirements.len()).expect("too many recipe requirements"),
    );
    for requirement in &recipe.requirements {
        put_recipe_options(buf, requirement, "recipe requirement option");
    }
}

/// Encodes recipes for `Bridge.setRecipes` (layout on [`JavaRecipe`]). Panics on a recipe that
/// violates the layout's bounds; [`decode_recipes`] validates the same rules.
pub fn encode_recipes(recipes: &[JavaRecipe]) -> Vec<u8> {
    let count = i32::try_from(recipes.len()).expect("too many recipes");
    let mut buf = Vec::new();
    put_i32(&mut buf, count);
    for recipe in recipes {
        validate_recipe(recipe);
        put_i32(&mut buf, recipe.id);
        put_recipe_body(&mut buf, recipe);
    }
    buf
}

fn read_recipe_options(
    r: &mut BlobReader,
    what: &str,
    allow_empty: bool,
    label: &str,
) -> Result<Vec<String>, String> {
    let count = r.u16(what)? as usize;
    if count > MAX_RECIPE_OPTIONS {
        return Err(format!(
            "{what}: {label} has {count} options, above {MAX_RECIPE_OPTIONS}"
        ));
    }
    if !allow_empty && count == 0 {
        return Err(format!("{what}: {label} has no options"));
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let item = r.string(what)?;
        if item.is_empty() {
            return Err(format!("{what}: {label} option item is empty"));
        }
        out.push(item);
    }
    Ok(out)
}

/// Reads one recipe record's body after its id (`kind, width, height, category, group, cells,
/// result, result_count, requirements`), validating the bounds [`encode_recipes`] enforces.
fn read_recipe_body(r: &mut BlobReader, what: &str, id: i32) -> Result<JavaRecipe, String> {
    let kind = r.u8(what)?;
    if kind > 2 {
        return Err(format!("{what}: recipe {id} has invalid kind {kind}"));
    }
    let width = r.u8(what)?;
    let height = r.u8(what)?;
    if width > 9 || height > 9 {
        return Err(format!(
            "{what}: recipe {id} grid {width}x{height} exceeds 9x9"
        ));
    }
    let category = r.i32(what)?;
    if !(0..=12).contains(&category) {
        return Err(format!(
            "{what}: recipe {id} category {category} is outside 0..=12"
        ));
    }
    let group = r.i32(what)?;
    if group < 0 {
        return Err(format!("{what}: recipe {id} group {group} is negative"));
    }
    let cell_count = r.u16(what)? as usize;
    if cell_count > MAX_RECIPE_SLOTS {
        return Err(format!(
            "{what}: recipe {id} has {cell_count} cells, above {MAX_RECIPE_SLOTS}"
        ));
    }
    if kind == 0 {
        if width == 0 || height == 0 {
            return Err(format!("{what}: shaped recipe {id} has an empty grid"));
        }
        if cell_count != width as usize * height as usize {
            return Err(format!(
                "{what}: shaped recipe {id} has {cell_count} cells but a {width}x{height} grid"
            ));
        }
    } else if cell_count == 0 {
        return Err(format!(
            "{what}: shapeless/furnace recipe {id} has no cells"
        ));
    }
    let mut cells = Vec::with_capacity(cell_count);
    for i in 0..cell_count {
        cells.push(read_recipe_options(
            r,
            what,
            true,
            &format!("recipe {id} cell {i}"),
        )?);
    }
    let result = r.string(what)?;
    if result.is_empty() {
        return Err(format!("{what}: recipe {id} result item is empty"));
    }
    let result_count = r.u32(what)?;
    if result_count == 0 {
        return Err(format!("{what}: recipe {id} result count is zero"));
    }
    let requirement_count = r.u16(what)? as usize;
    if requirement_count > MAX_RECIPE_SLOTS {
        return Err(format!(
            "{what}: recipe {id} has {requirement_count} requirements, above {MAX_RECIPE_SLOTS}"
        ));
    }
    let mut requirements = Vec::with_capacity(requirement_count);
    for i in 0..requirement_count {
        requirements.push(read_recipe_options(
            r,
            what,
            false,
            &format!("recipe {id} requirement {i}"),
        )?);
    }
    Ok(JavaRecipe {
        id,
        kind,
        width,
        height,
        category,
        group,
        cells,
        result,
        result_count,
        requirements,
    })
}

/// Reads one recipe record (`id, kind, width, height, category, group, cells, result,
/// result_count, requirements`), validating the bounds [`encode_recipes`] enforces. `what`
/// names the blob in errors.
fn read_recipe(r: &mut BlobReader, what: &str) -> Result<JavaRecipe, String> {
    let id = r.i32(what)?;
    read_recipe_body(r, what, id)
}

/// Decodes recipes from [`encode_recipes`], validating every field and rejecting trailing bytes.
pub fn decode_recipes(buf: &[u8]) -> Result<Vec<JavaRecipe>, String> {
    const WHAT: &str = "recipes";
    let mut r = BlobReader::new(buf);
    let count = r.i32(WHAT)?;
    if count < 0 {
        return Err(format!("recipes: negative count {count}"));
    }
    let count = count as usize;
    if count > r.remaining() / 16 {
        return Err(format!("recipes: count {count} exceeds the buffer"));
    }
    let mut recipes = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        recipes.push(read_recipe(&mut r, WHAT)?);
    }
    r.finish(WHAT)?;
    Ok(recipes)
}

/// Whether `recipe` satisfies [`JavaRecipe`]'s layout bounds (what [`validate_recipe`]
/// asserts), with strings that fit a u16 byte length.
fn recipe_in_bounds(recipe: &JavaRecipe) -> bool {
    let options_ok = |options: &[String], allow_empty: bool| {
        (allow_empty || !options.is_empty())
            && options.len() <= MAX_RECIPE_OPTIONS
            && options
                .iter()
                .all(|s| !s.is_empty() && s.len() <= u16::MAX as usize)
    };
    recipe.kind <= 2
        && recipe.width <= 9
        && recipe.height <= 9
        && (0..=12).contains(&recipe.category)
        && recipe.group >= 0
        && recipe.cells.len() <= MAX_RECIPE_SLOTS
        && (recipe.kind != 0
            || (recipe.width > 0
                && recipe.height > 0
                && recipe.cells.len() == recipe.width as usize * recipe.height as usize))
        && (recipe.kind == 0 || !recipe.cells.is_empty())
        && recipe.cells.iter().all(|cell| options_ok(cell, true))
        && !recipe.result.is_empty()
        && recipe.result.len() <= u16::MAX as usize
        && recipe.result_count >= 1
        && recipe.requirements.len() <= MAX_RECIPE_SLOTS
        && recipe.requirements.iter().all(|req| options_ok(req, false))
}

/// Writes one recipe record in [`encode_recipes`]' layout (without the outer count), or None
/// when `recipe` violates the layout bounds.
fn put_recipe(buf: &mut Vec<u8>, recipe: &JavaRecipe) -> Option<()> {
    if !recipe_in_bounds(recipe) {
        return None;
    }
    put_i32(buf, recipe.id);
    buf.push(recipe.kind);
    buf.push(recipe.width);
    buf.push(recipe.height);
    put_i32(buf, recipe.category);
    put_i32(buf, recipe.group);
    put_u16(buf, recipe.cells.len() as u16);
    for cell in &recipe.cells {
        put_u16(buf, cell.len() as u16);
        for item in cell {
            put_str(buf, item)?;
        }
    }
    put_str(buf, &recipe.result)?;
    put_u32(buf, recipe.result_count);
    put_u16(buf, recipe.requirements.len() as u16);
    for requirement in &recipe.requirements {
        put_u16(buf, requirement.len() as u16);
        for item in requirement {
            put_str(buf, item)?;
        }
    }
    Some(())
}

/// Encodes a ghost recipe for `Bridge.setGhostRecipe`: `i32 container, i32 id` followed by one
/// recipe record body after its id in [`encode_recipes`]' layout (no outer count). None when
/// the recipe violates the layout bounds (the checks [`encode_recipes`] asserts).
pub fn encode_ghost_recipe(container: i32, recipe: &JavaRecipe) -> Option<Vec<u8>> {
    let mut buf = Vec::with_capacity(64);
    put_i32(&mut buf, container);
    put_recipe(&mut buf, recipe)?;
    Some(buf)
}

/// Decodes a ghost recipe from [`encode_ghost_recipe`], validating every field and rejecting
/// trailing bytes.
pub fn decode_ghost_recipe(buf: &[u8]) -> Result<(i32, JavaRecipe), String> {
    const WHAT: &str = "ghost recipe";
    let mut r = BlobReader::new(buf);
    let container = r.i32(WHAT)?;
    let id = r.i32(WHAT)?;
    let recipe = read_recipe_body(&mut r, WHAT, id)?;
    r.finish(WHAT)?;
    Ok((container, recipe))
}

/// Encodes the four recipe books' `(open, filtering)` flags for
/// `Bridge.setRecipeBookSettings`: eight bytes, `open` then `filtering` (0 or 1) for each
/// `RecipeBookType` in order crafting, furnace, blast furnace and smoker.
pub fn encode_recipe_book_settings(books: &[(bool, bool); 4]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(8);
    for &(open, filtering) in books {
        buf.push(u8::from(open));
        buf.push(u8::from(filtering));
    }
    buf
}

/// Decodes the recipe-book settings bytes from [`encode_recipe_book_settings`]: exactly eight
/// bytes, each 0 or 1.
pub fn decode_recipe_book_settings(buf: &[u8]) -> Result<[(bool, bool); 4], String> {
    const WHAT: &str = "recipe book settings";
    if buf.len() != 8 {
        return Err(format!("{WHAT}: expected 8 bytes, got {}", buf.len()));
    }
    let flag = |i: usize| -> Result<bool, String> {
        match buf[i] {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(format!("{WHAT}: byte {i} flag {other} is not 0 or 1")),
        }
    };
    Ok([
        (flag(0)?, flag(1)?),
        (flag(2)?, flag(3)?),
        (flag(4)?, flag(5)?),
        (flag(6)?, flag(7)?),
    ])
}

/// Most player-list entries one `Bridge.setPlayerList` payload may carry.
pub const MAX_PLAYER_LIST: usize = 1024;
/// Longest player name in bytes the player-list wire format carries.
pub const MAX_PLAYER_NAME: usize = 256;

/// One player-list entry sent to the facade (`Bridge.setPlayerList`, [`encode_player_list`]).
///
/// Wire layout: `i32 count` (0..=1024), then per entry `u64 uuid_hi`, `u64 uuid_lo`,
/// `str name` (1..=256 bytes), `str display_name_json` (at most 65535 bytes), `i32 game_mode`,
/// `i32 latency`, `u8 listed` (0/1), `i32 list_order`, `u8 show_hat` (0/1); `str` is a u16
/// byte length and UTF-8 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaPlayerInfo {
    pub uuid: u128,
    pub name: String,
    pub display_name_json: String,
    pub game_mode: i32,
    pub latency: i32,
    pub listed: bool,
    pub list_order: i32,
    pub show_hat: bool,
}

/// Encodes the player list for `Bridge.setPlayerList` (layout on [`JavaPlayerInfo`]). Panics
/// on a list above [`MAX_PLAYER_LIST`] entries or an entry with an empty or overlong name or
/// an overlong display name; [`decode_player_list`] validates the same rules.
pub fn encode_player_list(entries: &[JavaPlayerInfo]) -> Vec<u8> {
    assert!(
        entries.len() <= MAX_PLAYER_LIST,
        "player list has {} entries, above {MAX_PLAYER_LIST}",
        entries.len()
    );
    let mut buf = Vec::new();
    put_i32(&mut buf, entries.len() as i32);
    for entry in entries {
        assert!(
            !entry.name.is_empty() && entry.name.len() <= MAX_PLAYER_NAME,
            "player list entry name is empty or longer than {MAX_PLAYER_NAME} bytes"
        );
        let (hi, lo) = ((entry.uuid >> 64) as u64, entry.uuid as u64);
        put_u64(&mut buf, hi);
        put_u64(&mut buf, lo);
        put_str_checked(&mut buf, &entry.name, "player list name");
        put_str_checked(
            &mut buf,
            &entry.display_name_json,
            "player list display name",
        );
        put_i32(&mut buf, entry.game_mode);
        put_i32(&mut buf, entry.latency);
        buf.push(u8::from(entry.listed));
        put_i32(&mut buf, entry.list_order);
        buf.push(u8::from(entry.show_hat));
    }
    buf
}

/// Decodes a player list from [`encode_player_list`], validating counts, flags, strings and
/// rejecting trailing bytes.
pub fn decode_player_list(buf: &[u8]) -> Result<Vec<JavaPlayerInfo>, String> {
    const WHAT: &str = "player list";
    let mut r = BlobReader::new(buf);
    let count = r.i32(WHAT)?;
    if !(0..=MAX_PLAYER_LIST as i32).contains(&count) {
        return Err(format!("{WHAT}: count {count} is out of range"));
    }
    let count = count as usize;
    // A player entry is at least 35 bytes: two u64s, a one-byte name with its length, an
    // empty display name, the two i32s, the listed flag, list_order and the hat flag.
    if count > r.remaining() / 35 {
        return Err(format!("{WHAT}: count {count} exceeds the buffer"));
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let hi = r.u64(WHAT)?;
        let lo = r.u64(WHAT)?;
        let uuid = (u128::from(hi) << 64) | u128::from(lo);
        let name = r.string(WHAT)?;
        if name.is_empty() || name.len() > MAX_PLAYER_NAME {
            return Err(format!(
                "{WHAT}: name is empty or longer than {MAX_PLAYER_NAME} bytes"
            ));
        }
        let display_name_json = r.string(WHAT)?;
        let game_mode = r.i32(WHAT)?;
        let latency = r.i32(WHAT)?;
        let listed = match r.u8(WHAT)? {
            0 => false,
            1 => true,
            other => return Err(format!("{WHAT}: listed flag {other} is not 0 or 1")),
        };
        let list_order = r.i32(WHAT)?;
        let show_hat = match r.u8(WHAT)? {
            0 => false,
            1 => true,
            other => return Err(format!("{WHAT}: show_hat flag {other} is not 0 or 1")),
        };
        entries.push(JavaPlayerInfo {
            uuid,
            name,
            display_name_json,
            game_mode,
            latency,
            listed,
            list_order,
            show_hat,
        });
    }
    r.finish(WHAT)?;
    Ok(entries)
}

/// One villager trade offer sent to the facade (`Bridge.setMerchantOffers`,
/// [`encode_merchant_offers`]).
///
/// Wire record: `str cost_a_item, i32 cost_a_count, u8 has_cost_b (0/1), [str cost_b_item,
/// i32 cost_b_count], str result_item, i32 result_count, i32 uses, i32 max_uses, u8 reward_exp
/// (0/1), i32 special_price_diff, i32 demand, f32 price_multiplier, i32 xp`; the blob starts
/// with `i32 count`. `str` is a u16 byte length plus UTF-8 bytes; when `cost_b_item` is `None`,
/// `has_cost_b` is 0 and `cost_a_count`/`result_count` (and `cost_b_count` when present) are
/// positive; `max_uses` is nonnegative and `price_multiplier` finite. `cost_b_count` is 0 when
/// `cost_b_item` is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct JavaMerchantOffer {
    pub cost_a_item: String,
    pub cost_a_count: i32,
    pub cost_b_item: Option<String>,
    pub cost_b_count: i32,
    pub result_item: String,
    pub result_count: i32,
    pub uses: i32,
    pub max_uses: i32,
    pub reward_exp: bool,
    pub special_price_diff: i32,
    pub demand: i32,
    pub price_multiplier: f32,
    pub xp: i32,
}

fn validate_merchant_offer(offer: &JavaMerchantOffer) {
    assert!(
        !offer.cost_a_item.is_empty(),
        "merchant offer cost A item is empty"
    );
    assert!(
        offer.cost_a_count > 0,
        "merchant offer cost A count {} is not positive",
        offer.cost_a_count
    );
    if let Some(cost_b) = &offer.cost_b_item {
        assert!(!cost_b.is_empty(), "merchant offer cost B item is empty");
        assert!(
            offer.cost_b_count > 0,
            "merchant offer cost B count {} is not positive",
            offer.cost_b_count
        );
    }
    assert!(
        !offer.result_item.is_empty(),
        "merchant offer result item is empty"
    );
    assert!(
        offer.result_count > 0,
        "merchant offer result count {} is not positive",
        offer.result_count
    );
    assert!(
        offer.max_uses >= 0,
        "merchant offer max uses {} is negative",
        offer.max_uses
    );
    assert!(
        offer.price_multiplier.is_finite(),
        "merchant offer price multiplier is not finite"
    );
}

/// Encodes villager trade offers for `Bridge.setMerchantOffers` (layout on
/// [`JavaMerchantOffer`]). Panics on an offer that violates the layout's bounds;
/// [`decode_merchant_offers`] validates the same rules.
pub fn encode_merchant_offers(offers: &[JavaMerchantOffer]) -> Vec<u8> {
    let count = i32::try_from(offers.len()).expect("too many merchant offers");
    let mut buf = Vec::new();
    put_i32(&mut buf, count);
    for offer in offers {
        validate_merchant_offer(offer);
        put_str_checked(&mut buf, &offer.cost_a_item, "merchant offer cost A item");
        put_i32(&mut buf, offer.cost_a_count);
        match &offer.cost_b_item {
            Some(cost_b) => {
                buf.push(1);
                put_str_checked(&mut buf, cost_b, "merchant offer cost B item");
                put_i32(&mut buf, offer.cost_b_count);
            }
            None => buf.push(0),
        }
        put_str_checked(&mut buf, &offer.result_item, "merchant offer result item");
        put_i32(&mut buf, offer.result_count);
        put_i32(&mut buf, offer.uses);
        put_i32(&mut buf, offer.max_uses);
        buf.push(u8::from(offer.reward_exp));
        put_i32(&mut buf, offer.special_price_diff);
        put_i32(&mut buf, offer.demand);
        put_f32(&mut buf, offer.price_multiplier);
        put_i32(&mut buf, offer.xp);
    }
    buf
}

/// Decodes villager trade offers from [`encode_merchant_offers`], validating every field and
/// rejecting trailing bytes.
pub fn decode_merchant_offers(buf: &[u8]) -> Result<Vec<JavaMerchantOffer>, String> {
    const WHAT: &str = "merchant offers";
    let mut r = BlobReader::new(buf);
    let count = r.i32(WHAT)?;
    if count < 0 {
        return Err(format!("merchant offers: negative count {count}"));
    }
    let count = count as usize;
    if count > r.remaining() / 40 {
        return Err(format!("merchant offers: count {count} exceeds the buffer"));
    }
    let mut offers = Vec::with_capacity(count.min(1024));
    for i in 0..count {
        let cost_a_item = r.string(WHAT)?;
        if cost_a_item.is_empty() {
            return Err(format!("merchant offers: offer {i} cost A item is empty"));
        }
        let cost_a_count = r.i32(WHAT)?;
        if cost_a_count <= 0 {
            return Err(format!(
                "merchant offers: offer {i} cost A count {cost_a_count} is not positive"
            ));
        }
        let has_cost_b = r.u8(WHAT)?;
        let (cost_b_item, cost_b_count) = match has_cost_b {
            0 => (None, 0),
            1 => {
                let item = r.string(WHAT)?;
                if item.is_empty() {
                    return Err(format!("merchant offers: offer {i} cost B item is empty"));
                }
                let count = r.i32(WHAT)?;
                if count <= 0 {
                    return Err(format!(
                        "merchant offers: offer {i} cost B count {count} is not positive"
                    ));
                }
                (Some(item), count)
            }
            other => {
                return Err(format!(
                    "merchant offers: offer {i} has_cost_b flag {other} is not 0 or 1"
                ));
            }
        };
        let result_item = r.string(WHAT)?;
        if result_item.is_empty() {
            return Err(format!("merchant offers: offer {i} result item is empty"));
        }
        let result_count = r.i32(WHAT)?;
        if result_count <= 0 {
            return Err(format!(
                "merchant offers: offer {i} result count {result_count} is not positive"
            ));
        }
        let uses = r.i32(WHAT)?;
        let max_uses = r.i32(WHAT)?;
        if max_uses < 0 {
            return Err(format!(
                "merchant offers: offer {i} max uses {max_uses} is negative"
            ));
        }
        let reward_exp = match r.u8(WHAT)? {
            0 => false,
            1 => true,
            other => {
                return Err(format!(
                    "merchant offers: offer {i} reward_exp flag {other} is not 0 or 1"
                ));
            }
        };
        let special_price_diff = r.i32(WHAT)?;
        let demand = r.i32(WHAT)?;
        let price_multiplier = r.f32(WHAT)?;
        if !price_multiplier.is_finite() {
            return Err(format!(
                "merchant offers: offer {i} price multiplier is not finite"
            ));
        }
        let xp = r.i32(WHAT)?;
        offers.push(JavaMerchantOffer {
            cost_a_item,
            cost_a_count,
            cost_b_item,
            cost_b_count,
            result_item,
            result_count,
            uses,
            max_uses,
            reward_exp,
            special_price_diff,
            demand,
            price_multiplier,
            xp,
        });
    }
    r.finish(WHAT)?;
    Ok(offers)
}

/// Baked block model feed layout (`Bridge.setBlockModels`, [`encode_block_models`]).
///
/// Blob: `i32 FORMAT_VERSION` (3), `i32 state_count` (0..=65535), `i32 model_count`
/// (0..=65535), then the models, then the states.
///
/// Models: per model `u16 quad_count` (at most 4096) and `u8 model_flags` (bit 0 = the model's
/// ambient occlusion, bits 1..7 zero); per quad: `str sprite` (nonempty), `i8 tint_index` (-1 or
/// 0..=127), `i8 cull` (-1 unculled, else a Direction ordinal 0..=5), `i8 facing` (0..=5),
/// `u8 flags` (bit 0 = shade, bit 1 = effective ambient occlusion, bits 2..7 zero),
/// `u8 block_light` (0..=15), `u8 sky_light` (0..=15), `i32 color` (`neoforge_data.color` ARGB,
/// 0 when none), then 4 vertices of `f32 x, y, z, u, v`.
///
/// States: per state `str key` (nonempty, unique), `u8 kind` (0 variant, 1 multipart). Kind 0
/// is one choice; kind 1 is `u16 part_count` (at most 64) followed by that many choices. A
/// choice is `u8 kind`: 0 single with `i32 model_index` (in `0..model_count`), or 1 weighted
/// with `i32 total` (>0), `u16 entry_count` (1..=4096) and `entry_count` `(i32 weight > 0,
/// i32 model_index)` pairs whose weights sum to `total`.
pub mod block_models {
    pub const FORMAT_VERSION: i32 = 3;
    pub const MAX_STATES: usize = 65535;
    pub const MAX_MODELS: usize = 65535;
    pub const MAX_QUADS: usize = 4096;
    pub const MAX_PARTS: usize = 64;
    pub const MAX_WEIGHTED_ENTRIES: usize = 4096;
}

/// One quad of a baked block model in the feed (`Bridge.setBlockModels`,
/// [`encode_block_models`]).
///
/// Wire: `str sprite, i8 tint_index (-1 or 0..=127), i8 cull (-1 unculled, else a Direction
/// ordinal 0..=5), i8 facing (a Direction ordinal 0..=5), u8 flags (bit 0 shade, bit 1
/// effective ambient occlusion, bits 2..7 zero), u8 block_light (0..=15), u8 sky_light
/// (0..=15), i32 color (0 when none, else `neoforge_data.color` ARGB)`, then 4 vertices, each
/// `f32 x, y, z, u, v`. Direction ordinals: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east. All
/// floats are finite; UVs are sprite-local 0..1.
#[derive(Clone, Debug, PartialEq)]
pub struct JavaModelQuad {
    /// Sprite id (`minecraft:block/stone`), nonempty.
    pub sprite: String,
    /// -1 for no tint, else 0..=127.
    pub tint_index: i8,
    /// -1 for unculled, else a Direction ordinal 0..=5.
    pub cull: i8,
    /// The quad's facing direction ordinal 0..=5.
    pub facing: i8,
    pub shade: bool,
    /// Effective ambient occlusion for this quad (`neoforge_data` override or the model's).
    pub ambient_occlusion: bool,
    /// Least block light 0..=15.
    pub block_light: u8,
    /// Least sky light 0..=15.
    pub sky_light: u8,
    /// `neoforge_data.color` ARGB, or 0 when none.
    pub color: i32,
    pub positions: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
}

/// One baked block model of the feed (`Bridge.setBlockModels`, [`encode_block_models`]).
#[derive(Clone, Debug, PartialEq)]
pub struct JavaBakedModel {
    /// The model's ambient occlusion flag (`BakedModel.ambientOcclusion`).
    pub ambient_occlusion: bool,
    pub quads: Vec<JavaModelQuad>,
}

/// One state's model choice in the feed (`Bridge.setBlockModels`,
/// [`encode_block_models`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JavaModelChoice {
    /// Deterministic model, consuming no random draw.
    Single { model: i32 },
    /// Weighted models: `(weight, model)` entries with positive weights summing to `total`.
    Weighted {
        total: i32,
        entries: Vec<(i32, i32)>,
    },
}

/// How a state picks its models: one variant choice, or the list of selected multipart parts
/// (empty when no part applies).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JavaModelChoiceGroup {
    Variant(JavaModelChoice),
    Multipart(Vec<JavaModelChoice>),
}

/// One block state's model choice in the feed (`Bridge.setBlockModels`,
/// [`encode_block_models`]): `str key` (nonempty, unique), `u8 kind` (0 variant, 1 multipart)
/// and the matching [`JavaModelChoice`] (multipart: `u16 part_count` then that many choices).
#[derive(Clone, Debug, PartialEq)]
pub struct JavaStateModel {
    pub key: String,
    pub choice: JavaModelChoiceGroup,
}

/// The baked block models and per-state choices for `Bridge.setBlockModels`
/// ([`encode_block_models`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JavaBlockModels {
    pub models: Vec<JavaBakedModel>,
    pub states: Vec<JavaStateModel>,
}

/// The block model key for a block state: `id` when it has no properties, else
/// `id[key=value,key=value...]` (callers pass properties sorted by key).
pub fn block_model_key(id: &str, properties: &[(String, String)]) -> String {
    if properties.is_empty() {
        return id.to_owned();
    }
    let mut key = String::from(id);
    key.push('[');
    for (i, (k, v)) in properties.iter().enumerate() {
        if i > 0 {
            key.push(',');
        }
        key.push_str(k);
        key.push('=');
        key.push_str(v);
    }
    key.push(']');
    key
}

fn validate_model_quad(quad: &JavaModelQuad) {
    assert!(!quad.sprite.is_empty(), "block model quad sprite is empty");
    assert!(
        quad.tint_index >= -1,
        "block model: tint index {} is below -1",
        quad.tint_index
    );
    assert!(
        (-1..=5).contains(&quad.cull),
        "block model: cull direction {} is not -1 or 0..=5",
        quad.cull
    );
    assert!(
        (0..=5).contains(&quad.facing),
        "block model: facing direction {} is not 0..=5",
        quad.facing
    );
    assert!(
        quad.block_light <= 15,
        "block model: block light {} is above 15",
        quad.block_light
    );
    assert!(
        quad.sky_light <= 15,
        "block model: sky light {} is above 15",
        quad.sky_light
    );
    assert!(
        quad.positions.iter().flatten().all(|v| v.is_finite()),
        "block model: quad position is not finite"
    );
    assert!(
        quad.uv.iter().flatten().all(|v| v.is_finite()),
        "block model: quad uv is not finite"
    );
}

fn validate_model_choice(key: &str, choice: &JavaModelChoice, model_count: usize) {
    let check_model = |model: i32| {
        assert!(
            model >= 0 && (model as usize) < model_count,
            "block model state {key}: model index {model} is outside 0..{model_count}"
        );
    };
    match choice {
        JavaModelChoice::Single { model } => check_model(*model),
        JavaModelChoice::Weighted { total, entries } => {
            assert!(
                *total > 0,
                "block model state {key}: weighted choice total {total} is not positive"
            );
            assert!(
                !entries.is_empty() && entries.len() <= block_models::MAX_WEIGHTED_ENTRIES,
                "block model state {key}: weighted choice entry count {} is outside 1..={}",
                entries.len(),
                block_models::MAX_WEIGHTED_ENTRIES
            );
            let mut sum: i32 = 0;
            for &(weight, model) in entries {
                assert!(
                    weight > 0,
                    "block model state {key}: weighted choice weight {weight} is not positive"
                );
                check_model(model);
                sum = sum
                    .checked_add(weight)
                    .expect("block model weighted choice weights overflow");
            }
            assert_eq!(
                sum, *total,
                "block model state {key}: weighted choice weights sum to {sum}, not its total {total}"
            );
        }
    }
}

fn put_model_choice(buf: &mut Vec<u8>, key: &str, choice: &JavaModelChoice, model_count: usize) {
    validate_model_choice(key, choice, model_count);
    match choice {
        JavaModelChoice::Single { model } => {
            buf.push(0);
            put_i32(buf, *model);
        }
        JavaModelChoice::Weighted { total, entries } => {
            buf.push(1);
            put_i32(buf, *total);
            put_u16(
                buf,
                u16::try_from(entries.len()).expect("too many weighted block model entries"),
            );
            for &(weight, model) in entries {
                put_i32(buf, weight);
                put_i32(buf, model);
            }
        }
    }
}

/// Encodes the baked block model feed for `Bridge.setBlockModels` (layout in
/// [`block_models`] and on [`JavaModelQuad`]). Panics on a feed that violates the layout's
/// bounds; [`decode_block_models`] validates the same rules.
pub fn encode_block_models(models: &JavaBlockModels) -> Vec<u8> {
    assert!(
        models.states.len() <= block_models::MAX_STATES,
        "block model feed has {} states, above {}",
        models.states.len(),
        block_models::MAX_STATES
    );
    assert!(
        models.models.len() <= block_models::MAX_MODELS,
        "block model feed has {} models, above {}",
        models.models.len(),
        block_models::MAX_MODELS
    );
    let mut buf = Vec::new();
    put_i32(&mut buf, block_models::FORMAT_VERSION);
    put_i32(&mut buf, models.states.len() as i32);
    put_i32(&mut buf, models.models.len() as i32);
    for model in &models.models {
        assert!(
            model.quads.len() <= block_models::MAX_QUADS,
            "block model has {} quads, above {}",
            model.quads.len(),
            block_models::MAX_QUADS
        );
        put_u16(
            &mut buf,
            u16::try_from(model.quads.len()).expect("too many block model quads"),
        );
        buf.push(u8::from(model.ambient_occlusion));
        for quad in &model.quads {
            validate_model_quad(quad);
            put_str_checked(&mut buf, &quad.sprite, "block model sprite");
            buf.push(quad.tint_index as u8);
            buf.push(quad.cull as u8);
            buf.push(quad.facing as u8);
            buf.push(u8::from(quad.shade) | (u8::from(quad.ambient_occlusion) << 1));
            buf.push(quad.block_light);
            buf.push(quad.sky_light);
            put_i32(&mut buf, quad.color);
            for i in 0..4 {
                put_f32(&mut buf, quad.positions[i][0]);
                put_f32(&mut buf, quad.positions[i][1]);
                put_f32(&mut buf, quad.positions[i][2]);
                put_f32(&mut buf, quad.uv[i][0]);
                put_f32(&mut buf, quad.uv[i][1]);
            }
        }
    }
    let mut keys = std::collections::HashSet::with_capacity(models.states.len());
    for state in &models.states {
        assert!(!state.key.is_empty(), "block model state key is empty");
        assert!(
            keys.insert(state.key.as_str()),
            "block model state key {} is duplicated",
            state.key
        );
        put_str_checked(&mut buf, &state.key, "block model state key");
        match &state.choice {
            JavaModelChoiceGroup::Variant(choice) => {
                buf.push(0);
                put_model_choice(&mut buf, &state.key, choice, models.models.len());
            }
            JavaModelChoiceGroup::Multipart(parts) => {
                assert!(
                    parts.len() <= block_models::MAX_PARTS,
                    "block model state {} has {} multipart parts, above {}",
                    state.key,
                    parts.len(),
                    block_models::MAX_PARTS
                );
                buf.push(1);
                put_u16(
                    &mut buf,
                    u16::try_from(parts.len()).expect("too many block model multipart parts"),
                );
                for part in parts {
                    put_model_choice(&mut buf, &state.key, part, models.models.len());
                }
            }
        }
    }
    buf
}

fn read_model_choice(
    r: &mut BlobReader,
    model_count: usize,
    key: &str,
) -> Result<JavaModelChoice, String> {
    const WHAT: &str = "block models";
    let check_model = |model: i32| -> Result<i32, String> {
        if model < 0 || model as usize >= model_count {
            Err(format!(
                "block models: state {key} references model index {model} outside 0..{model_count}"
            ))
        } else {
            Ok(model)
        }
    };
    match r.u8(WHAT)? {
        0 => Ok(JavaModelChoice::Single {
            model: check_model(r.i32(WHAT)?)?,
        }),
        1 => {
            let total = r.i32(WHAT)?;
            if total <= 0 {
                return Err(format!(
                    "block models: state {key} weighted choice total {total} is not positive"
                ));
            }
            let entry_count = r.u16(WHAT)? as usize;
            if entry_count == 0 || entry_count > block_models::MAX_WEIGHTED_ENTRIES {
                return Err(format!(
                    "block models: state {key} weighted choice has {entry_count} entries, outside 1..={}",
                    block_models::MAX_WEIGHTED_ENTRIES
                ));
            }
            if entry_count > r.remaining() / 8 {
                return Err(format!(
                    "block models: state {key} weighted choice entry count {entry_count} exceeds the buffer"
                ));
            }
            let mut entries = Vec::with_capacity(entry_count);
            let mut sum: i32 = 0;
            for _ in 0..entry_count {
                let weight = r.i32(WHAT)?;
                if weight <= 0 {
                    return Err(format!(
                        "block models: state {key} weighted choice weight {weight} is not positive"
                    ));
                }
                let model = check_model(r.i32(WHAT)?)?;
                sum = sum.checked_add(weight).ok_or_else(|| {
                    format!("block models: state {key} weighted choice weights overflow")
                })?;
                entries.push((weight, model));
            }
            if sum != total {
                return Err(format!(
                    "block models: state {key} weighted choice weights sum to {sum}, not its total {total}"
                ));
            }
            Ok(JavaModelChoice::Weighted { total, entries })
        }
        other => Err(format!(
            "block models: state {key} has invalid model choice kind {other}"
        )),
    }
}

/// Decodes the baked block model feed from [`encode_block_models`], validating every field,
/// model index, weight total and state key, and rejecting trailing bytes.
pub fn decode_block_models(buf: &[u8]) -> Result<JavaBlockModels, String> {
    const WHAT: &str = "block models";
    let mut r = BlobReader::new(buf);
    let version = r.i32(WHAT)?;
    if version != block_models::FORMAT_VERSION {
        return Err(format!(
            "block models: format version {version} is not {}",
            block_models::FORMAT_VERSION
        ));
    }
    let state_count = r.i32(WHAT)?;
    if !(0..=block_models::MAX_STATES as i32).contains(&state_count) {
        return Err(format!(
            "block models: state count {state_count} is out of range"
        ));
    }
    let model_count = r.i32(WHAT)?;
    if !(0..=block_models::MAX_MODELS as i32).contains(&model_count) {
        return Err(format!(
            "block models: model count {model_count} is out of range"
        ));
    }
    let state_count = state_count as usize;
    let model_count = model_count as usize;
    // A state record is at least 6 bytes: a one-byte key (u16 length + byte), the kind byte
    // and an empty multipart part count.
    if state_count > r.remaining() / 6 {
        return Err(format!(
            "block models: state count {state_count} exceeds the buffer"
        ));
    }
    if model_count > r.remaining() / 3 {
        return Err(format!(
            "block models: model count {model_count} exceeds the buffer"
        ));
    }
    let mut models = Vec::with_capacity(model_count);
    for _ in 0..model_count {
        let quad_count = r.u16(WHAT)? as usize;
        if quad_count > block_models::MAX_QUADS {
            return Err(format!(
                "block models: model has {quad_count} quads, above {}",
                block_models::MAX_QUADS
            ));
        }
        let model_flags = r.u8(WHAT)?;
        if model_flags & !1 != 0 {
            return Err(format!(
                "block models: model flags {model_flags} have unknown bits"
            ));
        }
        let ambient_occlusion = model_flags & 1 != 0;
        // A quad is at least 92 bytes without its sprite bytes: sprite length (2), the fixed
        // fields (10) and 4 vertices (80).
        if quad_count > r.remaining() / 92 {
            return Err(format!(
                "block models: quad count {quad_count} exceeds the buffer"
            ));
        }
        let mut quads = Vec::with_capacity(quad_count);
        for _ in 0..quad_count {
            let sprite = r.string(WHAT)?;
            if sprite.is_empty() {
                return Err("block models: quad sprite is empty".to_owned());
            }
            let tint_index = r.u8(WHAT)? as i8;
            if tint_index < -1 {
                return Err(format!(
                    "block models: quad tint index {tint_index} is below -1"
                ));
            }
            let cull = r.u8(WHAT)? as i8;
            if !(-1..=5).contains(&cull) {
                return Err(format!(
                    "block models: quad cull direction {cull} is not -1 or 0..=5"
                ));
            }
            let facing = r.u8(WHAT)? as i8;
            if !(0..=5).contains(&facing) {
                return Err(format!(
                    "block models: quad facing direction {facing} is not 0..=5"
                ));
            }
            let flags = r.u8(WHAT)?;
            if flags & !3 != 0 {
                return Err(format!(
                    "block models: quad flags {flags} have unknown bits"
                ));
            }
            let shade = flags & 1 != 0;
            let quad_ambient_occlusion = flags & 2 != 0;
            let block_light = r.u8(WHAT)?;
            if block_light > 15 {
                return Err(format!(
                    "block models: quad block light {block_light} is above 15"
                ));
            }
            let sky_light = r.u8(WHAT)?;
            if sky_light > 15 {
                return Err(format!(
                    "block models: quad sky light {sky_light} is above 15"
                ));
            }
            let color = r.i32(WHAT)?;
            let mut positions = [[0.0f32; 3]; 4];
            let mut uv = [[0.0f32; 2]; 4];
            for i in 0..4 {
                for c in 0..3 {
                    let v = r.f32(WHAT)?;
                    if !v.is_finite() {
                        return Err("block models: quad position is not finite".to_owned());
                    }
                    positions[i][c] = v;
                }
                for c in 0..2 {
                    let v = r.f32(WHAT)?;
                    if !v.is_finite() {
                        return Err("block models: quad uv is not finite".to_owned());
                    }
                    uv[i][c] = v;
                }
            }
            quads.push(JavaModelQuad {
                sprite,
                tint_index,
                cull,
                facing,
                shade,
                ambient_occlusion: quad_ambient_occlusion,
                block_light,
                sky_light,
                color,
                positions,
                uv,
            });
        }
        models.push(JavaBakedModel {
            ambient_occlusion,
            quads,
        });
    }
    let mut keys = std::collections::HashSet::with_capacity(state_count);
    let mut states = Vec::with_capacity(state_count);
    for _ in 0..state_count {
        let key = r.string(WHAT)?;
        if key.is_empty() {
            return Err("block models: state key is empty".to_owned());
        }
        if !keys.insert(key.clone()) {
            return Err(format!("block models: duplicate state key {key}"));
        }
        let kind = r.u8(WHAT)?;
        let choice = match kind {
            0 => JavaModelChoiceGroup::Variant(read_model_choice(&mut r, model_count, &key)?),
            1 => {
                let part_count = r.u16(WHAT)? as usize;
                if part_count > block_models::MAX_PARTS {
                    return Err(format!(
                        "block models: state {key} has {part_count} multipart parts, above {}",
                        block_models::MAX_PARTS
                    ));
                }
                // A choice is at least 5 bytes: kind byte and a 4-byte model index.
                if part_count > r.remaining() / 5 {
                    return Err(format!(
                        "block models: state {key} part count {part_count} exceeds the buffer"
                    ));
                }
                let mut parts = Vec::with_capacity(part_count);
                for _ in 0..part_count {
                    parts.push(read_model_choice(&mut r, model_count, &key)?);
                }
                JavaModelChoiceGroup::Multipart(parts)
            }
            other => {
                return Err(format!(
                    "block models: state {key} has invalid choice kind {other}"
                ));
            }
        };
        states.push(JavaStateModel { key, choice });
    }
    r.finish(WHAT)?;
    Ok(JavaBlockModels { models, states })
}

/// A checked little-endian reader for the structured blobs above; every error names the blob.
struct BlobReader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> BlobReader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, at: 0 }
    }
    fn remaining(&self) -> usize {
        self.b.len().saturating_sub(self.at)
    }
    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| format!("{what}: offset overflow"))?;
        let bytes = self
            .b
            .get(self.at..end)
            .ok_or_else(|| format!("{what}: truncated at byte {}", self.at))?;
        self.at = end;
        Ok(bytes)
    }
    fn u8(&mut self, what: &str) -> Result<u8, String> {
        Ok(self.take(1, what)?[0])
    }
    fn u16(&mut self, what: &str) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2, what)?.try_into().unwrap()))
    }
    fn u32(&mut self, what: &str) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4, what)?.try_into().unwrap()))
    }
    fn u64(&mut self, what: &str) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8, what)?.try_into().unwrap()))
    }
    fn i32(&mut self, what: &str) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4, what)?.try_into().unwrap()))
    }
    fn f32(&mut self, what: &str) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4, what)?.try_into().unwrap()))
    }
    fn string(&mut self, what: &str) -> Result<String, String> {
        let n = self.u16(what)? as usize;
        let bytes = self.take(n, what)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| format!("{what}: string is not UTF-8"))
    }
    fn finish(&self, what: &str) -> Result<(), String> {
        if self.at != self.b.len() {
            Err(format!("{what}: {} trailing bytes", self.b.len() - self.at))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a buffer the way the Java side does: a header with the used length, then the ops.
    fn java_buffer(ops: &[u8]) -> Vec<u8> {
        let mut b = ((ops.len() + 4) as i32).to_le_bytes().to_vec();
        b.extend_from_slice(ops);
        b.resize(b.len() + 32, 0xEE); // stale bytes past `used` are never read
        b
    }

    #[test]
    fn draw_list_as_java_writes_it() {
        let mut ops = Vec::new();
        // DrawList.mesh(..., QUADS, 4) + 4 vertices: MiniHUD's line background
        ops.push(3);
        ops.extend(7i32.to_le_bytes());
        ops.push(0);
        ops.extend(4i32.to_le_bytes());
        for (x, y) in [(1.0f32, 1.0f32), (1.0, 10.0), (40.0, 10.0), (40.0, 1.0)] {
            ops.extend(x.to_le_bytes());
            ops.extend(y.to_le_bytes());
            ops.extend(0f32.to_le_bytes());
            ops.extend(0xA050_5050u32.to_le_bytes());
        }
        // DrawList.text("§cx", 2, 2, 0xFFE0E0E0, false)
        ops.push(1);
        ops.extend(2f32.to_le_bytes());
        ops.extend(2f32.to_le_bytes());
        ops.extend(0xFFE0_E0E0u32.to_le_bytes());
        ops.push(0);
        let text = "§cx".as_bytes();
        ops.extend((text.len() as i16).to_le_bytes());
        ops.extend(text);
        let buf = java_buffer(&ops);
        let got = draw_ops(&buf).unwrap();
        assert_eq!(got.len(), 2);
        match &got[0] {
            DrawOp::Mesh {
                pipeline,
                mode,
                vertices,
            } => {
                assert_eq!((*pipeline, *mode, vertices.len()), (7, MeshMode::Quads, 4));
                assert_eq!(vertices[2].pos, [40.0, 10.0, 0.0]);
                assert_eq!(vertices[3].argb, 0xA050_5050);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            got[1],
            DrawOp::Text {
                x: 2.0,
                y: 2.0,
                argb: 0xFFE0_E0E0,
                shadow: false,
                text: "§cx"
            }
        );
    }

    #[test]
    fn draw_list_gradient_as_java_writes_it() {
        // DrawList.gradient(1.5, 2.5, 3.5, 4.5, 0xFF112233, 0x80445566)
        let mut ops = vec![5];
        for v in [1.5f32, 2.5, 3.5, 4.5] {
            ops.extend(v.to_le_bytes());
        }
        ops.extend(0xFF11_2233u32.to_le_bytes());
        ops.extend(0x8044_5566u32.to_le_bytes());
        assert_eq!(ops.len(), 25);
        assert_eq!(
            draw_ops(&java_buffer(&ops)).unwrap(),
            vec![DrawOp::Gradient {
                x1: 1.5,
                y1: 2.5,
                x2: 3.5,
                y2: 4.5,
                top_argb: 0xFF11_2233,
                bottom_argb: 0x8044_5566,
            }]
        );
        // Any shorter prefix (missing coordinates or either colour) is an error, never a panic.
        for cut in 1..ops.len() {
            assert!(draw_ops(&java_buffer(&ops[..cut])).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn draw_list_sprite_as_java_writes_it() {
        // DrawList.sprite(1.5, 2.5, 20.0, 9.0, 0xFF112233, "minecraft:widget/button")
        let key = b"minecraft:widget/button";
        let mut ops = vec![6];
        for v in [1.5f32, 2.5, 20.0, 9.0] {
            ops.extend(v.to_le_bytes());
        }
        ops.extend(0xFF11_2233u32.to_le_bytes());
        ops.extend((key.len() as i16).to_le_bytes());
        ops.extend(key);
        assert_eq!(ops.len(), 23 + key.len());
        assert_eq!(
            draw_ops(&java_buffer(&ops)).unwrap(),
            vec![DrawOp::Sprite {
                x: 1.5,
                y: 2.5,
                w: 20.0,
                h: 9.0,
                argb: 0xFF11_2233,
                sprite: "minecraft:widget/button",
            }]
        );
        // Any shorter prefix (missing geometry, colour or part of the key) is an error, never a panic.
        for cut in 1..ops.len() {
            assert!(draw_ops(&java_buffer(&ops[..cut])).is_err(), "cut at {cut}");
        }
        // Negative length and non-UTF-8 bytes are bad ops.
        let mut b = vec![6];
        for v in [0.0f32, 0.0, 1.0, 1.0] {
            b.extend(v.to_le_bytes());
        }
        b.extend(0xFFFF_FFFFu32.to_le_bytes());
        b.extend((-1i16).to_le_bytes());
        assert!(draw_ops(&java_buffer(&b)).is_err());
        let mut b = vec![6];
        for v in [0.0f32, 0.0, 1.0, 1.0] {
            b.extend(v.to_le_bytes());
        }
        b.extend(0xFFFF_FFFFu32.to_le_bytes());
        b.extend(2i16.to_le_bytes());
        b.extend([0xFF, 0xFE]);
        assert!(draw_ops(&java_buffer(&b)).is_err());
    }

    #[test]
    fn draw_list_texture_as_java_writes_it() {
        // DrawList.texture(1.5, 2.5, 16.0, 16.0, 176.0, 8.0, 16.0, 16.0, 256.0, 256.0,
        //                  0xFF112233, "minecraft:textures/gui/container/inventory.png")
        let key = b"minecraft:textures/gui/container/inventory.png";
        let mut ops = vec![7];
        for v in [
            1.5f32, 2.5, 16.0, 16.0, // x, y, w, h
            176.0, 8.0, 16.0, 16.0, 256.0, 256.0, // u, v, src_w, src_h, tex_w, tex_h
        ] {
            ops.extend(v.to_le_bytes());
        }
        ops.extend(0xFF11_2233u32.to_le_bytes());
        ops.extend((key.len() as i16).to_le_bytes());
        ops.extend(key);
        assert_eq!(ops.len(), 47 + key.len());
        assert_eq!(
            draw_ops(&java_buffer(&ops)).unwrap(),
            vec![DrawOp::Texture {
                x: 1.5,
                y: 2.5,
                w: 16.0,
                h: 16.0,
                u: 176.0,
                v: 8.0,
                src_w: 16.0,
                src_h: 16.0,
                tex_w: 256.0,
                tex_h: 256.0,
                argb: 0xFF11_2233,
                texture: "minecraft:textures/gui/container/inventory.png",
            }]
        );
        // Any shorter prefix (missing region, texture size, colour or part of the key) is an error.
        for cut in 1..ops.len() {
            assert!(draw_ops(&java_buffer(&ops[..cut])).is_err(), "cut at {cut}");
        }
        // A following op is parsed right where the texture key ends.
        let mut with_next = ops.clone();
        with_next.push(2);
        for v in [0.0f32, 0.0, 1.0, 1.0] {
            with_next.extend(v.to_le_bytes());
        }
        with_next.extend(0x8044_5566u32.to_le_bytes());
        let buffer = java_buffer(&with_next);
        let got = draw_ops(&buffer).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[1],
            DrawOp::Fill {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
                argb: 0x8044_5566,
            }
        );
        // Negative length and non-UTF-8 bytes are bad ops.
        let mut b = vec![7];
        for _ in 0..10 {
            b.extend(0f32.to_le_bytes());
        }
        b.extend(0xFFFF_FFFFu32.to_le_bytes());
        b.extend((-1i16).to_le_bytes());
        assert!(draw_ops(&java_buffer(&b)).is_err());
        let mut b = vec![7];
        for _ in 0..10 {
            b.extend(0f32.to_le_bytes());
        }
        b.extend(0xFFFF_FFFFu32.to_le_bytes());
        b.extend(2i16.to_le_bytes());
        b.extend([0xFF, 0xFE]);
        assert!(draw_ops(&java_buffer(&b)).is_err());
    }

    #[test]
    fn draw_list_textured_mesh_as_java_writes_it() {
        // DrawList.texturedMesh(QUADS, 2, "minihud:textures/misc/light.png", 4 vertices)
        let key = b"minihud:textures/misc/light.png";
        let verts = [
            (1.0f32, 2.0f32, 0.0f32, 0xFF11_2233u32, 0.0f32, 0.0f32),
            (10.0, 2.0, 0.0, 0x80FF_FF00, 1.0, 0.0),
            (10.0, 9.0, 0.0, 0x0000_00FF, 1.0, 1.0),
            (1.0, 9.0, 0.0, 0xFFFF_FFFF, 0.0, 1.0),
        ];
        let mut ops = vec![8, 0, 2];
        ops.extend((key.len() as i16).to_le_bytes());
        ops.extend(key);
        ops.extend((verts.len() as i32).to_le_bytes());
        for &(x, y, z, argb, u, v) in &verts {
            ops.extend(x.to_le_bytes());
            ops.extend(y.to_le_bytes());
            ops.extend(z.to_le_bytes());
            ops.extend(argb.to_le_bytes());
            ops.extend(u.to_le_bytes());
            ops.extend(v.to_le_bytes());
        }
        // Header: op(1) + mode(1) + uv_space(1) + texture_len(2) + count(4) = 9, plus the key.
        assert_eq!(ops.len(), 9 + key.len() + 24 * 4);
        assert_eq!(
            draw_ops(&java_buffer(&ops)).unwrap(),
            vec![DrawOp::TexturedMesh {
                mode: MeshMode::Quads,
                uv_space: 2,
                texture: "minihud:textures/misc/light.png",
                vertices: vec![
                    TexturedVertex {
                        pos: [1.0, 2.0, 0.0],
                        argb: 0xFF11_2233,
                        uv: [0.0, 0.0],
                    },
                    TexturedVertex {
                        pos: [10.0, 2.0, 0.0],
                        argb: 0x80FF_FF00,
                        uv: [1.0, 0.0],
                    },
                    TexturedVertex {
                        pos: [10.0, 9.0, 0.0],
                        argb: 0x0000_00FF,
                        uv: [1.0, 1.0],
                    },
                    TexturedVertex {
                        pos: [1.0, 9.0, 0.0],
                        argb: 0xFFFF_FFFF,
                        uv: [0.0, 1.0],
                    },
                ],
            }]
        );
        // Every shorter prefix is an error, never a panic.
        for cut in 1..ops.len() {
            assert!(draw_ops(&java_buffer(&ops[..cut])).is_err(), "cut at {cut}");
        }
        // A following op is parsed right where the vertices end.
        let mut with_next = ops.clone();
        with_next.push(2);
        for v in [0.0f32, 0.0, 1.0, 1.0] {
            with_next.extend(v.to_le_bytes());
        }
        with_next.extend(0x8044_5566u32.to_le_bytes());
        let buffer = java_buffer(&with_next);
        let got = draw_ops(&buffer).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[1],
            DrawOp::Fill {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
                argb: 0x8044_5566,
            }
        );
        // An empty texture id and atlas UVs are valid (triangles).
        let mut atlas = vec![8, 1, 1];
        atlas.extend(0i16.to_le_bytes());
        atlas.extend(3i32.to_le_bytes());
        for &(x, y, u, v) in &[
            (0.0f32, 0.0f32, 0.25f32, 0.5f32),
            (1.0, 0.0, 0.5, 0.5),
            (0.0, 1.0, 0.25, 0.75),
        ] {
            atlas.extend(x.to_le_bytes());
            atlas.extend(y.to_le_bytes());
            atlas.extend(0f32.to_le_bytes());
            atlas.extend(0xFFFF_FFFFu32.to_le_bytes());
            atlas.extend(u.to_le_bytes());
            atlas.extend(v.to_le_bytes());
        }
        assert_eq!(
            draw_ops(&java_buffer(&atlas)).unwrap(),
            vec![DrawOp::TexturedMesh {
                mode: MeshMode::Triangles,
                uv_space: 1,
                texture: "",
                vertices: vec![
                    TexturedVertex {
                        pos: [0.0, 0.0, 0.0],
                        argb: 0xFFFF_FFFF,
                        uv: [0.25, 0.5],
                    },
                    TexturedVertex {
                        pos: [1.0, 0.0, 0.0],
                        argb: 0xFFFF_FFFF,
                        uv: [0.5, 0.5],
                    },
                    TexturedVertex {
                        pos: [0.0, 1.0, 0.0],
                        argb: 0xFFFF_FFFF,
                        uv: [0.25, 0.75],
                    },
                ],
            }]
        );
        // Unknown modes (7) and UV spaces (3) are bad ops.
        for (mode, uv_space) in [(7u8, 1u8), (0, 3)] {
            let mut bad = vec![8, mode, uv_space];
            bad.extend(0i16.to_le_bytes());
            bad.extend(0i32.to_le_bytes());
            assert!(draw_ops(&java_buffer(&bad)).is_err(), "{mode} {uv_space}");
        }
        // Negative texture length, non-UTF-8 texture, negative and oversized vertex counts.
        let mut bad = vec![8, 0, 1];
        bad.extend((-1i16).to_le_bytes());
        bad.extend(0i32.to_le_bytes());
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        let mut bad = vec![8, 0, 1];
        bad.extend(2i16.to_le_bytes());
        bad.extend([0xFF, 0xFE]);
        bad.extend(0i32.to_le_bytes());
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        let mut bad = vec![8, 0, 1];
        bad.extend(0i16.to_le_bytes());
        bad.extend((-1i32).to_le_bytes());
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        let mut bad = vec![8, 0, 1];
        bad.extend(0i16.to_le_bytes());
        bad.extend(i32::MAX.to_le_bytes());
        assert!(draw_ops(&java_buffer(&bad)).is_err());
    }

    #[test]
    fn draw_list_sprite_region_as_java_writes_it() {
        // DrawList.spriteRegion(1.5, 2.5, 20.0, 9.0, 4.0, 8.0, 12.0, 6.0, 32.0, 16.0,
        //                      0xFF112233, "minecraft:widget/button")
        let key = b"minecraft:widget/button";
        let mut ops = vec![9];
        for v in [
            1.5f32, 2.5, 20.0, 9.0, // x, y, w, h
            4.0, 8.0, 12.0, 6.0, 32.0, 16.0, // u, v, src_w, src_h, tex_w, tex_h
        ] {
            ops.extend(v.to_le_bytes());
        }
        ops.extend(0xFF11_2233u32.to_le_bytes());
        ops.extend((key.len() as i16).to_le_bytes());
        ops.extend(key);
        assert_eq!(ops.len(), 47 + key.len());
        assert_eq!(
            draw_ops(&java_buffer(&ops)).unwrap(),
            vec![DrawOp::SpriteRegion {
                x: 1.5,
                y: 2.5,
                w: 20.0,
                h: 9.0,
                u: 4.0,
                v: 8.0,
                src_w: 12.0,
                src_h: 6.0,
                tex_w: 32.0,
                tex_h: 16.0,
                argb: 0xFF11_2233,
                sprite: "minecraft:widget/button",
            }]
        );
        // Any shorter prefix (missing geometry, colour or part of the sprite id) is an error.
        for cut in 1..ops.len() {
            assert!(draw_ops(&java_buffer(&ops[..cut])).is_err(), "cut at {cut}");
        }
        // A following op is parsed right where the sprite id ends.
        let mut with_next = ops.clone();
        with_next.push(2);
        for v in [0.0f32, 0.0, 1.0, 1.0] {
            with_next.extend(v.to_le_bytes());
        }
        with_next.extend(0x8044_5566u32.to_le_bytes());
        let buffer = java_buffer(&with_next);
        let got = draw_ops(&buffer).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[1],
            DrawOp::Fill {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
                argb: 0x8044_5566,
            }
        );
        // Negative length and non-UTF-8 sprite id bytes are bad ops.
        let mut b = vec![9];
        for _ in 0..10 {
            b.extend(0f32.to_le_bytes());
        }
        b.extend(0xFFFF_FFFFu32.to_le_bytes());
        b.extend((-1i16).to_le_bytes());
        assert!(draw_ops(&java_buffer(&b)).is_err());
        let mut b = vec![9];
        for _ in 0..10 {
            b.extend(0f32.to_le_bytes());
        }
        b.extend(0xFFFF_FFFFu32.to_le_bytes());
        b.extend(2i16.to_le_bytes());
        b.extend([0xFF, 0xFE]);
        assert!(draw_ops(&java_buffer(&b)).is_err());
    }

    /// Builds one HUD `draw::TEXT_STYLED` op the way `DrawList.textStyled` writes it.
    fn draw_text_styled(
        x: f32,
        y: f32,
        argb: i32,
        bg_argb: i32,
        flags: u8,
        runs: &[(u8, i32, i32, &str)],
    ) -> Vec<u8> {
        let mut b = vec![draw::TEXT_STYLED];
        b.extend(x.to_le_bytes());
        b.extend(y.to_le_bytes());
        b.extend(argb.to_le_bytes());
        b.extend(bg_argb.to_le_bytes());
        b.push(flags);
        b.extend((runs.len() as u16).to_le_bytes());
        for &(style, rgb, shadow_argb, text) in runs {
            b.push(style);
            b.extend(rgb.to_le_bytes());
            b.extend(shadow_argb.to_le_bytes());
            b.extend((text.len() as u16).to_le_bytes());
            b.extend(text.as_bytes());
        }
        b
    }

    #[test]
    fn draw_list_styled_text_as_java_writes_it() {
        // DrawList.textStyled(12.5f, -3.25f, 0xFFE0E0E0, 0x3F000000,
        //                     TEXT_SHADOW | TEXT_BACKGROUND, [bold red "Hi",
        //                     italic underlined "!" with a shadow colour])
        let argb = 0xFFE0_E0E0u32 as i32;
        let bg_argb = 0x3F00_0000u32 as i32;
        let shadow = 0x8011_2233u32 as i32;
        let flags = draw::TEXT_SHADOW | draw::TEXT_BACKGROUND;
        let mut op = vec![10];
        op.extend(12.5f32.to_le_bytes());
        op.extend((-3.25f32).to_le_bytes());
        op.extend(argb.to_le_bytes());
        op.extend(bg_argb.to_le_bytes());
        op.push(flags);
        op.extend(2u16.to_le_bytes());
        // Run 1: style, rgb, shadow_argb, text_len, "Hi".
        op.push(draw::ST_BOLD | draw::ST_COLOR);
        op.extend(0x00FF_2200i32.to_le_bytes());
        op.extend(0i32.to_le_bytes());
        op.extend(2u16.to_le_bytes());
        op.extend(b"Hi");
        // Run 2: style, rgb, shadow_argb, text_len, "!".
        op.push(draw::ST_ITALIC | draw::ST_UNDERLINED | draw::ST_SHADOW_COLOR);
        op.extend(0i32.to_le_bytes());
        op.extend(shadow.to_le_bytes());
        op.extend(1u16.to_le_bytes());
        op.extend(b"!");
        // Header 20 bytes (op included), then 11 + text_len bytes per run.
        assert_eq!(op.len(), 20 + (11 + 2) + (11 + 1));
        assert_eq!(op.len(), 45);
        // Header offsets: op 0, x 1..5, y 5..9, argb 9..13, bg_argb 13..17, flags 17,
        // run_count 18..20; runs start at 20.
        assert_eq!(op[0], draw::TEXT_STYLED);
        assert_eq!(f32::from_le_bytes(op[1..5].try_into().unwrap()), 12.5);
        assert_eq!(f32::from_le_bytes(op[5..9].try_into().unwrap()), -3.25);
        assert_eq!(i32::from_le_bytes(op[9..13].try_into().unwrap()), argb);
        assert_eq!(i32::from_le_bytes(op[13..17].try_into().unwrap()), bg_argb);
        assert_eq!(op[17], flags);
        assert_eq!(u16::from_le_bytes(op[18..20].try_into().unwrap()), 2);
        assert_eq!(op[20], draw::ST_BOLD | draw::ST_COLOR);
        assert_eq!(u16::from_le_bytes(op[29..31].try_into().unwrap()), 2);
        assert_eq!(&op[31..33], b"Hi");
        assert_eq!(
            op[33],
            draw::ST_ITALIC | draw::ST_UNDERLINED | draw::ST_SHADOW_COLOR
        );
        assert_eq!(u16::from_le_bytes(op[42..44].try_into().unwrap()), 1);
        assert_eq!(&op[44..45], b"!");
        let buf = java_buffer(&op);
        assert_eq!(
            draw_ops(&buf).unwrap(),
            vec![DrawOp::TextStyled {
                x: 12.5,
                y: -3.25,
                argb,
                bg_argb,
                flags,
                runs: vec![
                    TextRun {
                        text: "Hi".into(),
                        style_flags: draw::ST_BOLD | draw::ST_COLOR,
                        rgb: 0x00FF_2200,
                        shadow_argb: 0,
                    },
                    TextRun {
                        text: "!".into(),
                        style_flags: draw::ST_ITALIC | draw::ST_UNDERLINED | draw::ST_SHADOW_COLOR,
                        rgb: 0,
                        shadow_argb: shadow,
                    },
                ],
            }]
        );
        // A long run list with mixed styles and UTF-8 round-trips exactly.
        const RUNS: usize = 1024;
        let texts = ["", "a", "é", "wörld ✓"];
        let mut input: Vec<(u8, i32, i32, &str)> = Vec::with_capacity(RUNS);
        let mut expected = Vec::with_capacity(RUNS);
        let mut body_len = 0;
        for i in 0..RUNS {
            let style = ((i % 128) as u8) & draw::ST_FLAGS;
            let rgb = (i as i32).wrapping_mul(0x0001_0203);
            let shadow_argb = (i as i32).wrapping_mul(-0x0102_0304);
            let text = texts[i % texts.len()];
            input.push((style, rgb, shadow_argb, text));
            expected.push(TextRun {
                text: text.to_owned(),
                style_flags: style,
                rgb,
                shadow_argb,
            });
            body_len += 11 + text.len();
        }
        let long = draw_text_styled(0.5, 1.5, argb, bg_argb, flags, &input);
        assert_eq!(long.len(), 20 + body_len);
        let buf = java_buffer(&long);
        assert_eq!(
            draw_ops(&buf).unwrap(),
            vec![DrawOp::TextStyled {
                x: 0.5,
                y: 1.5,
                argb,
                bg_argb,
                flags,
                runs: expected,
            }]
        );
        // The largest run count a short allows is accepted; empty run text is valid.
        let max_runs: Vec<(u8, i32, i32, &str)> = vec![(0u8, 0i32, 0i32, ""); 32767];
        let max_op = draw_text_styled(0.0, 0.0, 0, 0, 0, &max_runs);
        assert_eq!(max_op.len(), 20 + 32767 * 11);
        let buf = java_buffer(&max_op);
        let decoded = draw_ops(&buf).unwrap();
        assert_eq!(decoded.len(), 1);
        match &decoded[0] {
            DrawOp::TextStyled { runs, .. } => {
                assert_eq!(runs.len(), 32767);
                assert!(runs.iter().all(|run| {
                    run.text.is_empty()
                        && run.style_flags == 0
                        && run.rgb == 0
                        && run.shadow_argb == 0
                }));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn draw_list_styled_text_truncation_and_bad_fields_are_errors_not_panics() {
        let argb = 0xFFE0_E0E0u32 as i32;
        let bg_argb = 0x3F00_0000u32 as i32;
        let flags = draw::TEXT_SHADOW | draw::TEXT_BACKGROUND;
        let runs = [
            (draw::ST_BOLD | draw::ST_COLOR, 0x0012_AB34, 0, "Hi"),
            (draw::ST_UNDERLINED, 0, 0x8011_2233u32 as i32, "!"),
        ];
        let op = draw_text_styled(1.0, 2.0, argb, bg_argb, flags, &runs);
        // Every shorter prefix is an error, never a panic.
        for cut in 1..op.len() {
            assert!(draw_ops(&java_buffer(&op[..cut])).is_err(), "cut at {cut}");
        }
        // Unknown outer and style flag bits are errors.
        let bad = draw_text_styled(1.0, 2.0, argb, bg_argb, 0x80, &runs);
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        let bad = draw_text_styled(1.0, 2.0, argb, bg_argb, 0, &[(0x80, 0, 0, "x")]);
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        // Non-finite x or y is an error.
        for (x, y) in [(f32::NAN, 0.0), (0.0, f32::INFINITY)] {
            let bad = draw_text_styled(x, y, argb, bg_argb, 0, &[]);
            assert!(draw_ops(&java_buffer(&bad)).is_err(), "{x} {y}");
        }
        // Non-UTF-8 run text.
        let mut bad = vec![draw::TEXT_STYLED];
        for v in [0f32, 0.0] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(argb.to_le_bytes());
        bad.extend(0i32.to_le_bytes());
        bad.push(0);
        bad.extend(1u16.to_le_bytes());
        bad.push(0);
        bad.extend(0i32.to_le_bytes());
        bad.extend(0i32.to_le_bytes());
        bad.extend(2u16.to_le_bytes());
        bad.extend([0xFF, 0xFE]);
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        // A text length past the buffer is an error.
        let mut bad = vec![draw::TEXT_STYLED];
        for v in [0f32, 0.0] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(argb.to_le_bytes());
        bad.extend(0i32.to_le_bytes());
        bad.push(0);
        bad.extend(1u16.to_le_bytes());
        bad.push(0);
        bad.extend(0i32.to_le_bytes());
        bad.extend(0i32.to_le_bytes());
        bad.extend(100u16.to_le_bytes());
        bad.extend(b"short");
        assert!(draw_ops(&java_buffer(&bad)).is_err());
        // A run count past the buffer is rejected before allocating; the largest count is 32767.
        let header = |run_count: u16| {
            let mut bad = vec![draw::TEXT_STYLED];
            for v in [0f32, 0.0] {
                bad.extend(v.to_le_bytes());
            }
            bad.extend(argb.to_le_bytes());
            bad.extend(0i32.to_le_bytes());
            bad.push(0);
            bad.extend(run_count.to_le_bytes());
            bad
        };
        assert!(draw_ops(&java_buffer(&header(2))).is_err());
        assert!(draw_ops(&java_buffer(&header(32768))).is_err());
        assert!(draw_ops(&java_buffer(&header(u16::MAX))).is_err());
        // Trailing bytes that are not a valid op are an error.
        let mut with_trailing = op.clone();
        with_trailing.push(0xEE);
        assert!(draw_ops(&java_buffer(&with_trailing)).is_err());
        // Zero runs and empty run text are valid.
        let empty = draw_text_styled(0.0, 0.0, 0, 0, 0, &[]);
        assert_eq!(
            draw_ops(&java_buffer(&empty)).unwrap(),
            vec![DrawOp::TextStyled {
                x: 0.0,
                y: 0.0,
                argb: 0,
                bg_argb: 0,
                flags: 0,
                runs: Vec::new(),
            }]
        );
        let empty_text = draw_text_styled(0.0, 0.0, 0, 0, 0, &[(draw::ST_ITALIC, 0, 0, "")]);
        assert_eq!(
            draw_ops(&java_buffer(&empty_text)).unwrap(),
            vec![DrawOp::TextStyled {
                x: 0.0,
                y: 0.0,
                argb: 0,
                bg_argb: 0,
                flags: 0,
                runs: vec![TextRun {
                    text: String::new(),
                    style_flags: draw::ST_ITALIC,
                    rgb: 0,
                    shadow_argb: 0,
                }],
            }]
        );
    }

    #[test]
    fn truncated_draw_list_is_an_error_not_a_panic() {
        let mut ops = vec![3];
        ops.extend(0i32.to_le_bytes());
        ops.push(0);
        ops.extend(1000i32.to_le_bytes()); // claims 1000 vertices, has none
        assert!(draw_ops(&java_buffer(&ops)).is_err());
        assert!(draw_ops(&java_buffer(&[9])).is_err());
        assert!(draw_ops(&java_buffer(&[5])).is_err());
        // a header claiming more than the buffer holds is clamped
        let mut buf = 1_000_000i32.to_le_bytes().to_vec();
        buf.push(4);
        assert!(draw_ops(&buf).is_err());
    }

    #[test]
    fn outbox_as_java_writes_it() {
        let mut ops = vec![1];
        ops.extend(0i32.to_le_bytes());
        ops.extend(17i32.to_le_bytes());
        ops.extend(9i16.to_le_bytes());
        ops.push(1);
        ops.push(1);
        ops.extend([2, 0]);
        ops.extend(2i16.to_le_bytes());
        ops.extend(b"hi");
        ops.push(3);
        ops.extend(3i16.to_le_bytes());
        ops.extend(b"Pkt");
        assert_eq!(
            outbox_ops(&java_buffer(&ops)).unwrap(),
            vec![
                OutboxOp::ContainerClick {
                    container: 0,
                    state_id: 17,
                    slot: 9,
                    button: 1,
                    click_type: 1
                },
                OutboxOp::Message {
                    kind: 0,
                    text: "hi".into()
                },
                OutboxOp::Unsupported("Pkt".into())
            ]
        );
        // an empty outbox: just the header
        assert!(outbox_ops(&java_buffer(&[])).unwrap().is_empty());
    }

    #[test]
    fn outbox_custom_payload_as_java_writes_it() {
        // Outbox.customPayload: op 4, short channel length, UTF-8 channel, int data length,
        // data bytes.
        let channel = b"servux:main";
        let data = [0u8, 1, 2, 0xFE, 0xFF];
        let mut ops = vec![4];
        ops.extend((channel.len() as i16).to_le_bytes());
        ops.extend(channel);
        ops.extend((data.len() as i32).to_le_bytes());
        ops.extend(data);
        // An op right after it: the data length advances the reader exactly onto the next op.
        ops.push(3);
        ops.extend(3i16.to_le_bytes());
        ops.extend(b"Pkt");
        assert_eq!(
            outbox_ops(&java_buffer(&ops)).unwrap(),
            vec![
                OutboxOp::CustomPayload {
                    channel: "servux:main".into(),
                    data: data.to_vec(),
                },
                OutboxOp::Unsupported("Pkt".into()),
            ]
        );
        // An empty payload, and a multi-byte UTF-8 channel (its length is in bytes).
        let channel = "carpet:é".as_bytes();
        let mut ops = vec![4];
        ops.extend((channel.len() as i16).to_le_bytes());
        ops.extend(channel);
        ops.extend(0i32.to_le_bytes());
        assert_eq!(
            outbox_ops(&java_buffer(&ops)).unwrap(),
            vec![OutboxOp::CustomPayload {
                channel: "carpet:é".into(),
                data: Vec::new(),
            }]
        );
    }

    #[test]
    fn truncated_custom_payload_is_an_error_not_a_panic() {
        let channel = b"servux:main";
        let data = [1u8, 2, 3];
        let mut ops = vec![4];
        ops.extend((channel.len() as i16).to_le_bytes());
        ops.extend(channel);
        ops.extend((data.len() as i32).to_le_bytes());
        ops.extend(data);
        for cut in 1..ops.len() {
            assert!(
                outbox_ops(&java_buffer(&ops[..cut])).is_err(),
                "cut at {cut}"
            );
        }
        // Negative channel length, negative data length, and a non-UTF-8 channel are bad ops.
        let bad_len = java_buffer(&[4, 0xFF, 0xFF, 0, 0, 0, 0]);
        assert!(outbox_ops(&bad_len).is_err());
        let mut b = vec![4];
        b.extend((channel.len() as i16).to_le_bytes());
        b.extend(channel);
        b.extend((-1i32).to_le_bytes());
        assert!(outbox_ops(&java_buffer(&b)).is_err());
        let mut b = vec![4];
        b.extend(2i16.to_le_bytes());
        b.extend([0xFF, 0xFE]);
        b.extend(0i32.to_le_bytes());
        assert!(outbox_ops(&java_buffer(&b)).is_err());
    }

    /// Builds one WORLD_MESH op the way WorldDrawList.beginMesh/vertex/endMesh write it.
    fn world_mesh(
        pipeline: &str,
        topology: u8,
        line_width: f32,
        vertices: &[(f32, f32, f32, u32, f32, f32)],
    ) -> Vec<u8> {
        let name = pipeline.as_bytes();
        let mut b = vec![world_draw::WORLD_MESH];
        b.extend((name.len() as i16).to_le_bytes());
        b.extend(name);
        b.push(topology);
        b.extend(line_width.to_le_bytes());
        b.extend((vertices.len() as i32).to_le_bytes());
        for &(x, y, z, argb, u, v) in vertices {
            b.extend(x.to_le_bytes());
            b.extend(y.to_le_bytes());
            b.extend(z.to_le_bytes());
            b.extend(argb.to_le_bytes());
            b.extend(u.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        b
    }

    #[test]
    fn world_draw_list_meshes_as_java_writes_them() {
        // WorldDrawList.beginMesh("malilib:debug_lines_NO_DEPTH_NO_CULL", LINE_STRIP, 2.5F, 3)
        // with three vertices, then a triangle-list mesh and a zero-vertex mesh.
        let strip = world_mesh(
            "malilib:debug_lines_NO_DEPTH_NO_CULL",
            world_draw::LINE_STRIP,
            2.5,
            &[
                (1.0, 2.0, -3.0, 0x80FF_1020, 0.25, 0.75),
                (-4.5, 5.25, 6.0, 0xFF00_FF00, 0.0, 1.0),
                (7.0, -8.0, 9.5, 0x00FF_FFFF, 0.5, 0.5),
            ],
        );
        // 12 fixed bytes + name bytes + 24 bytes per vertex, as beginMesh checks its room.
        assert_eq!(strip.len(), 12 + 36 + 24 * 3);
        let tris = world_mesh(
            "solid",
            world_draw::TRIANGLES,
            1.0,
            &[
                (0.0, 0.0, -1.0, 0xFFFF_0000, 0.0, 0.0),
                (1.0, 0.0, -1.0, 0xFF00_FF00, 1.0, 0.0),
                (0.0, 1.0, -1.0, 0xFF00_00FF, 0.0, 1.0),
            ],
        );
        let empty = world_mesh("lines", world_draw::LINES, 1.0, &[]);
        assert_eq!(empty.len(), 12 + 5);
        let bytes = [strip, tris, empty].concat();
        assert_eq!(
            world_draw_ops(&java_buffer(&bytes)).unwrap(),
            vec![
                WorldDrawOp::Mesh {
                    pipeline: "malilib:debug_lines_NO_DEPTH_NO_CULL",
                    topology: WorldTopology::LineStrip,
                    line_width: 2.5,
                    uv: WorldUv::None,
                    vertices: vec![
                        WorldVertex {
                            pos: [1.0, 2.0, -3.0],
                            argb: 0x80FF_1020,
                            uv: [0.25, 0.75],
                        },
                        WorldVertex {
                            pos: [-4.5, 5.25, 6.0],
                            argb: 0xFF00_FF00,
                            uv: [0.0, 1.0],
                        },
                        WorldVertex {
                            pos: [7.0, -8.0, 9.5],
                            argb: 0x00FF_FFFF,
                            uv: [0.5, 0.5],
                        },
                    ],
                },
                WorldDrawOp::Mesh {
                    pipeline: "solid",
                    topology: WorldTopology::Triangles,
                    line_width: 1.0,
                    uv: WorldUv::None,
                    vertices: vec![
                        WorldVertex {
                            pos: [0.0, 0.0, -1.0],
                            argb: 0xFFFF_0000,
                            uv: [0.0, 0.0],
                        },
                        WorldVertex {
                            pos: [1.0, 0.0, -1.0],
                            argb: 0xFF00_FF00,
                            uv: [1.0, 0.0],
                        },
                        WorldVertex {
                            pos: [0.0, 1.0, -1.0],
                            argb: 0xFF00_00FF,
                            uv: [0.0, 1.0],
                        },
                    ],
                },
                WorldDrawOp::Mesh {
                    pipeline: "lines",
                    topology: WorldTopology::Lines,
                    line_width: 1.0,
                    uv: WorldUv::None,
                    vertices: Vec::new(),
                },
            ]
        );
        // An empty world draw list: just the header.
        assert!(world_draw_ops(&java_buffer(&[])).unwrap().is_empty());
    }

    /// Builds one WORLD_MESH_UV op the way WorldDrawList.beginMesh(..., uvSpace, texture) writes it.
    fn world_mesh_uv(
        pipeline: &str,
        topology: u8,
        line_width: f32,
        uv_space: u8,
        texture: &str,
        vertices: &[(f32, f32, f32, u32, f32, f32)],
    ) -> Vec<u8> {
        let name = pipeline.as_bytes();
        let tex = texture.as_bytes();
        let mut b = vec![world_draw::WORLD_MESH_UV];
        b.extend((name.len() as i16).to_le_bytes());
        b.extend(name);
        b.push(topology);
        b.extend(line_width.to_le_bytes());
        b.push(uv_space);
        b.extend((tex.len() as i16).to_le_bytes());
        b.extend(tex);
        b.extend((vertices.len() as i32).to_le_bytes());
        for &(x, y, z, argb, u, v) in vertices {
            b.extend(x.to_le_bytes());
            b.extend(y.to_le_bytes());
            b.extend(z.to_le_bytes());
            b.extend(argb.to_le_bytes());
            b.extend(u.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        b
    }

    #[test]
    fn world_draw_list_uv_meshes_round_trip_and_truncate() {
        let verts = [
            (0.0, 0.0, -1.0, 0xFFFF_FFFF, 0.25, 0.5),
            (1.0, 0.0, -1.0, 0xFF00_FF00, 0.5, 0.5),
            (0.0, 1.0, -1.0, 0xFF00_00FF, 0.75, 0.75),
        ];
        let atlas = world_mesh_uv(
            "solid",
            world_draw::TRIANGLES,
            1.0,
            world_draw::UV_ATLAS,
            "",
            &verts,
        );
        // header 15 + name 5 + tex 5? no tex: 15 + 5 + 0 + 24*3
        assert_eq!(atlas.len(), 15 + 5 + 24 * 3);
        let sprite = world_mesh_uv(
            "minihud:light",
            world_draw::TRIANGLES,
            1.0,
            world_draw::UV_SPRITE,
            "minihud:textures/misc/light_level_numbers.png",
            &verts,
        );
        let empty = world_mesh_uv(
            "solid",
            world_draw::TRIANGLES,
            1.0,
            world_draw::UV_ATLAS,
            "",
            &[],
        );
        let bytes = [atlas, sprite, empty].concat();
        let buf = java_buffer(&bytes);
        let ops = world_draw_ops(&buf).unwrap();
        assert_eq!(ops.len(), 3);
        let WorldDrawOp::Mesh {
            pipeline,
            topology,
            line_width,
            uv,
            vertices,
        } = &ops[0]
        else {
            panic!("expected a mesh");
        };
        assert_eq!(*pipeline, "solid");
        assert_eq!(*topology, WorldTopology::Triangles);
        assert_eq!(*line_width, 1.0);
        assert_eq!(*uv, WorldUv::Atlas);
        assert_eq!(vertices.len(), 3);
        assert_eq!(vertices[2].uv, [0.75, 0.75]);
        let WorldDrawOp::Mesh {
            pipeline,
            uv,
            vertices,
            ..
        } = &ops[1]
        else {
            panic!("expected a mesh");
        };
        assert_eq!(*pipeline, "minihud:light");
        assert_eq!(
            *uv,
            WorldUv::Sprite("minihud:textures/misc/light_level_numbers.png")
        );
        assert_eq!(vertices.len(), 3);
        let WorldDrawOp::Mesh { uv, vertices, .. } = &ops[2] else {
            panic!("expected a mesh");
        };
        assert_eq!(*uv, WorldUv::Atlas);
        assert!(vertices.is_empty());
        // Every shorter prefix of a UV mesh is an error, never a panic.
        let mut good = world_mesh_uv(
            "minihud:light",
            world_draw::TRIANGLES,
            1.0,
            world_draw::UV_SPRITE,
            "minihud:textures/misc/light_level_numbers.png",
            &verts[..1],
        );
        for cut in 1..good.len() {
            assert!(
                world_draw_ops(&java_buffer(&good[..cut])).is_err(),
                "cut at {cut}"
            );
        }
        // Unknown UV space bytes (0 and 3) are errors.
        for space in [0u8, 3u8] {
            let mut bad = vec![world_draw::WORLD_MESH_UV];
            bad.extend(5i16.to_le_bytes());
            bad.extend(b"solid");
            bad.push(world_draw::TRIANGLES);
            bad.extend(1.0f32.to_le_bytes());
            bad.push(space);
            bad.extend(0i16.to_le_bytes());
            bad.extend(0i32.to_le_bytes());
            assert!(world_draw_ops(&java_buffer(&bad)).is_err(), "space {space}");
        }
        // Negative texture length and a non-UTF-8 texture id are errors.
        let mut bad = vec![world_draw::WORLD_MESH_UV];
        bad.extend(5i16.to_le_bytes());
        bad.extend(b"solid");
        bad.push(world_draw::TRIANGLES);
        bad.extend(1.0f32.to_le_bytes());
        bad.push(world_draw::UV_SPRITE);
        bad.extend((-1i16).to_le_bytes());
        bad.extend(0i32.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        let mut bad = vec![world_draw::WORLD_MESH_UV];
        bad.extend(5i16.to_le_bytes());
        bad.extend(b"solid");
        bad.push(world_draw::TRIANGLES);
        bad.extend(1.0f32.to_le_bytes());
        bad.push(world_draw::UV_SPRITE);
        bad.extend(2i16.to_le_bytes());
        bad.extend([0xFF, 0xFE]);
        bad.extend(0i32.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // A UV mesh whose vertex count claims more than the buffer holds is an error.
        good.truncate(good.len() - 20);
        assert!(world_draw_ops(&java_buffer(&good)).is_err());
    }

    #[test]
    fn world_draw_list_pipeline_lengths_are_utf8_bytes() {
        // "malilib:tëst": 13 bytes, 12 chars (length is in bytes, like getBytes(UTF_8).length).
        let name = "malilib:tëst";
        assert_eq!(name.len(), 13);
        assert_eq!(name.chars().count(), 12);
        let mesh = world_mesh(name, world_draw::LINES, 2.0, &[]);
        assert_eq!(mesh.len(), 12 + 13);
        assert_eq!(
            world_draw_ops(&java_buffer(&mesh)).unwrap(),
            vec![WorldDrawOp::Mesh {
                pipeline: name,
                topology: WorldTopology::Lines,
                line_width: 2.0,
                uv: WorldUv::None,
                vertices: Vec::new(),
            }]
        );
    }

    #[test]
    fn world_draw_list_truncation_and_bad_fields_are_errors_not_panics() {
        let mesh = world_mesh(
            "lines",
            world_draw::TRIANGLES,
            1.0,
            &[
                (0.0, 0.0, -1.0, 0xFFFF_FFFF, 0.0, 0.0),
                (1.0, 0.0, -1.0, 0xFFFF_FFFF, 1.0, 0.0),
                (0.0, 1.0, -1.0, 0xFFFF_FFFF, 0.0, 1.0),
            ],
        );
        // Any shorter prefix (missing header fields, name bytes, topology, width, count or part of
        // a vertex) is an error, never a panic or a read past `used`.
        for cut in 1..mesh.len() {
            assert!(
                world_draw_ops(&java_buffer(&mesh[..cut])).is_err(),
                "cut at {cut}"
            );
        }
        // Negative name length.
        let mut b = vec![world_draw::WORLD_MESH];
        b.extend((-1i16).to_le_bytes());
        b.push(world_draw::LINES);
        b.extend(1.0f32.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&b)).is_err());
        // Negative vertex count.
        let mut b = vec![world_draw::WORLD_MESH];
        b.extend(5i16.to_le_bytes());
        b.extend(b"lines");
        b.push(world_draw::LINES);
        b.extend(1.0f32.to_le_bytes());
        b.extend((-1i32).to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&b)).is_err());
        // A vertex count past the buffer is rejected before allocating.
        let mut b = vec![world_draw::WORLD_MESH];
        b.extend(5i16.to_le_bytes());
        b.extend(b"lines");
        b.push(world_draw::LINES);
        b.extend(1.0f32.to_le_bytes());
        b.extend(i32::MAX.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&b)).is_err());
        // Non-UTF-8 pipeline name.
        let mut b = vec![world_draw::WORLD_MESH];
        b.extend(2i16.to_le_bytes());
        b.extend([0xFF, 0xFE]);
        b.push(world_draw::LINES);
        b.extend(1.0f32.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&b)).is_err());
        // Unknown topology and unknown op bytes.
        let mut b = vec![world_draw::WORLD_MESH];
        b.extend(5i16.to_le_bytes());
        b.extend(b"lines");
        b.push(3);
        b.extend(1.0f32.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&b)).is_err());
        assert!(world_draw_ops(&java_buffer(&[2])).is_err());
        // A header claiming more than the buffer holds is clamped to the buffer, then the unknown
        // op byte is an error.
        let mut buf = 1_000_000i32.to_le_bytes().to_vec();
        buf.push(4);
        assert!(world_draw_ops(&buf).is_err());
    }

    /// Builds one WORLD_TEXT op the way WorldDrawList.text writes it.
    fn world_text(text: &str, pos: [f32; 3], unit: f32, argb: u32, flags: u8) -> Vec<u8> {
        let bytes = text.as_bytes();
        let mut b = vec![world_draw::WORLD_TEXT];
        for v in pos {
            b.extend(v.to_le_bytes());
        }
        b.extend(unit.to_le_bytes());
        b.extend(argb.to_le_bytes());
        b.push(flags);
        b.extend((bytes.len() as i16).to_le_bytes());
        b.extend(bytes);
        b
    }

    #[test]
    fn world_draw_list_text_round_trips_and_validates() {
        let text = "Hello, world §a✓";
        let op = world_text(
            text,
            [1.5, -2.25, -3.0],
            0.025,
            0x8020_FF10,
            world_draw::TEXT_SHADOW | world_draw::TEXT_SEE_THROUGH | world_draw::TEXT_BACKGROUND,
        );
        assert_eq!(op.len(), 24 + text.len());
        let buf = java_buffer(&op);
        assert_eq!(
            world_draw_ops(&buf).unwrap(),
            vec![WorldDrawOp::Text {
                text,
                pos: [1.5, -2.25, -3.0],
                unit: 0.025,
                argb: 0x8020_FF10,
                flags: 7,
            }]
        );
        // Mixing a mesh and text keeps their order: ops share one buffer and one op cap.
        let mixed = [world_mesh("lines", world_draw::LINES, 1.0, &[]), op.clone()].concat();
        let mixed_buf = java_buffer(&mixed);
        let ops = world_draw_ops(&mixed_buf).unwrap();
        assert!(matches!(
            &ops[0],
            WorldDrawOp::Mesh {
                pipeline: "lines",
                ..
            }
        ));
        assert!(matches!(&ops[1], WorldDrawOp::Text { text: t, .. } if *t == text));
        // Every shorter prefix is an error, never a panic.
        for cut in 1..op.len() {
            assert!(
                world_draw_ops(&java_buffer(&op[..cut])).is_err(),
                "cut at {cut}"
            );
        }
        // Negative text length, non-UTF-8 bytes and unknown flag bits are errors.
        let mut bad = vec![world_draw::WORLD_TEXT];
        for v in [0.0f32, 0.0, 128.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.push(0);
        bad.extend((-1i16).to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        let mut bad = vec![world_draw::WORLD_TEXT];
        for v in [0.0f32, 0.0, 128.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.push(0);
        bad.extend(2i16.to_le_bytes());
        bad.extend([0xFF, 0xFE]);
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        for flag in [8u8, 0x80u8] {
            let bad = world_text("x", [0.0; 3], 0.025, 0xFFFF_FFFF, flag);
            assert!(world_draw_ops(&java_buffer(&bad)).is_err(), "flags {flag}");
        }
        // A length past the buffer is rejected.
        let mut bad = vec![world_draw::WORLD_TEXT];
        for v in [0.0f32, 0.0, 128.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.push(0);
        bad.extend(100i16.to_le_bytes());
        bad.extend(b"short");
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // Empty text is valid.
        let empty = world_text("", [0.0, 0.0, 0.0], 0.025, 0xFFFF_FFFF, 0);
        assert_eq!(
            world_draw_ops(&java_buffer(&empty)).unwrap(),
            vec![WorldDrawOp::Text {
                text: "",
                pos: [0.0; 3],
                unit: 0.025,
                argb: 0xFFFF_FFFF,
                flags: 0,
            }]
        );
    }

    /// Builds one WORLD_TEXT_STYLED op the way WorldDrawList.textStyled writes it.
    fn world_text_styled(
        pos: [f32; 3],
        unit: f32,
        argb: u32,
        bg_argb: u32,
        flags: u8,
        runs: &[(u8, u32, u32, &str)],
    ) -> Vec<u8> {
        let mut b = vec![world_draw::WORLD_TEXT_STYLED];
        for v in pos {
            b.extend(v.to_le_bytes());
        }
        b.extend(unit.to_le_bytes());
        b.extend(argb.to_le_bytes());
        b.extend(bg_argb.to_le_bytes());
        b.push(flags);
        b.extend((runs.len() as i16).to_le_bytes());
        for &(style, rgb, shadow_argb, text) in runs {
            b.push(style);
            b.extend(rgb.to_le_bytes());
            b.extend(shadow_argb.to_le_bytes());
            b.extend((text.len() as i16).to_le_bytes());
            b.extend(text.as_bytes());
        }
        b
    }

    #[test]
    fn world_draw_list_styled_text_round_trips_and_validates() {
        let runs: [(u8, u32, u32, &str); 2] = [
            (
                world_draw::ST_BOLD | world_draw::ST_ITALIC | world_draw::ST_COLOR,
                0x0012_AB34,
                0,
                "Hello ",
            ),
            (
                world_draw::ST_UNDERLINED
                    | world_draw::ST_STRIKETHROUGH
                    | world_draw::ST_OBFUSCATED
                    | world_draw::ST_SHADOW_COLOR,
                0,
                0x8044_5566,
                "wörld ✓",
            ),
        ];
        let flags = world_draw::TEXT_SHADOW | world_draw::TEXT_BACKGROUND;
        let op = world_text_styled(
            [1.5, -2.25, -3.0],
            0.025,
            0x80FF_FFFF,
            0x3F00_0000,
            flags,
            &runs,
        );
        // Header 28 bytes (op included), then 11 + text_len bytes per run.
        assert_eq!(op.len(), 28 + (11 + 6) + (11 + "wörld ✓".len()));
        assert_eq!(op.len(), 28 + 17 + 21);
        let buf = java_buffer(&op);
        assert_eq!(
            world_draw_ops(&buf).unwrap(),
            vec![WorldDrawOp::TextStyled {
                pos: [1.5, -2.25, -3.0],
                unit: 0.025,
                argb: 0x80FF_FFFF,
                bg_argb: 0x3F00_0000,
                flags,
                runs: vec![
                    WorldTextRun {
                        text: "Hello ",
                        bold: true,
                        italic: true,
                        underlined: false,
                        strikethrough: false,
                        obfuscated: false,
                        color: Some(0x0012_AB34),
                        shadow_color: None,
                    },
                    WorldTextRun {
                        text: "wörld ✓",
                        bold: false,
                        italic: false,
                        underlined: true,
                        strikethrough: true,
                        obfuscated: true,
                        color: None,
                        shadow_color: Some(0x8044_5566),
                    },
                ],
            }]
        );
        // Every shorter prefix is an error, never a panic.
        for cut in 1..op.len() {
            assert!(
                world_draw_ops(&java_buffer(&op[..cut])).is_err(),
                "cut at {cut}"
            );
        }
        // Unknown outer flags and unknown style bits are bad ops.
        let bad = world_text_styled([0.0; 3], 0.025, 0xFFFF_FFFF, 0, 8, &[]);
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        let bad = world_text_styled([0.0; 3], 0.025, 0xFFFF_FFFF, 0, 0, &[(0x80, 0, 0, "x")]);
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // Negative run count.
        let mut bad = vec![world_draw::WORLD_TEXT_STYLED];
        for v in [0.0f32, 0.0, 0.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        bad.push(0);
        bad.extend((-1i16).to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // Negative text length.
        let mut bad = vec![world_draw::WORLD_TEXT_STYLED];
        for v in [0.0f32, 0.0, 0.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        bad.push(0);
        bad.extend(1i16.to_le_bytes());
        bad.push(0);
        bad.extend(0u32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        bad.extend((-1i16).to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // Non-UTF-8 run text.
        let mut bad = vec![world_draw::WORLD_TEXT_STYLED];
        for v in [0.0f32, 0.0, 0.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        bad.push(0);
        bad.extend(1i16.to_le_bytes());
        bad.push(0);
        bad.extend(0u32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        bad.extend(2i16.to_le_bytes());
        bad.extend([0xFF, 0xFE]);
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // A run count past the buffer is rejected before allocating.
        let mut bad = vec![world_draw::WORLD_TEXT_STYLED];
        for v in [0.0f32, 0.0, 0.0, 0.025] {
            bad.extend(v.to_le_bytes());
        }
        bad.extend(0xFFFF_FFFFu32.to_le_bytes());
        bad.extend(0u32.to_le_bytes());
        bad.push(0);
        bad.extend(i16::MAX.to_le_bytes());
        assert!(world_draw_ops(&java_buffer(&bad)).is_err());
        // Empty runs are valid, and a styled op may follow a mesh in the same list.
        let empty = world_text_styled([0.0; 3], 0.025, 0xFFFF_FFFF, 0, 0, &[]);
        let mixed = [world_mesh("lines", world_draw::LINES, 1.0, &[]), empty].concat();
        let buf = java_buffer(&mixed);
        let ops = world_draw_ops(&buf).unwrap();
        assert_eq!(ops.len(), 2);
        assert_eq!(
            ops[1],
            WorldDrawOp::TextStyled {
                pos: [0.0; 3],
                unit: 0.025,
                argb: 0xFFFF_FFFF,
                bg_argb: 0,
                flags: 0,
                runs: Vec::new(),
            }
        );
    }

    #[test]
    fn snapshot_fields_land_where_bridge_reads_them() {
        let mut slots = vec![Stack::EMPTY; 41];
        slots[0] = Stack {
            item: 2,
            count: 1,
            max_stack: 0,
            components: 0,
            damage: 7,
            max_damage: 1561,
        };
        let s = Snapshot {
            flags: snap::F_GROUND | snap::F_SPRINT,
            pos: [100.5, 64.0, -200.25],
            old: [100.0, 64.0, -200.0],
            rot: [45.0, 10.0],
            game_time: 123_456,
            day_time: 6000,
            game_mode: 1,
            selected: 3,
            state_id: 17,
            carried: Stack {
                item: 2,
                count: 5,
                max_stack: 0,
                components: 0,
                damage: 3,
                max_damage: 250,
            },
            target: Target {
                kind: 1,
                pos: [1, 2, 3],
                face: 5,
                point: [1.5, 2.5, 3.5],
            },
            entities: 3,
            slots,
            cooldown_tick: 500,
            cooldowns: vec![
                Cooldown {
                    group: "minecraft:ender_pearl".into(),
                    start: 480,
                    end: 500,
                },
                Cooldown {
                    group: "minecraft:pearls".into(),
                    start: 499,
                    end: 540,
                },
            ],
            ..Default::default()
        };
        let mut buf = vec![0u8; 4096];
        assert!(write_snapshot(&mut buf, &s));
        let f64_at = |o: usize| f64::from_le_bytes(buf[o..o + 8].try_into().unwrap());
        let i32_at = |o: usize| i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
        assert_eq!(f64_at(snap::POS + 16), -200.25);
        assert_eq!(f64_at(snap::OLD), 100.0);
        assert_eq!(
            i64::from_le_bytes(buf[snap::TIME..snap::TIME + 8].try_into().unwrap()),
            123_456
        );
        assert_eq!(i32_at(snap::STATE), 17);
        assert_eq!(i32_at(snap::CARRIED + 4), 5);
        assert_eq!(i32_at(snap::CARRIED + 16), 3);
        assert_eq!(i32_at(snap::CARRIED + 20), 250);
        // The fixed header has no overlapping fields: CARRIED 120..144, HIT 144..164, ENTITIES
        // 164..168, HIT_AT 168..192, SLOTS 192..196.
        assert_eq!((snap::CARRIED, snap::HIT), (120, 144));
        assert_eq!((snap::ENTITIES, snap::HIT_AT, snap::SLOTS), (164, 168, 192));
        assert_eq!(
            (
                i32_at(snap::HIT),
                i32_at(snap::HIT + 4),
                i32_at(snap::HIT + 8),
                i32_at(snap::HIT + 12),
                i32_at(snap::HIT + 16)
            ),
            (1, 1, 2, 3, 5)
        );
        assert_eq!(i32_at(snap::ENTITIES), 3);
        assert_eq!((f64_at(snap::HIT_AT), f64_at(snap::HIT_AT + 8)), (1.5, 2.5));
        assert_eq!(f64_at(snap::HIT_AT + 16), 3.5);
        assert_eq!(i32_at(snap::SLOTS), 41);
        assert_eq!(i32_at(snap::SLOTS + 4), 2);
        assert_eq!(i32_at(snap::SLOTS + 4 + 16), 7);
        assert_eq!(i32_at(snap::SLOTS + 4 + 20), 1561);
        assert_eq!(i32_at(snap::SLOTS + 4 + 40 * snap::STACK), -1);
        assert_eq!(snapshot_len(41), snap::SLOTS + 4 + 41 * snap::STACK + 8);
        assert_eq!(snapshot_len(41), 192 + 4 + 41 * 24 + 8);
        assert_eq!(snapshot_len(41), 1188);
        // Cooldowns follow the slots: tick, count, then (short len, group, start, end)*.
        let cd_at = snap::SLOTS + 4 + 41 * snap::STACK;
        assert_eq!(cd_at, 1180);
        assert_eq!(i32_at(cd_at), 500);
        assert_eq!(i32_at(cd_at + 4), 2);
        let entries_at = cd_at + 8;
        assert_eq!(entries_at, 1188);
        let len_at = |at: usize| i16::from_le_bytes(buf[at..at + 2].try_into().unwrap());
        assert_eq!(len_at(entries_at) as usize, 21);
        assert_eq!(
            &buf[entries_at + 2..entries_at + 23],
            "minecraft:ender_pearl".as_bytes()
        );
        assert_eq!(i32_at(entries_at + 23), 480);
        assert_eq!(i32_at(entries_at + 27), 500);
        let second = entries_at + 31;
        assert_eq!(len_at(second) as usize, 16);
        assert_eq!(&buf[second + 2..second + 18], "minecraft:pearls".as_bytes());
        assert_eq!(i32_at(second + 18), 499);
        assert_eq!(i32_at(second + 22), 540);
        assert_eq!(second + 26, 1245);
        // A buffer of only snapshot_len(41) bytes (no room for the cooldowns) and one byte short
        // are both refused without writing anything.
        let mut slots_only = vec![7u8; 1188];
        assert!(!write_snapshot(&mut slots_only, &s));
        assert!(slots_only.iter().all(|&b| b == 7));
        let mut short = vec![7u8; 1244];
        assert!(!write_snapshot(&mut short, &s));
        assert!(short.iter().all(|&b| b == 7));
        assert!(!write_snapshot(&mut [0u8; 100], &s));
    }

    #[test]
    fn snapshot_cooldown_groups_measure_utf8_bytes_and_check_their_bounds() {
        // No cooldowns: only the tick and count after the slots.
        let mut s = Snapshot {
            slots: vec![Stack::EMPTY; 2],
            cooldown_tick: 42,
            ..Default::default()
        };
        let slots_end = snap::SLOTS + 4 + 2 * snap::STACK;
        assert_eq!(snapshot_len(2), slots_end + 8);
        let mut buf = vec![0u8; 256];
        assert!(write_snapshot(&mut buf, &s));
        let i32_at = |buf: &[u8], o: usize| i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
        assert_eq!(i32_at(&buf, slots_end), 42);
        assert_eq!(i32_at(&buf, slots_end + 4), 0);
        // A multi-byte UTF-8 group is measured in bytes, not chars.
        s.cooldowns = vec![Cooldown {
            group: "carpet:é".into(),
            start: -5,
            end: 15,
        }];
        let entry_len = "carpet:é".len();
        assert_eq!(entry_len, 9);
        let total = snapshot_len(2) + 2 + entry_len + 8;
        let mut buf = vec![7u8; total];
        assert!(write_snapshot(&mut buf, &s));
        let at = slots_end + 8;
        assert_eq!(buf[at], 9);
        assert_eq!(buf[at + 1], 0);
        assert_eq!(&buf[at + 2..at + 11], "carpet:é".as_bytes());
        assert_eq!(i32_at(&buf, at + 11), -5);
        assert_eq!(i32_at(&buf, at + 15), 15);
        assert_eq!(at + 19, total);
        // A buffer one byte short is refused without writing anything.
        let mut short = vec![7u8; total - 1];
        assert!(!write_snapshot(&mut short, &s));
        assert!(short.iter().all(|&b| b == 7));
        // A group longer than a short's 32767 bytes is refused.
        s.cooldowns[0].group = "x".repeat(32_768);
        let mut big = vec![0u8; snapshot_len(2) + 2 + 32_768 + 8];
        assert!(!write_snapshot(&mut big, &s));
        s.cooldowns[0].group = "x".repeat(32_767);
        let mut big = vec![7u8; snapshot_len(2) + 2 + 32_767 + 8];
        assert!(write_snapshot(&mut big, &s));
        let mut short = vec![0u8; snapshot_len(2) + 2 + 32_767 + 7];
        assert!(!write_snapshot(&mut short, &s));
    }

    #[test]
    fn snapshot_no_stack_nbt_keeps_the_v1_layout_and_moves_to_version_2() {
        let mut slots = vec![Stack::EMPTY; 41];
        slots[0] = Stack {
            item: 2,
            count: 1,
            max_stack: 0,
            components: 0,
            damage: 7,
            max_damage: 1561,
        };
        let s = Snapshot {
            flags: snap::F_GROUND,
            slots,
            cooldown_tick: 500,
            cooldowns: vec![Cooldown {
                group: "minecraft:ender_pearl".into(),
                start: 480,
                end: 500,
            }],
            ..Default::default()
        };
        let total = snapshot_len(41) + 2 + "minecraft:ender_pearl".len() + 8;
        assert_eq!(snapshot_len(41), 1188);
        let mut buf = vec![0u8; total];
        assert!(write_snapshot(&mut buf, &s));
        let i32_at = |o: usize| i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
        assert_eq!(i32_at(snap::VERSION), snap::FORMAT_VERSION);
        assert_eq!(snap::FORMAT_VERSION, 2);
        assert_eq!(i32_at(snap::FLAGS), snap::F_GROUND as i32);
        assert_eq!(i32_at(snap::FLAGS) & (snap::F_STACK_NBT as i32), 0);
        // Cooldowns still start right after the slot array and end at the buffer end.
        let cd_at = snap::SLOTS + 4 + 41 * snap::STACK;
        assert_eq!(cd_at, 1180);
        assert_eq!(i32_at(cd_at), 500);
        assert_eq!(i32_at(cd_at + 4), 1);
        let entry_at = cd_at + 8;
        assert_eq!(entry_at, 1188);
        assert_eq!(
            i16::from_le_bytes(buf[entry_at..entry_at + 2].try_into().unwrap()) as usize,
            "minecraft:ender_pearl".len()
        );
        assert_eq!(
            &buf[entry_at + 2..entry_at + 2 + "minecraft:ender_pearl".len()],
            b"minecraft:ender_pearl"
        );
        assert_eq!(entry_at + 2 + "minecraft:ender_pearl".len() + 8, total);
    }

    #[test]
    fn snapshot_stack_nbt_tail_round_trips_sparse_entries() {
        let mut slots = vec![Stack::EMPTY; 4];
        slots[0] = Stack {
            item: 2,
            count: 1,
            ..Stack::EMPTY
        };
        let s = Snapshot {
            flags: snap::F_SPRINT,
            slots,
            carried: Stack {
                item: 2,
                count: 5,
                ..Stack::EMPTY
            },
            stack_nbt: vec![
                (0, vec![10, 0, 0, 8, 0, 1, 97, 1]),
                (1, vec![1, 2, 3]),
                (4, vec![9, 8, 7, 6]),
            ],
            cooldown_tick: 9,
            cooldowns: vec![Cooldown {
                group: "g".into(),
                start: 1,
                end: 2,
            }],
            ..Default::default()
        };
        let base = snapshot_len(4);
        let tail = 4 + (4 + 8) + (4 + 3) + (4 + 4);
        let total = base + 2 + 1 + 8 + tail;
        let mut buf = vec![0u8; total];
        assert!(write_snapshot(&mut buf, &s));
        let i32_at = |o: usize| i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
        let u16_at = |o: usize| u16::from_le_bytes(buf[o..o + 2].try_into().unwrap());
        assert_eq!(i32_at(snap::VERSION), 2);
        assert_eq!(
            i32_at(snap::FLAGS),
            (snap::F_SPRINT | snap::F_STACK_NBT) as i32
        );
        let at = base + 2 + 1 + 8;
        assert_eq!(at, 192 + 4 + 4 * 24 + 8 + 11);
        assert_eq!(at, total - tail);
        assert_eq!(i32_at(at), 3);
        let mut off = at + 4;
        for &(index, len, bytes) in &[
            (0u16, 8u16, &[10u8, 0, 0, 8, 0, 1, 97, 1][..]),
            (1, 3, &[1, 2, 3][..]),
            (4, 4, &[9, 8, 7, 6][..]),
        ] {
            assert_eq!(u16_at(off), index);
            assert_eq!(u16_at(off + 2), len);
            assert_eq!(&buf[off + 4..off + 4 + len as usize], bytes);
            off += 4 + len as usize;
        }
        assert_eq!(off, total);
        let mut short = vec![7u8; total - 1];
        assert!(!write_snapshot(&mut short, &s));
        assert!(short.iter().all(|&b| b == 7));
    }

    #[test]
    fn snapshot_stack_nbt_tail_rejects_malformed_entries_without_writing() {
        let base = Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(0, vec![1, 2, 3])],
            ..Default::default()
        };
        let total = snapshot_len(4) + 4 + 4 + 3;
        let mut ok = vec![0u8; total];
        assert!(write_snapshot(&mut ok, &base));
        let mut short = vec![7u8; total - 1];
        assert!(!write_snapshot(&mut short, &base));
        assert!(short.iter().all(|&b| b == 7));
        let reject = |s: &Snapshot| {
            let mut buf = vec![7u8; snapshot_len(4) + 4 + 4 + 4 + 64];
            assert!(!write_snapshot(&mut buf, s));
            assert!(buf.iter().all(|&b| b == 7), "rejected snapshot wrote bytes");
        };
        // Duplicate and out-of-order indices.
        reject(&Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(1, vec![1]), (1, vec![2])],
            ..Default::default()
        });
        reject(&Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(2, vec![1]), (1, vec![2])],
            ..Default::default()
        });
        // Out-of-range index: with 4 slots the last valid index is 4.
        reject(&Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(5, vec![1])],
            ..Default::default()
        });
        // Zero-length NBT and NBT over MAX_STACK_NBT.
        reject(&Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(0, Vec::new())],
            ..Default::default()
        });
        reject(&Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(0, vec![0u8; snap::MAX_STACK_NBT + 1])],
            ..Default::default()
        });
        // The maximum length and the last slot index are accepted.
        let max = Snapshot {
            slots: vec![Stack::EMPTY; 4],
            stack_nbt: vec![(4, vec![7u8; snap::MAX_STACK_NBT])],
            ..Default::default()
        };
        let mut buf = vec![0u8; snapshot_len(4) + 4 + 4 + snap::MAX_STACK_NBT];
        assert!(write_snapshot(&mut buf, &max));
    }

    fn sample_world_snapshot() -> WorldSnapshot {
        use world::*;
        let mut cells = vec![0u16; SECTION_CELLS];
        // A full cube of stone with a water cell and an oak log with a property.
        for i in 0..1024 {
            cells[i] = 1;
        }
        for y in 0..4 {
            for z in 0..4 {
                cells[(y << 8) | (z << 4) | 3] = 2;
            }
        }
        WorldSnapshot {
            sequence: 42,
            origin_x: -32,
            origin_z: 48,
            size_x: 16,
            size_z: 16,
            min_y: -64,
            height: 32,
            logical_height: 32,
            ambient_light: 0.25,
            has_skylight: false,
            has_ceiling: true,
            chunk_mask: 1,
            palette: vec![
                WorldBlock {
                    id: "minecraft:air".into(),
                    properties: vec![],
                    fluid: None,
                    flags: F_AIR | F_SKYLIGHT_DOWN,
                    light_emission: 0,
                    light_block: 0,
                    render_shape: 0,
                    outline: vec![],
                },
                WorldBlock {
                    id: "minecraft:stone".into(),
                    properties: vec![],
                    fluid: None,
                    flags: F_SOLID_RENDER | F_CAN_OCCLUDE | F_FULL_COLLISION,
                    light_emission: 0,
                    light_block: 15,
                    render_shape: 0,
                    outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
                },
                WorldBlock {
                    id: "minecraft:water".into(),
                    properties: vec![("level".into(), "0".into())],
                    fluid: Some(WorldFluid {
                        id: "minecraft:water".into(),
                        amount: 8,
                        source: true,
                        falling: false,
                    }),
                    flags: 0,
                    light_emission: 0,
                    light_block: 1,
                    render_shape: 0,
                    outline: vec![],
                },
                WorldBlock {
                    id: "minecraft:oak_log".into(),
                    properties: vec![("axis".into(), "x".into())],
                    fluid: None,
                    flags: F_SOLID_RENDER | F_FULL_COLLISION,
                    light_emission: 0,
                    light_block: 15,
                    render_shape: 0,
                    outline: vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
                },
            ],
            sections: vec![WorldSection::Cells(cells), WorldSection::Uniform(0)],
            light_sections: vec![
                WorldLightSection::Cells(
                    (0..SECTION_CELLS)
                        .map(|i| if i < 1024 { 0xD3 } else { 0xF0 })
                        .collect(),
                ),
                WorldLightSection::Uniform(0),
            ],
            biome_palette: vec![
                "".into(),
                "minecraft:plains".into(),
                "minecraft:desert".into(),
            ],
            biome_sections: vec![
                WorldBiomeSection::Uniform(1),
                WorldBiomeSection::Cells(
                    (0..BIOME_SECTION_CELLS)
                        .map(|i| if i == 21 { 2 } else { 1 })
                        .collect(),
                ),
            ],
            surface_heights: (0..256).map(|i| i + 60).collect(),
            motion_heights: (0..256).map(|i| i + 61).collect(),
            entity_types: vec![
                WorldEntityType {
                    id: "minecraft:player".into(),
                    width: 0.6,
                    height: 1.8,
                    eye_height: 1.62,
                    category: 7,
                    flags: 0,
                },
                WorldEntityType {
                    id: "minecraft:pig".into(),
                    width: 0.9,
                    height: 0.9,
                    eye_height: 0.765,
                    category: 1,
                    flags: 0,
                },
            ],
            entities: vec![
                WorldEntity {
                    id: 7,
                    kind: "minecraft:player".into(),
                    position: [10.5, 64.0, 80.25],
                    bounds: [10.2, 64.0, 79.95, 10.8, 65.8, 80.55],
                    width: 0.6,
                    height: 1.8,
                    eye_height: 1.62,
                    yaw: 45.0,
                    pitch: -10.0,
                    body_yaw: 40.0,
                    head_yaw: 45.0,
                    health: 20.0,
                    max_health: 20.0,
                    uuid: Some(0x8667_ba71_b85a_4004_af54_457a_9734_eed7),
                    flags: ENT_PLAYER | ENT_LIVING | ENT_SELF | ENT_ALIVE | ENT_HAS_UUID,
                    name: "Tester".into(),
                    name_json: r#"{"text":"Tester","color":"gold"}"#.into(),
                    velocity: [0.25, -0.5, 1.5],
                    pose: 0,
                    absorption: 4.0,
                    vehicle: -1,
                    passengers: vec![42],
                    effects: vec![
                        WorldEffect {
                            id: "minecraft:speed".into(),
                            amplifier: 1,
                            duration: 200,
                            flags: EFFECT_AMBIENT | EFFECT_VISIBLE | EFFECT_SHOW_ICON,
                        },
                        WorldEffect {
                            id: "minecraft:regeneration".into(),
                            amplifier: 0,
                            duration: 100,
                            flags: EFFECT_VISIBLE,
                        },
                    ],
                    equipment: WorldEquipment {
                        mainhand: Some(WorldItemStack {
                            item: "minecraft:diamond_sword".into(),
                            count: 1,
                            components: 0x1234_5679,
                            damage: 5,
                            max_damage: 1561,
                            nbt: Some(vec![10, 0, 0, 0]),
                        }),
                        offhand: Some(WorldItemStack {
                            item: "minecraft:shield".into(),
                            count: 1,
                            components: 0,
                            damage: 0,
                            max_damage: 336,
                            nbt: None,
                        }),
                        feet: None,
                        legs: None,
                        chest: None,
                        head: Some(WorldItemStack {
                            item: "minecraft:diamond_helmet".into(),
                            count: 1,
                            components: 0,
                            damage: 2,
                            max_damage: 363,
                            nbt: None,
                        }),
                    },
                    ..WorldEntity::default()
                },
                WorldEntity {
                    id: 42,
                    kind: "minecraft:pig".into(),
                    position: [-11.0, 64.0, 79.0],
                    bounds: [-11.45, 64.0, 78.55, -10.55, 64.9, 79.45],
                    width: 0.9,
                    height: 0.9,
                    eye_height: 0.765,
                    yaw: 90.0,
                    pitch: 0.0,
                    body_yaw: 90.0,
                    head_yaw: 60.0,
                    health: 10.0,
                    max_health: 10.0,
                    uuid: None,
                    flags: ENT_LIVING | ENT_ALIVE | ENT_ON_GROUND,
                    name: "".into(),
                    name_json: String::new(),
                    velocity: [0.0, -0.0784, 0.0],
                    pose: 1,
                    absorption: 0.0,
                    vehicle: 7,
                    passengers: vec![],
                    effects: vec![],
                    equipment: WorldEquipment::default(),
                    variant: 2,
                    variant2: 1,
                    variant3: 3,
                    color: 4,
                    size: 5,
                    variant_id: "minecraft:cold".into(),
                    owner: Some(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
                    leash_holder: 7,
                    leash_pos: Some([1, 2, 3]),
                    entity_flags: 0xA5,
                    villager_xp: 42,
                },
            ],
            block_entity_types: vec![
                "minecraft:chest".into(),
                "minecraft:sign".into(),
                "minecraft:red_banner".into(),
                "minecraft:mob_spawner".into(),
                "minecraft:command_block".into(),
                "minecraft:beehive".into(),
                "minecraft:lectern".into(),
                "minecraft:potent_sulfur".into(),
            ],
            block_entities: vec![
                WorldBlockEntity {
                    pos: [-20, 64, 50],
                    kind: "minecraft:chest".into(),
                    data: WorldBlockEntityData::Container(WorldContainer {
                        size: 27,
                        items: vec![
                            WorldContainerSlot {
                                slot: 0,
                                stack: WorldItemStack {
                                    item: "minecraft:cobblestone".into(),
                                    count: 12,
                                    components: 0,
                                    damage: 0,
                                    max_damage: 0,
                                    nbt: None,
                                },
                            },
                            WorldContainerSlot {
                                slot: 13,
                                stack: WorldItemStack {
                                    item: "minecraft:diamond_sword".into(),
                                    count: 1,
                                    components: 0x1234_5679,
                                    damage: 7,
                                    max_damage: 1561,
                                    nbt: Some(vec![1, 2, 3, 4, 5]),
                                },
                            },
                        ],
                    }),
                },
                WorldBlockEntity {
                    pos: [-19, 64, 50],
                    kind: "minecraft:sign".into(),
                    data: WorldBlockEntityData::Sign(WorldSign {
                        waxed: true,
                        front: WorldSignSide {
                            lines: ["Front 1".into(), "Front 2".into(), "".into(), "".into()],
                            color: 14,
                            glowing: true,
                        },
                        back: WorldSignSide {
                            lines: ["Back".into(), "".into(), "".into(), "".into()],
                            color: 1,
                            glowing: false,
                        },
                    }),
                },
                WorldBlockEntity {
                    pos: [-18, 64, 50],
                    kind: "minecraft:red_banner".into(),
                    data: WorldBlockEntityData::Banner(WorldBanner {
                        base_color: 14,
                        layers: vec![WorldBannerLayer {
                            pattern: "minecraft:stripe_top".into(),
                            color: 0,
                        }],
                        name: Some("Flag".into()),
                    }),
                },
                WorldBlockEntity {
                    pos: [-17, 64, 50],
                    kind: "minecraft:mob_spawner".into(),
                    data: WorldBlockEntityData::Spawner(WorldSpawner {
                        entity: "minecraft:zombie".into(),
                    }),
                },
                WorldBlockEntity {
                    pos: [-16, 64, 50],
                    kind: "minecraft:command_block".into(),
                    data: WorldBlockEntityData::CommandBlock(WorldCommandBlock {
                        command: "say hi".into(),
                        auto: true,
                        powered: false,
                    }),
                },
                WorldBlockEntity {
                    pos: [-15, 64, 50],
                    kind: "minecraft:beehive".into(),
                    data: WorldBlockEntityData::Beehive(WorldBeehive { occupants: 2 }),
                },
                WorldBlockEntity {
                    pos: [-14, 64, 50],
                    kind: "minecraft:lectern".into(),
                    data: WorldBlockEntityData::Lectern(WorldLectern {
                        page: 3,
                        book: Some(WorldItemStack {
                            item: "minecraft:written_book".into(),
                            count: 1,
                            components: 0,
                            damage: 0,
                            max_damage: 0,
                            nbt: Some(vec![10, 0, 0, 8, 0, 1, 97, 1]),
                        }),
                    }),
                },
                WorldBlockEntity {
                    pos: [-13, 64, 50],
                    kind: "minecraft:potent_sulfur".into(),
                    data: WorldBlockEntityData::RawNbt(vec![10, 0, 0, 0]),
                },
            ],
        }
    }

    #[test]
    fn world_snapshot_round_trips_and_lands_at_java_offsets() {
        use world::*;
        let s = sample_world_snapshot();
        let bytes = encode_world(&s).expect("encodes");
        assert!(bytes.len() < BUFFER_LEN);
        assert_eq!(
            bytes.len(),
            u32::from_le_bytes(bytes[TOTAL_LEN..TOTAL_LEN + 4].try_into().unwrap()) as usize
        );
        let i32_at = |o: usize| i32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let u16_at = |o: usize| u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap());
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        assert_eq!(u32_at(FORMAT_VERSION), 8);
        assert_eq!(
            u64::from_le_bytes(bytes[SEQUENCE..SEQUENCE + 8].try_into().unwrap()),
            42
        );
        assert_eq!((i32_at(ORIGIN_X), i32_at(ORIGIN_Z)), (-32, 48));
        assert_eq!((i32_at(MIN_Y), i32_at(HEIGHT)), (-64, 32));
        assert_eq!(
            f32::from_le_bytes(bytes[AMBIENT_LIGHT..AMBIENT_LIGHT + 4].try_into().unwrap()),
            0.25
        );
        assert_eq!(
            (u16_at(CHUNKS_X), u16_at(CHUNKS_Z), u16_at(SECTION_COUNT_Y)),
            (1, 1, 2)
        );
        assert_eq!((u32_at(CHUNK_MASK), u16_at(PALETTE_COUNT)), (1, 4));
        assert_eq!(
            u16_at(52),
            0,
            "bytes 52..54 (the version 4 chunk mask) are zero padding"
        );
        assert_eq!(
            u32::from_le_bytes(bytes[SECTION_COUNT..SECTION_COUNT + 4].try_into().unwrap()),
            2
        );
        assert_eq!(
            u32::from_le_bytes(
                bytes[HEIGHTMAP_COLUMNS..HEIGHTMAP_COLUMNS + 4]
                    .try_into()
                    .unwrap()
            ),
            256
        );
        assert_eq!(bytes[DIM_FLAGS], DIM_CEILING);
        assert_eq!(i32_at(ENTITY_COUNT), 2);
        assert_eq!(i32_at(ENTITY_TYPE_COUNT), 2);
        assert_eq!(i32_at(BIOME_PALETTE_COUNT), 3);
        assert_eq!(i32_at(BLOCK_ENTITY_TYPE_COUNT), 8);
        assert_eq!(i32_at(BLOCK_ENTITY_COUNT), 8);
        assert_eq!(HEADER, 96);
        // Buffer write takes the same bytes, and a short buffer refuses without writing.
        let mut buf = vec![0u8; BUFFER_LEN.min(bytes.len() + 16)];
        assert!(write_world(&mut buf, &s));
        assert_eq!(&buf[..bytes.len()], &bytes[..]);
        let mut tiny = vec![7u8; 16];
        assert!(!write_world(&mut tiny, &s));
        assert!(tiny.iter().all(|&b| b == 7));
        // Decoding from the buffer (with stale bytes past total_len) yields the same snapshot.
        let mut padded = vec![0xEEu8; bytes.len() + 32];
        assert!(write_world(&mut padded, &s));
        assert_eq!(decode_world(&padded).unwrap(), s);
    }

    #[test]
    fn world_snapshot_decode_rejects_bad_inputs() {
        use world::*;
        let s = sample_world_snapshot();
        let bytes = encode_world(&s).unwrap();
        // A truncated buffer is an error, not a panic, at any cut (header, sections, light, biomes,
        // heights, entities).
        assert!(decode_world(&bytes[..bytes.len() - 1]).is_err());
        for cut in [HEADER - 1, HEADER + 1, bytes.len() / 2, bytes.len() - 50] {
            assert!(
                decode_world(&bytes[..cut]).is_err(),
                "truncated snapshot at {cut} should be rejected"
            );
        }
        // Wrong version (version 7 was the previous format).
        let mut wrong = bytes.clone();
        wrong[FORMAT_VERSION] = 7;
        assert!(decode_world(&wrong).is_err());
        // Chunk mask bits outside the 1×1 chunk grid are rejected on decode and encode.
        let mut bad_mask = bytes.clone();
        bad_mask[CHUNK_MASK..CHUNK_MASK + 4].copy_from_slice(&2u32.to_le_bytes());
        assert!(decode_world(&bad_mask).is_err());
        let mut bad = s.clone();
        bad.chunk_mask = 2;
        assert!(encode_world(&bad).is_none());
        // An empty biome palette is inconsistent.
        let mut no_biomes = bytes.clone();
        no_biomes[BIOME_PALETTE_COUNT..BIOME_PALETTE_COUNT + 4]
            .copy_from_slice(&0u32.to_le_bytes());
        assert!(decode_world(&no_biomes).is_err());
        // Out-of-range palette index in a uniform section.
        let mut bad = s.clone();
        bad.sections[1] = WorldSection::Uniform(4);
        assert!(encode_world(&bad).is_none());
        // Size/heightmap/section mismatches are refused.
        let mut bad = s.clone();
        bad.surface_heights.pop();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.sections.pop();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.palette[0].id = "x".repeat(70_000);
        assert!(encode_world(&bad).is_none());
        // An entity whose kind is missing from the type palette is refused.
        let mut bad = s.clone();
        bad.entities[1].kind = "minecraft:cow".into();
        assert!(encode_world(&bad).is_none());
        // Duplicate entity type ids are refused too.
        let mut bad = s.clone();
        bad.entity_types[1].id = "minecraft:player".into();
        assert!(encode_world(&bad).is_none());
        // A type index past the palette is rejected when decoding. (Without block entities so
        // the last entity is the end of the snapshot and its fields are easy to locate.)
        let mut no_be = s.clone();
        no_be.block_entity_types.clear();
        no_be.block_entities.clear();
        let mut bad_bytes = encode_world(&no_be).unwrap();
        // The last entity's type index precedes its id, position/bounds/f32s/uuid/flags, the
        // `name` and `name_json` strings, the v6/v7 extras (velocity 24, pose 1, absorption 4,
        // vehicle 4, two u16 counts 4, equipment mask 1) and the v8 variant/leash extras.
        let last = &no_be.entities[1];
        let v8_extras = 4 // variant, variant2, variant3, color
            + 2 // size
            + 2
            + last.variant_id.len()
            + 1
            + if last.owner.is_some() { 16 } else { 0 }
            + 4 // leash_holder
            + 1
            + if last.leash_pos.is_some() { 12 } else { 0 }
            + 1 // entity_flags
            + 4; // villager_xp
        let last_entity_type_at = bad_bytes.len()
            - v8_extras
            - 38
            - (2 + last.name_json.len())
            - (2 + last.name.len())
            - 4
            - 16
            - 4 * 9
            - 6 * 8
            - 3 * 8
            - 4;
        bad_bytes[last_entity_type_at..last_entity_type_at + 4]
            .copy_from_slice(&99u32.to_le_bytes());
        assert!(decode_world(&bad_bytes).is_err());
        // RLE sections decode to their expanded cells and round-trip.
        let mut rle = s.clone();
        rle.palette[0].id = "minecraft:air".into();
        let mut cells = vec![0u16; SECTION_CELLS];
        for c in cells.iter_mut().take(1000) {
            *c = 1;
        }
        rle.sections[0] = WorldSection::Cells(cells);
        let encoded = encode_world(&rle).unwrap();
        // The RLE section is ~11 bytes instead of a raw 8193; the rest is header + palette + heights + entities.
        assert!(encoded.len() < 4200, "{}", encoded.len());
        assert_eq!(decode_world(&encoded).unwrap(), rle);
        // Light and biome section validation.
        let mut bad = s.clone();
        bad.light_sections[0] = WorldLightSection::Cells(vec![0; SECTION_CELLS - 1]);
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.biome_sections[0] = WorldBiomeSection::Uniform(3);
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.biome_sections[1] = WorldBiomeSection::Cells(vec![1; BIOME_SECTION_CELLS - 1]);
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.light_sections.pop();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.biome_sections.pop();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.biome_palette.push("x".repeat(70_000));
        assert!(encode_world(&bad).is_none());

        // Block entity validation: payload kind must match a known type, positions must be
        // unique, palette ids must be present and unique, and payload fields in range.
        let mut bad = s.clone();
        bad.block_entities[0].kind = "minecraft:chest".into();
        bad.block_entities[0].data = WorldBlockEntityData::Empty;
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entities[1].pos = bad.block_entities[0].pos;
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entities[0].kind = "minecraft:barrel".into();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entity_types[1] = "minecraft:chest".into();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entity_types[0].clear();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        if let WorldBlockEntityData::Sign(sign) = &mut bad.block_entities[1].data {
            sign.front.color = 16;
        }
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        if let WorldBlockEntityData::Container(c) = &mut bad.block_entities[0].data {
            c.items[1].slot = 0;
        }
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        if let WorldBlockEntityData::Container(c) = &mut bad.block_entities[0].data {
            c.items[0].stack.count = 0;
        }
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        if let WorldBlockEntityData::Container(c) = &mut bad.block_entities[0].data {
            c.size = 0;
        }
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        if let WorldBlockEntityData::Beehive(b) = &mut bad.block_entities[5].data {
            b.occupants = 4;
        }
        assert!(encode_world(&bad).is_none());

        // Truncating anywhere inside the block entity section is rejected.
        for cut in [
            bytes.len() - 1,
            bytes.len() - 5,
            bytes.len() - 20,
            bytes.len() - 45,
            bytes.len() - 58,
        ] {
            assert!(
                decode_world(&bytes[..cut]).is_err(),
                "truncated block entity section at {cut} should be rejected"
            );
        }
    }

    #[test]
    fn world_snapshot_block_entities_round_trip_and_reject_corruption() {
        use world::*;
        let mut s = sample_world_snapshot();
        // A minimal snapshot with one record so the payload bytes can be located exactly.
        s.height = 16;
        s.logical_height = 16;
        s.palette = vec![s.palette[0].clone()];
        s.sections = vec![WorldSection::Uniform(0)];
        s.light_sections = vec![WorldLightSection::Uniform(0xF0)];
        s.biome_palette = vec!["".into()];
        s.biome_sections = vec![WorldBiomeSection::Uniform(0)];
        s.surface_heights = vec![-64; 256];
        s.motion_heights = vec![-64; 256];
        s.entity_types.clear();
        s.entities.clear();
        s.block_entity_types = vec!["minecraft:potent_sulfur".into()];
        s.block_entities = vec![WorldBlockEntity {
            pos: [1, 64, 2],
            kind: "minecraft:potent_sulfur".into(),
            data: WorldBlockEntityData::Empty,
        }];
        let bytes = encode_world(&s).expect("encodes");
        assert_eq!(decode_world(&bytes).unwrap(), s);
        // The single payload is [0, 2] right after the 12-byte pos, 2-byte type, 2-byte len.
        let payload_at = bytes.len() - 2;
        assert_eq!(&bytes[payload_at..], &[BE_KIND_EMPTY, BE_PAYLOAD_VERSION]);
        // Unknown payload kind (9 is the raw-NBT wrapper).
        let mut bad = bytes.clone();
        bad[payload_at] = 10;
        assert!(decode_world(&bad).is_err());
        // Unknown payload version (version 1 was the previous schema).
        let mut bad = bytes.clone();
        bad[payload_at + 1] = 1;
        assert!(decode_world(&bad).is_err());
        let mut bad = bytes.clone();
        bad[payload_at + 1] = 3;
        assert!(decode_world(&bad).is_err());
        // Type index past the palette.
        let type_at = payload_at - 2 - 2;
        let mut bad = bytes.clone();
        bad[type_at..type_at + 2].copy_from_slice(&5u16.to_le_bytes());
        assert!(decode_world(&bad).is_err());
        // Payload length larger than the bytes left / smaller than the payload.
        let len_at = payload_at - 2;
        let mut bad = bytes.clone();
        bad[len_at..len_at + 2].copy_from_slice(&3u16.to_le_bytes());
        assert!(decode_world(&bad).is_err());
        let mut bad = bytes.clone();
        bad[len_at..len_at + 2].copy_from_slice(&1u16.to_le_bytes());
        assert!(decode_world(&bad).is_err());
        // Payload kind disagreeing with a known type id is rejected when decoding.
        let mut chest = s.clone();
        chest.block_entity_types = vec!["minecraft:chest".into()];
        chest.block_entities = vec![WorldBlockEntity {
            pos: [1, 64, 2],
            kind: "minecraft:chest".into(),
            data: WorldBlockEntityData::Sign(WorldSign {
                waxed: false,
                front: WorldSignSide {
                    lines: Default::default(),
                    color: 15,
                    glowing: false,
                },
                back: WorldSignSide {
                    lines: Default::default(),
                    color: 15,
                    glowing: false,
                },
            }),
        }];
        assert!(encode_world(&chest).is_none());
        // Decode: patch a valid Empty-payload record of an unknown type to a known type by
        // reusing a type id of the same byte length ("minecraft:potent_sulfur" is 28 bytes;
        // build one with "minecraft:potent_sulfur" as an unknown type vs a known sign type of
        // a different length is easier by hand-encoding a one-record snapshot below).
        // Duplicate positions and duplicate palette ids are rejected by the decoder.
        let record = &bytes[bytes.len() - 18..];
        let mut dup = bytes.clone();
        dup.extend_from_slice(record);
        let total = dup.len() as u32;
        dup[..4].copy_from_slice(&total.to_le_bytes());
        dup[BLOCK_ENTITY_COUNT..BLOCK_ENTITY_COUNT + 4].copy_from_slice(&2u32.to_le_bytes());
        assert!(decode_world(&dup).is_err());
        // Duplicate type id in the palette: insert a second copy of the type string before the
        // record and bump the palette count.
        let palette_at = bytes.len() - 18 - (2 + "minecraft:potent_sulfur".len());
        let mut dupt = bytes.clone();
        let ty = &bytes[palette_at..bytes.len() - 18];
        dupt.splice(
            palette_at + ty.len()..palette_at + ty.len(),
            ty.iter().copied(),
        );
        let total = dupt.len() as u32;
        dupt[..4].copy_from_slice(&total.to_le_bytes());
        dupt[BLOCK_ENTITY_TYPE_COUNT..BLOCK_ENTITY_TYPE_COUNT + 4]
            .copy_from_slice(&2u32.to_le_bytes());
        assert!(decode_world(&dupt).is_err());
        // Encode rejects duplicate palette ids.
        let mut bad = s.clone();
        bad.block_entity_types
            .push("minecraft:potent_sulfur".into());
        assert!(encode_world(&bad).is_none());
    }

    #[test]
    fn world_snapshot_light_and_biome_modes_round_trip() {
        use world::*;
        let s = sample_world_snapshot();
        let mut snap = s.clone();
        // This test measures the block/light/biome encoding; drop the sample's block entities.
        snap.block_entity_types.clear();
        snap.block_entities.clear();
        snap.height = 48;
        snap.logical_height = 48;
        // 1 chunk × 3 vertical sections.
        snap.sections = vec![
            WorldSection::Uniform(0),
            WorldSection::Uniform(1),
            WorldSection::Uniform(0),
        ];
        let mut rle_light = vec![0xF0u8; SECTION_CELLS];
        for v in rle_light.iter_mut().take(1000) {
            *v = 0xE4;
        }
        let raw_light: Vec<u8> = (0..SECTION_CELLS)
            .map(|i| ((i * 37) & 0xFF) as u8)
            .collect();
        snap.light_sections = vec![
            WorldLightSection::Uniform(0x00),
            WorldLightSection::Cells(rle_light),
            WorldLightSection::Cells(raw_light),
        ];
        snap.surface_heights = vec![-64; 256];
        snap.motion_heights = vec![-63; 256];
        snap.biome_palette = vec![
            "".into(),
            "minecraft:plains".into(),
            "minecraft:ocean".into(),
        ];
        let mut rle_biome = vec![1u16; BIOME_SECTION_CELLS];
        for v in rle_biome.iter_mut().take(16) {
            *v = 2;
        }
        let raw_biome: Vec<u16> = (0..BIOME_SECTION_CELLS)
            .map(|i| if i % 2 == 0 { 1 } else { 2 })
            .collect();
        snap.biome_sections = vec![
            WorldBiomeSection::Uniform(0),
            WorldBiomeSection::Cells(rle_biome),
            WorldBiomeSection::Cells(raw_biome.clone()),
        ];
        let bytes = encode_world(&snap).expect("encodes");
        assert_eq!(decode_world(&bytes).unwrap(), snap);
        // One uniform block section + one uniform light section + one raw light section etc. stay compact.
        assert!(bytes.len() < 8000, "{}", bytes.len());

        // Unknown light section kind is rejected by decode. With a one-entry palette (air, no
        // properties/fluid/outline) and one uniform block section, the light kind sits at
        // HEADER + 26 + 3.
        let mut minimal = snap.clone();
        minimal.height = 16;
        minimal.logical_height = 16;
        minimal.palette = vec![s.palette[0].clone()];
        minimal.sections = vec![WorldSection::Uniform(0)];
        minimal.light_sections = vec![WorldLightSection::Uniform(0xF0)];
        minimal.biome_palette = vec!["".into()];
        minimal.biome_sections = vec![WorldBiomeSection::Uniform(0)];
        minimal.surface_heights = vec![-64; 256];
        minimal.motion_heights = vec![-64; 256];
        minimal.entity_types.clear();
        minimal.entities.clear();
        let mut corrupt = encode_world(&minimal).expect("encodes");
        let light_kind_at = HEADER + 26 + 3;
        assert_eq!(corrupt[light_kind_at], SECTION_UNIFORM);
        corrupt[light_kind_at] = 9;
        assert!(decode_world(&corrupt).is_err());
        // Unknown biome section kind is rejected too: the biome section follows the 2-byte light
        // section and the one-entry (empty string) biome palette.
        let mut corrupt = encode_world(&minimal).expect("encodes");
        let biome_kind_at = light_kind_at + 2 + 2;
        assert_eq!(corrupt[biome_kind_at], SECTION_UNIFORM);
        corrupt[biome_kind_at] = 9;
        assert!(decode_world(&corrupt).is_err());
        // A light RLE section whose runs do not fill 4096 cells is rejected.
        let mut corrupt = encode_world(&minimal).expect("encodes");
        corrupt[light_kind_at] = SECTION_RLE;
        // runs = 1, count = 100, value = 0 (replace the following bytes in a padded copy).
        let mut short = corrupt[..light_kind_at + 1].to_vec();
        short.extend_from_slice(&1u16.to_le_bytes());
        short.extend_from_slice(&100u16.to_le_bytes());
        short.push(0);
        short.extend_from_slice(&[0u8; 8]);
        let total = short.len() as u32;
        short[..4].copy_from_slice(&total.to_le_bytes());
        assert!(decode_world(&short).is_err());
        // Out-of-range biome palette indices never encode.
        let mut bad = snap.clone();
        let mut cells = raw_biome;
        cells[0] = 3;
        bad.biome_sections[2] = WorldBiomeSection::Cells(cells);
        assert!(encode_world(&bad).is_none());
        let mut bad = snap;
        bad.biome_sections[1] = WorldBiomeSection::Cells(vec![1; BIOME_SECTION_CELLS - 1]);
        assert!(encode_world(&bad).is_none());
    }

    #[test]
    fn outbox_select_trade_and_place_recipe_as_java_writes_them() {
        // Outbox.selectTrade: op 5, int item. Outbox.placeRecipe: op 6, int container, int
        // recipe, byte use_max.
        let mut ops = vec![5];
        ops.extend((-3i32).to_le_bytes());
        ops.push(6);
        ops.extend(2i32.to_le_bytes());
        ops.extend(7i32.to_le_bytes());
        ops.push(1);
        ops.push(6);
        ops.extend(0i32.to_le_bytes());
        ops.extend(4i32.to_le_bytes());
        ops.push(0);
        assert_eq!(
            outbox_ops(&java_buffer(&ops)).unwrap(),
            vec![
                OutboxOp::SelectTrade { item: -3 },
                OutboxOp::PlaceRecipe {
                    container: 2,
                    recipe: 7,
                    use_max: true,
                },
                OutboxOp::PlaceRecipe {
                    container: 0,
                    recipe: 4,
                    use_max: false,
                },
            ]
        );
        // use_max must be 0 or 1.
        let mut bad = vec![6];
        bad.extend(0i32.to_le_bytes());
        bad.extend(1i32.to_le_bytes());
        bad.push(2);
        assert!(outbox_ops(&java_buffer(&bad)).is_err());
        // Truncating inside either op is an error.
        for cut in [1usize, 4, 6, 14, 16, 24] {
            assert!(
                outbox_ops(&java_buffer(&ops[..cut])).is_err(),
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn outbox_recipe_book_ops_as_java_writes_them() {
        // Outbox.recipeBookChangeSettings: op 7, int book_type (0..=3), byte open, byte
        // filtering. Outbox.recipeBookSeenRecipe: op 8, int recipe.
        let mut ops = vec![7];
        ops.extend(2i32.to_le_bytes());
        ops.push(1);
        ops.push(0);
        ops.push(8);
        ops.extend(300i32.to_le_bytes());
        ops.push(7);
        ops.extend(0i32.to_le_bytes());
        ops.push(0);
        ops.push(1);
        assert_eq!(ops.len(), 7 + 5 + 7);
        assert_eq!(
            outbox_ops(&java_buffer(&ops)).unwrap(),
            vec![
                OutboxOp::RecipeBookChangeSettings {
                    book_type: 2,
                    open: true,
                    filtering: false,
                },
                OutboxOp::RecipeBookSeenRecipe { recipe: 300 },
                OutboxOp::RecipeBookChangeSettings {
                    book_type: 0,
                    open: false,
                    filtering: true,
                },
            ]
        );
        // book_type must be 0..=3.
        for book_type in [-1i32, 4, i32::MAX] {
            let mut bad = vec![7];
            bad.extend(book_type.to_le_bytes());
            bad.extend([0, 0]);
            assert!(
                outbox_ops(&java_buffer(&bad)).is_err(),
                "book_type {book_type}"
            );
        }
        // open and filtering must be 0 or 1.
        for (open, filtering) in [(2u8, 0u8), (0, 2), (0xFF, 0), (0, 0x80)] {
            let mut bad = vec![7];
            bad.extend(1i32.to_le_bytes());
            bad.push(open);
            bad.push(filtering);
            assert!(
                outbox_ops(&java_buffer(&bad)).is_err(),
                "open {open} filtering {filtering}"
            );
        }
        // Truncating inside either op is an error; an unknown op 9 is rejected too.
        for cut in [1usize, 2, 3, 4, 5, 6, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18] {
            assert!(
                outbox_ops(&java_buffer(&ops[..cut])).is_err(),
                "cut at {cut}"
            );
        }
        assert!(outbox_ops(&java_buffer(&[9])).is_err());
    }

    fn world_with_single_entity(entity: WorldEntity) -> WorldSnapshot {
        let mut s = sample_world_snapshot();
        s.height = 16;
        s.logical_height = 16;
        let air = s.palette[0].clone();
        s.palette = vec![air];
        s.sections = vec![WorldSection::Uniform(0)];
        s.light_sections = vec![WorldLightSection::Uniform(0xF0)];
        s.biome_palette = vec!["".into()];
        s.biome_sections = vec![WorldBiomeSection::Uniform(0)];
        s.surface_heights = vec![-64; 256];
        s.motion_heights = vec![-64; 256];
        s.entities = vec![entity];
        s.block_entity_types.clear();
        s.block_entities.clear();
        s
    }

    fn world_entity_v8_len(e: &WorldEntity) -> usize {
        4 // variant, variant2, variant3, color
            + 2 // size
            + 2
            + e.variant_id.len()
            + 1
            + if e.owner.is_some() { 16 } else { 0 }
            + 4 // leash_holder
            + 1
            + if e.leash_pos.is_some() { 12 } else { 0 }
            + 1 // entity_flags
            + 4 // villager_xp
    }

    #[test]
    fn world_snapshot_v6_entity_extras_and_extended_items_round_trip() {
        use world::*;
        let s = sample_world_snapshot();
        let bytes = encode_world(&s).expect("encodes");
        let got = decode_world(&bytes).expect("decodes");
        assert_eq!(got, s);
        let player = &got.entities[0];
        assert_eq!(player.name, "Tester");
        assert_eq!(player.name_json, r#"{"text":"Tester","color":"gold"}"#);
        assert_eq!(player.velocity, [0.25, -0.5, 1.5]);
        assert_eq!(player.pose, 0);
        assert_eq!(player.absorption, 4.0);
        assert_eq!(player.vehicle, -1);
        assert_eq!(player.passengers, vec![42]);
        assert_eq!(player.effects.len(), 2);
        assert_eq!(player.effects[0].id, "minecraft:speed");
        assert_eq!(player.effects[0].amplifier, 1);
        assert_eq!(player.effects[0].duration, 200);
        assert_eq!(
            player.effects[0].flags,
            EFFECT_AMBIENT | EFFECT_VISIBLE | EFFECT_SHOW_ICON
        );
        assert_eq!(player.effects[1].id, "minecraft:regeneration");
        assert_eq!(player.effects[1].flags, EFFECT_VISIBLE);
        let mainhand = player.equipment.mainhand.as_ref().expect("mainhand");
        assert_eq!(mainhand.item, "minecraft:diamond_sword");
        assert_eq!(mainhand.damage, 5);
        assert_eq!(mainhand.max_damage, 1561);
        assert_eq!(mainhand.nbt.as_deref(), Some(&[10, 0, 0, 0][..]));
        assert_eq!(player.equipment.offhand.as_ref().unwrap().max_damage, 336);
        assert!(player.equipment.feet.is_none());
        assert!(player.equipment.legs.is_none());
        assert!(player.equipment.chest.is_none());
        assert_eq!(
            player.equipment.head.as_ref().unwrap().item,
            "minecraft:diamond_helmet"
        );
        let pig = &got.entities[1];
        assert!(pig.name.is_empty());
        assert!(pig.name_json.is_empty());
        assert_eq!(pig.velocity, [0.0, -0.0784, 0.0]);
        assert_eq!(pig.pose, 1);
        assert_eq!(pig.vehicle, 7);
        assert!(pig.passengers.is_empty());
        assert!(pig.effects.is_empty());
        assert_eq!(pig.equipment, WorldEquipment::default());
        assert_eq!(
            (
                pig.variant,
                pig.variant2,
                pig.variant3,
                pig.color,
                pig.size
            ),
            (2, 1, 3, 4, 5)
        );
        assert_eq!(pig.variant_id, "minecraft:cold");
        assert_eq!(pig.owner, Some(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210));
        assert_eq!((pig.leash_holder, pig.leash_pos), (7, Some([1, 2, 3])));
        assert_eq!((pig.entity_flags, pig.villager_xp), (0xA5, 42));
        // Extended container item record.
        let WorldBlockEntityData::Container(container) = &got.block_entities[0].data else {
            panic!("expected a container");
        };
        assert_eq!(
            container.items[0].stack,
            WorldItemStack {
                item: "minecraft:cobblestone".into(),
                count: 12,
                components: 0,
                damage: 0,
                max_damage: 0,
                nbt: None,
            }
        );
        let sword = &container.items[1].stack;
        assert_eq!((sword.damage, sword.max_damage), (7, 1561));
        assert_eq!(sword.nbt.as_deref(), Some(&[1, 2, 3, 4, 5][..]));
        // Extended lectern book and the raw NBT payload.
        let WorldBlockEntityData::Lectern(lectern) = &got.block_entities[6].data else {
            panic!("expected a lectern");
        };
        assert_eq!(
            lectern.book.as_ref().unwrap().nbt.as_deref(),
            Some(&[10, 0, 0, 8, 0, 1, 97, 1][..])
        );
        let WorldBlockEntityData::RawNbt(nbt) = &got.block_entities[7].data else {
            panic!("expected raw NBT");
        };
        assert_eq!(nbt, &vec![10, 0, 0, 0]);
        assert_eq!(got.block_entities[7].data.kind(), BE_KIND_RAW_NBT);
    }

    #[test]
    fn world_snapshot_v6_rejects_bad_entity_and_item_fields() {
        use world::*;
        let s = sample_world_snapshot();
        let mut bad = s.clone();
        bad.entities[0].pose = 18;
        assert!(encode_world(&bad).is_none());
        // Version 8 fields: leash holder ids below -1 and overlong variant ids are refused.
        let mut bad = s.clone();
        bad.entities[1].leash_holder = -2;
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[1].variant_id = "x".repeat(u16::MAX as usize + 1);
        assert!(encode_world(&bad).is_none());
        // The minimum leash holder (-1) and an empty variant id encode.
        let mut ok = s.clone();
        ok.entities[1].leash_holder = -1;
        ok.entities[1].variant_id.clear();
        ok.entities[1].owner = None;
        ok.entities[1].leash_pos = None;
        ok.entities[1].size = i16::MIN;
        let ok_bytes = encode_world(&ok).expect("minimal v8 entity fields encode");
        assert_eq!(decode_world(&ok_bytes).unwrap(), ok);
        let mut bad = s.clone();
        bad.entities[0].vehicle = -2;
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[0].passengers = vec![-1];
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[0].passengers = vec![42, 42];
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[0].passengers = (0..=MAX_ENTITY_PASSENGERS as i32).collect();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[0].effects[0].flags = 8;
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[0].effects[0].id.clear();
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.entities[0].effects = (0..=MAX_ENTITY_EFFECTS)
            .map(|i| WorldEffect {
                id: format!("minecraft:e{i}"),
                amplifier: 0,
                duration: 1,
                flags: 0,
            })
            .collect();
        assert!(encode_world(&bad).is_none());
        for mutation in 0..4 {
            let mut bad = s.clone();
            let item = bad.entities[0].equipment.mainhand.as_mut().unwrap();
            match mutation {
                0 => item.item.clear(),
                1 => item.count = 0,
                2 => item.damage = -1,
                _ => item.max_damage = -1,
            }
            assert!(encode_world(&bad).is_none(), "mutation {mutation}");
        }
        let mut bad = s.clone();
        bad.entities[0].equipment.mainhand.as_mut().unwrap().nbt =
            Some(vec![0u8; MAX_ITEM_NBT + 1]);
        assert!(encode_world(&bad).is_none());
        for mutation in 0..5 {
            let mut bad = s.clone();
            let WorldBlockEntityData::Container(c) = &mut bad.block_entities[0].data else {
                panic!("expected a container");
            };
            let item = &mut c.items[0].stack;
            match mutation {
                0 => item.item.clear(),
                1 => item.count = 0,
                2 => item.damage = -1,
                3 => item.max_damage = -1,
                _ => item.nbt = Some(vec![0u8; MAX_ITEM_NBT + 1]),
            }
            assert!(encode_world(&bad).is_none(), "mutation {mutation}");
        }
        // RawNbt payload bounds and the known-type kind check.
        let mut bad = s.clone();
        bad.block_entities[6].data = WorldBlockEntityData::RawNbt(Vec::new());
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entities[6].data = WorldBlockEntityData::RawNbt(vec![0; MAX_ITEM_NBT + 1]);
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entities[0].data = WorldBlockEntityData::RawNbt(vec![10, 0, 0, 0]);
        assert!(encode_world(&bad).is_none());
    }

    #[test]
    fn world_snapshot_v6_decode_rejects_bad_extras_and_trailing_bytes() {
        use world::*;
        let base = sample_world_snapshot();
        // The pig has an empty name, no passengers/effects and empty equipment, so its v6 extras
        // sit before the v8 variant/leash fields at the end of the snapshot: pose sits 14 bytes
        // before the v8 fields (absorption 4, vehicle 4, two u16 counts 4 and the equipment mask 1
        // follow it).
        let simple = base.entities[1].clone();
        let v8_len = world_entity_v8_len(&simple);
        let bytes = encode_world(&world_with_single_entity(simple.clone())).unwrap();
        let pose_at = bytes.len() - v8_len - 14;
        assert_eq!(bytes[pose_at], simple.pose);
        let mut bad = bytes.clone();
        bad[pose_at] = 18;
        assert!(decode_world(&bad).is_err());
        let mut ok = bytes.clone();
        ok[pose_at] = 17;
        assert_eq!(decode_world(&ok).unwrap().entities[0].pose, 17);
        // Equipment mask bits above 0x3f are rejected. The equipment mask is the last byte
        // before the v8 fields.
        let mask_at = bytes.len() - v8_len - 1;
        let mut bad = bytes.clone();
        bad[mask_at] = 0x40;
        assert!(decode_world(&bad).is_err());
        // Bad effect flags are rejected. The equipment mask is the last byte before the v8
        // fields and the single effect's flags sit right before it.
        let mut with_effect = simple.clone();
        with_effect.effects = vec![WorldEffect {
            id: "minecraft:speed".into(),
            amplifier: 0,
            duration: 20,
            flags: EFFECT_VISIBLE,
        }];
        let mut effect_bytes = encode_world(&world_with_single_entity(with_effect.clone())).unwrap();
        let effect_mask_at = effect_bytes.len() - world_entity_v8_len(&with_effect) - 1;
        let flags_at = effect_mask_at - 1;
        assert_eq!(effect_bytes[flags_at], EFFECT_VISIBLE);
        effect_bytes[flags_at] = 8;
        assert!(decode_world(&effect_bytes).is_err());
        // Trailing bytes after the last entity are rejected.
        let mut trailing = bytes.clone();
        trailing.push(0);
        let total = trailing.len() as u32;
        trailing[..4].copy_from_slice(&total.to_le_bytes());
        assert!(decode_world(&trailing).is_err());
    }

    #[test]
    fn world_snapshot_v8_entity_variant_owner_leash_and_flags_round_trip() {
        let mut pig = sample_world_snapshot().entities[1].clone();
        pig.name.clear();
        pig.name_json.clear();
        pig.passengers.clear();
        pig.effects.clear();
        pig.equipment = WorldEquipment::default();
        pig.variant = 2;
        pig.variant2 = 1;
        pig.variant3 = 3;
        pig.color = 14;
        pig.size = 300;
        pig.variant_id = "minecraft:cold".into();
        let owner = 0x8667_ba71_b85a_4004_af54_457a_9734_eed7u128;
        pig.owner = Some(owner);
        pig.leash_holder = 7;
        pig.leash_pos = Some([1, -2, 3]);
        pig.entity_flags = 0b1010_0101;
        pig.villager_xp = -7;
        let bytes = encode_world(&world_with_single_entity(pig.clone())).unwrap();
        let got = decode_world(&bytes).unwrap();
        assert_eq!(got.entities[0], pig);
        // The v8 record ends the snapshot with these exact bytes.
        let mut tail = Vec::new();
        tail.push(2);
        tail.push(1);
        tail.push(3);
        tail.push(14);
        put_i16(&mut tail, 300);
        put_str(&mut tail, "minecraft:cold").unwrap();
        tail.push(1);
        put_u64(&mut tail, (owner >> 64) as u64);
        put_u64(&mut tail, owner as u64);
        put_i32(&mut tail, 7);
        tail.push(1);
        put_i32(&mut tail, 1);
        put_i32(&mut tail, -2);
        put_i32(&mut tail, 3);
        tail.push(0b1010_0101);
        put_i32(&mut tail, -7);
        let start = bytes.len() - tail.len();
        assert_eq!(world_entity_v8_len(&pig), tail.len());
        assert_eq!(&bytes[start..], &tail[..]);
        // Absent owner and leash position encode as a single 0 flag each.
        let mut minimal = pig.clone();
        minimal.variant_id.clear();
        minimal.owner = None;
        minimal.leash_holder = -1;
        minimal.leash_pos = None;
        let min_bytes = encode_world(&world_with_single_entity(minimal.clone())).unwrap();
        let min_len = world_entity_v8_len(&minimal);
        let min_start = min_bytes.len() - min_len;
        assert_eq!(
            &min_bytes[min_start..],
            &[
                2, 1, 3, 14, // variant, variant2, variant3, color
                44, 1, // size 300
                0, 0, // empty variant_id
                0, // owner absent
                0xFF, 0xFF, 0xFF, 0xFF, // leash_holder -1
                0, // leash position absent
                0b1010_0101, // entity_flags
                0xF9, 0xFF, 0xFF, 0xFF, // villager_xp -7
            ]
        );
        assert_eq!(decode_world(&min_bytes).unwrap().entities[0], minimal);
        // Decode rejects bad owner_present/leash_pos_present flags and leash holder ids.
        let owner_present_at = start + 4 + 2 + 2 + "minecraft:cold".len();
        assert_eq!(bytes[owner_present_at], 1);
        let mut bad = bytes.clone();
        bad[owner_present_at] = 2;
        assert!(decode_world(&bad).is_err());
        let leash_pos_present_at = owner_present_at + 1 + 16 + 4;
        assert_eq!(bytes[leash_pos_present_at], 1);
        let mut bad = bytes.clone();
        bad[leash_pos_present_at] = 2;
        assert!(decode_world(&bad).is_err());
        let leash_holder_at = owner_present_at + 1 + 16;
        let mut bad = bytes.clone();
        bad[leash_holder_at..leash_holder_at + 4].copy_from_slice(&(-2i32).to_le_bytes());
        assert!(decode_world(&bad).is_err());
    }

    #[test]
    fn world_snapshot_item_and_raw_nbt_payloads_validate() {
        use world::*;
        let raw = WorldBlockEntityData::RawNbt(vec![10, 0, 0, 0]);
        let payload = encode_block_entity_payload(&raw).unwrap();
        assert_eq!(
            payload,
            vec![BE_KIND_RAW_NBT, BE_PAYLOAD_VERSION, 4, 0, 10, 0, 0, 0]
        );
        assert_eq!(decode_block_entity_payload(&payload).unwrap(), raw);
        let max = WorldBlockEntityData::RawNbt(vec![7u8; MAX_ITEM_NBT]);
        let max_payload = encode_block_entity_payload(&max).unwrap();
        assert_eq!(decode_block_entity_payload(&max_payload).unwrap(), max);
        assert!(encode_block_entity_payload(&WorldBlockEntityData::RawNbt(Vec::new())).is_none());
        assert!(
            encode_block_entity_payload(&WorldBlockEntityData::RawNbt(vec![0; MAX_ITEM_NBT + 1]))
                .is_none()
        );
        assert!(decode_block_entity_payload(&[BE_KIND_RAW_NBT, BE_PAYLOAD_VERSION, 0, 0]).is_err());
        // Claimed length 32769 exceeds MAX_ITEM_NBT.
        assert!(
            decode_block_entity_payload(&[BE_KIND_RAW_NBT, BE_PAYLOAD_VERSION, 0x01, 0x80])
                .is_err()
        );
        let mut trailing = payload.clone();
        trailing.push(0);
        assert!(decode_block_entity_payload(&trailing).is_err());

        let container = WorldBlockEntityData::Container(WorldContainer {
            size: 27,
            items: vec![WorldContainerSlot {
                slot: 4,
                stack: WorldItemStack {
                    item: "minecraft:diamond_sword".into(),
                    count: 1,
                    components: 0x1234,
                    damage: 9,
                    max_damage: 1561,
                    nbt: Some(vec![1, 2, 3]),
                },
            }],
        });
        let cpayload = encode_block_entity_payload(&container).unwrap();
        assert_eq!(decode_block_entity_payload(&cpayload).unwrap(), container);
        let nbt_len_at = cpayload.len() - 3 - 2;
        assert_eq!(
            u16::from_le_bytes(cpayload[nbt_len_at..nbt_len_at + 2].try_into().unwrap()),
            3
        );
        let mut too_big = cpayload.clone();
        too_big[nbt_len_at..nbt_len_at + 2]
            .copy_from_slice(&(MAX_ITEM_NBT as u16 + 1).to_le_bytes());
        assert!(decode_block_entity_payload(&too_big).is_err());
        let damage_at = nbt_len_at - 8;
        let mut neg_damage = cpayload.clone();
        neg_damage[damage_at..damage_at + 4].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(decode_block_entity_payload(&neg_damage).is_err());
        let mut neg_max = cpayload.clone();
        neg_max[damage_at + 4..damage_at + 8].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(decode_block_entity_payload(&neg_max).is_err());
        for cut in 2..cpayload.len() {
            assert!(
                decode_block_entity_payload(&cpayload[..cut]).is_err(),
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn world_snapshot_raw_nbt_with_payload_round_trips_and_validates() {
        use world::*;
        let container = WorldBlockEntityData::Container(WorldContainer {
            size: 27,
            items: vec![WorldContainerSlot {
                slot: 0,
                stack: WorldItemStack {
                    item: "minecraft:cobblestone".into(),
                    count: 4,
                    components: 0,
                    damage: 0,
                    max_damage: 0,
                    nbt: None,
                },
            }],
        });
        let raw = vec![
            10, 0, 0, 8, 0, 4, b'N', b'o', b't', b'e', 0, 3, b'r', b'a', b'w', 0,
        ];
        let wrapped = WorldBlockEntityData::RawNbtWithPayload {
            raw: raw.clone(),
            inner: Box::new(container.clone()),
        };
        assert_eq!(wrapped.kind(), BE_KIND_RAW_NBT_WITH_PAYLOAD);
        let payload = encode_block_entity_payload(&wrapped).unwrap();
        let inner_payload = encode_block_entity_payload(&container).unwrap();
        let mut expected = vec![BE_KIND_RAW_NBT_WITH_PAYLOAD, BE_PAYLOAD_VERSION];
        expected.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        expected.extend_from_slice(&raw);
        expected.extend_from_slice(&inner_payload);
        assert_eq!(payload, expected);
        assert_eq!(
            decode_block_entity_payload(&payload).unwrap(),
            wrapped.clone()
        );

        // Bounds and inner kinds when encoding.
        assert!(
            encode_block_entity_payload(&WorldBlockEntityData::RawNbtWithPayload {
                raw: Vec::new(),
                inner: Box::new(container.clone()),
            })
            .is_none()
        );
        assert!(
            encode_block_entity_payload(&WorldBlockEntityData::RawNbtWithPayload {
                raw: vec![0; MAX_ITEM_NBT + 1],
                inner: Box::new(container.clone()),
            })
            .is_none()
        );
        let raw_nbt = WorldBlockEntityData::RawNbt(vec![10, 0, 0, 0]);
        assert!(
            encode_block_entity_payload(&WorldBlockEntityData::RawNbtWithPayload {
                raw: raw.clone(),
                inner: Box::new(raw_nbt.clone()),
            })
            .is_none()
        );
        assert!(
            encode_block_entity_payload(&WorldBlockEntityData::RawNbtWithPayload {
                raw: raw.clone(),
                inner: Box::new(WorldBlockEntityData::RawNbtWithPayload {
                    raw: raw.clone(),
                    inner: Box::new(container.clone()),
                }),
            })
            .is_none()
        );

        // Decoding rejects zero/oversized raw lengths, raw-NBT inners, truncation and trailing bytes.
        let mut bad = payload.clone();
        bad[2..4].copy_from_slice(&0u16.to_le_bytes());
        assert!(decode_block_entity_payload(&bad).is_err());
        let mut bad = payload.clone();
        bad[2..4].copy_from_slice(&(MAX_ITEM_NBT as u16 + 1).to_le_bytes());
        assert!(decode_block_entity_payload(&bad).is_err());
        let inner_at = 4 + raw.len();
        for kind in [BE_KIND_RAW_NBT, BE_KIND_RAW_NBT_WITH_PAYLOAD] {
            let mut bad = payload.clone();
            bad[inner_at] = kind;
            assert!(
                decode_block_entity_payload(&bad).is_err(),
                "inner kind {kind}"
            );
        }
        for cut in 0..payload.len() {
            assert!(
                decode_block_entity_payload(&payload[..cut]).is_err(),
                "cut at {cut}"
            );
        }
        let mut trailing = payload.clone();
        trailing.push(0);
        assert!(decode_block_entity_payload(&trailing).is_err());

        // A chest with a wrapped container round-trips through a world snapshot; wrappers whose
        // inner kind disagrees with the known type are rejected on encode.
        let mut s = sample_world_snapshot();
        s.block_entities[0].data = wrapped.clone();
        let bytes = encode_world(&s).expect("encodes wrapped payload");
        assert_eq!(decode_world(&bytes).unwrap(), s);
        let mut bad = s.clone();
        bad.block_entities[0].data = WorldBlockEntityData::RawNbtWithPayload {
            raw: raw.clone(),
            inner: Box::new(WorldBlockEntityData::Empty),
        };
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        if let WorldBlockEntityData::RawNbtWithPayload { inner, .. } =
            &mut bad.block_entities[0].data
        {
            *inner = Box::new(WorldBlockEntityData::Sign(WorldSign {
                waxed: false,
                front: WorldSignSide {
                    lines: Default::default(),
                    color: 15,
                    glowing: false,
                },
                back: WorldSignSide {
                    lines: Default::default(),
                    color: 15,
                    glowing: false,
                },
            }));
        }
        assert!(encode_world(&bad).is_none());
        let mut bad = s.clone();
        bad.block_entities[0].data = WorldBlockEntityData::RawNbtWithPayload {
            raw: Vec::new(),
            inner: Box::new(container.clone()),
        };
        assert!(encode_world(&bad).is_none());
        // Unknown block entity types accept any wrapper whose inner payload is not raw NBT.
        let mut unknown = s;
        unknown.block_entities[7].data = WorldBlockEntityData::RawNbtWithPayload {
            raw,
            inner: Box::new(WorldBlockEntityData::Empty),
        };
        let bytes = encode_world(&unknown).expect("unknown type accepts an empty inner payload");
        assert_eq!(decode_world(&bytes).unwrap(), unknown);
    }

    fn raw_recipe_options(options: &[&[u8]]) -> Vec<u8> {
        let mut b = Vec::new();
        put_u16(&mut b, options.len() as u16);
        for option in options {
            put_u16(&mut b, option.len() as u16);
            b.extend_from_slice(option);
        }
        b
    }

    #[allow(clippy::too_many_arguments)]
    fn raw_recipe_v2(
        kind: u8,
        width: u8,
        height: u8,
        category: i32,
        group: i32,
        cells: &[Vec<u8>],
        result: &str,
        count: u32,
        requirements: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut b = Vec::new();
        put_i32(&mut b, 1);
        put_i32(&mut b, 5);
        b.push(kind);
        b.push(width);
        b.push(height);
        put_i32(&mut b, category);
        put_i32(&mut b, group);
        put_u16(&mut b, cells.len() as u16);
        for cell in cells {
            b.extend_from_slice(cell);
        }
        put_str(&mut b, result).unwrap();
        put_u32(&mut b, count);
        put_u16(&mut b, requirements.len() as u16);
        for requirement in requirements {
            b.extend_from_slice(requirement);
        }
        b
    }

    fn sample_java_recipes() -> Vec<JavaRecipe> {
        vec![
            JavaRecipe {
                id: 1,
                kind: 0,
                width: 2,
                height: 2,
                category: 3,
                group: 0,
                cells: vec![
                    vec![
                        "minecraft:oak_planks".into(),
                        "minecraft:birch_planks".into(),
                    ],
                    vec![],
                    vec![],
                    vec!["minecraft:stick".into()],
                ],
                result: "minecraft:wooden_pickaxe".into(),
                result_count: 1,
                requirements: vec![
                    vec![
                        "minecraft:oak_planks".into(),
                        "minecraft:birch_planks".into(),
                    ],
                    vec!["minecraft:stick".into()],
                ],
            },
            JavaRecipe {
                id: 2,
                kind: 1,
                width: 0,
                height: 0,
                category: 1,
                group: 3,
                cells: vec![
                    vec![
                        "minecraft:oak_planks".into(),
                        "minecraft:birch_planks".into(),
                    ],
                    vec!["minecraft:stick".into()],
                ],
                result: "minecraft:barrel".into(),
                result_count: 1,
                requirements: vec![],
            },
            JavaRecipe {
                id: 3,
                kind: 2,
                width: 0,
                height: 0,
                category: 12,
                group: 0,
                cells: vec![vec![
                    "minecraft:raw_iron".into(),
                    "minecraft:iron_ore".into(),
                ]],
                result: "minecraft:iron_ingot".into(),
                result_count: 2,
                requirements: vec![vec![
                    "minecraft:raw_iron".into(),
                    "minecraft:iron_ore".into(),
                ]],
            },
        ]
    }

    #[test]
    fn recipe_wire_round_trips_and_rejects_malformed() {
        let recipes = sample_java_recipes();
        let bytes = encode_recipes(&recipes);
        assert_eq!(decode_recipes(&bytes).unwrap(), recipes);
        // Shapes for each kind keep their cells, category, group and requirements.
        let got = decode_recipes(&bytes).unwrap();
        assert_eq!(got[0].cells.len(), 4);
        assert_eq!(got[0].cells[1], Vec::<String>::new());
        assert_eq!(got[0].category, 3);
        assert_eq!(got[0].group, 0);
        assert_eq!(got[0].requirements.len(), 2);
        assert_eq!(got[1].group, 3);
        assert_eq!(got[1].requirements, Vec::<Vec<String>>::new());
        assert_eq!(got[2].category, 12);
        assert_eq!(got[2].result_count, 2);
        // Exact layout of a single furnace recipe.
        let one = encode_recipes(&[JavaRecipe {
            id: 9,
            kind: 2,
            width: 0,
            height: 0,
            category: 4,
            group: 0,
            cells: vec![vec!["a".into()]],
            result: "b".into(),
            result_count: 2,
            requirements: vec![vec!["a".into()]],
        }]);
        assert_eq!(
            one,
            vec![
                1, 0, 0, 0, // recipe count
                9, 0, 0, 0, // id
                2, 0, 0, // kind, width, height
                4, 0, 0, 0, // category
                0, 0, 0, 0, // group
                1, 0, // 1 cell
                1, 0, // 1 option in the cell
                1, 0, b'a', // option "a"
                1, 0, b'b', // result "b"
                2, 0, 0, 0, // result count
                1, 0, // 1 requirement
                1, 0, // 1 option in the requirement
                1, 0, b'a', // option "a"
            ]
        );
        assert!(decode_recipes(&encode_recipes(&[])).unwrap().is_empty());
        for cut in 0..bytes.len() {
            assert!(decode_recipes(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode_recipes(&trailing).is_err());
        let mut negative = (-1i32).to_le_bytes().to_vec();
        negative.extend_from_slice(&[0; 16]);
        assert!(decode_recipes(&negative).is_err());
        let mut huge = i32::MAX.to_le_bytes().to_vec();
        huge.extend_from_slice(&[0; 32]);
        assert!(decode_recipes(&huge).is_err());
        let x: &[u8] = b"x";
        let empty: &[u8] = b"";
        let bad_utf8: &[u8] = &[0xFF, 0xFE];
        let ok_cell = || raw_recipe_options(&[x]);
        let ok_req = || raw_recipe_options(&[x]);
        assert!(decode_recipes(&raw_recipe_v2(3, 0, 0, 3, 0, &[ok_cell()], "b", 1, &[])).is_err());
        assert!(decode_recipes(&raw_recipe_v2(0, 10, 1, 3, 0, &[], "b", 1, &[])).is_err());
        assert!(decode_recipes(&raw_recipe_v2(0, 0, 0, 3, 0, &[], "b", 1, &[])).is_err());
        assert!(
            decode_recipes(&raw_recipe_v2(
                0,
                2,
                2,
                3,
                0,
                &[ok_cell(), ok_cell(), ok_cell()],
                "b",
                1,
                &[]
            ))
            .is_err()
        );
        // A shaped recipe may have an empty cell; non-shaped recipes need at least one.
        assert!(
            decode_recipes(&raw_recipe_v2(
                0,
                1,
                1,
                3,
                0,
                &[raw_recipe_options(&[])],
                "b",
                1,
                &[]
            ))
            .is_ok()
        );
        assert!(decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &[], "b", 1, &[])).is_err());
        // Category 0..=12, group >= 0, result nonempty, count >= 1.
        for category in [-1i32, 13] {
            assert!(
                decode_recipes(&raw_recipe_v2(
                    1,
                    0,
                    0,
                    category,
                    0,
                    &[ok_cell()],
                    "b",
                    1,
                    &[]
                ))
                .is_err(),
                "category {category}"
            );
        }
        assert!(decode_recipes(&raw_recipe_v2(1, 0, 0, 3, -1, &[ok_cell()], "b", 1, &[])).is_err());
        assert!(decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &[ok_cell()], "", 1, &[])).is_err());
        assert!(decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &[ok_cell()], "b", 0, &[])).is_err());
        // Empty option items are rejected in cells and requirements; requirements cannot be empty.
        assert!(
            decode_recipes(&raw_recipe_v2(
                1,
                0,
                0,
                3,
                0,
                &[raw_recipe_options(&[empty])],
                "b",
                1,
                &[]
            ))
            .is_err()
        );
        assert!(
            decode_recipes(&raw_recipe_v2(
                1,
                0,
                0,
                3,
                0,
                &[ok_cell()],
                "b",
                1,
                &[raw_recipe_options(&[])]
            ))
            .is_err()
        );
        assert!(
            decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &[ok_cell()], "b", 1, &[ok_req()])).is_ok()
        );
        // Option counts are capped at 256; cells and requirements at 81 entries.
        let many: Vec<&[u8]> = vec![x; 257];
        assert!(
            decode_recipes(&raw_recipe_v2(
                1,
                0,
                0,
                3,
                0,
                &[raw_recipe_options(&many)],
                "b",
                1,
                &[]
            ))
            .is_err()
        );
        assert!(
            decode_recipes(&raw_recipe_v2(
                1,
                0,
                0,
                3,
                0,
                &[ok_cell()],
                "b",
                1,
                &[raw_recipe_options(&many)]
            ))
            .is_err()
        );
        let cells82: Vec<Vec<u8>> = vec![ok_cell(); 82];
        assert!(decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &cells82, "b", 1, &[])).is_err());
        let reqs82: Vec<Vec<u8>> = vec![ok_req(); 82];
        assert!(
            decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &[ok_cell()], "b", 1, &reqs82)).is_err()
        );
        let cells81: Vec<Vec<u8>> = vec![ok_cell(); 81];
        let reqs81: Vec<Vec<u8>> = vec![ok_req(); 81];
        assert!(
            decode_recipes(&raw_recipe_v2(1, 0, 0, 3, 0, &cells81, "b", 1, &reqs81)).is_ok()
        );
        let max_options: Vec<&[u8]> = vec![x; 256];
        assert!(
            decode_recipes(&raw_recipe_v2(
                1,
                0,
                0,
                3,
                0,
                &[raw_recipe_options(&max_options)],
                "b",
                1,
                &[raw_recipe_options(&max_options)]
            ))
            .is_ok()
        );
        // Non-UTF-8 option bytes.
        assert!(
            decode_recipes(&raw_recipe_v2(
                1,
                0,
                0,
                3,
                0,
                &[raw_recipe_options(&[bad_utf8])],
                "b",
                1,
                &[]
            ))
            .is_err()
        );
    }

    fn creative_tab_bytes(
        header: (&str, &str, &str, &str, u8, u8, u8, u8),
        items: &[(&str, i32, i32, i32, i32)],
    ) -> Vec<u8> {
        let mut b = Vec::new();
        put_str(&mut b, header.0).unwrap();
        put_str(&mut b, header.1).unwrap();
        put_str(&mut b, header.2).unwrap();
        put_str(&mut b, header.3).unwrap();
        b.push(header.4);
        b.push(header.5);
        b.push(header.6);
        b.push(header.7);
        put_i32(&mut b, items.len() as i32);
        for &(item, count, components, damage, max_damage) in items {
            put_str(&mut b, item).unwrap();
            put_i32(&mut b, count);
            put_i32(&mut b, components);
            put_i32(&mut b, damage);
            put_i32(&mut b, max_damage);
        }
        b
    }

    #[test]
    fn creative_tabs_wire_round_trips_and_rejects_malformed() {
        let tabs = vec![
            JavaCreativeTab {
                id: "minecraft:building_blocks".into(),
                title_key: "itemGroup.buildingBlocks".into(),
                title: "Building Blocks".into(),
                icon: "minecraft:bricks".into(),
                row: creative::ROW_TOP,
                column: 0,
                kind: creative::KIND_CATEGORY,
                flags: 0,
                items: vec![
                    JavaCreativeItem {
                        item: "minecraft:cobblestone".into(),
                        count: 64,
                        components: 0,
                        damage: 0,
                        max_damage: 0,
                    },
                    JavaCreativeItem {
                        item: "minecraft:dirt".into(),
                        count: 64,
                        components: 1,
                        damage: 2,
                        max_damage: 3,
                    },
                ],
            },
            JavaCreativeTab {
                id: "minecraft:search".into(),
                title_key: "itemGroup.search".into(),
                title: String::new(),
                icon: "minecraft:compass".into(),
                row: creative::ROW_TOP,
                column: 6,
                kind: creative::KIND_SEARCH,
                flags: creative::FLAG_HIDE_TITLE | creative::FLAG_ALIGNED_RIGHT,
                items: vec![],
            },
            JavaCreativeTab {
                id: "minecraft:op_blocks".into(),
                title_key: "itemGroup.op".into(),
                title: "Operator Utilities".into(),
                icon: "minecraft:command_block".into(),
                row: creative::ROW_BOTTOM,
                column: 5,
                kind: creative::KIND_CATEGORY,
                flags: creative::FLAG_OPERATOR_GATED,
                items: vec![JavaCreativeItem {
                    item: "minecraft:diamond_sword".into(),
                    count: 1,
                    components: 7,
                    damage: 2,
                    max_damage: 1561,
                }],
            },
            JavaCreativeTab {
                id: "minecraft:inventory".into(),
                title_key: "itemGroup.inventory".into(),
                title: String::new(),
                icon: "minecraft:chest".into(),
                row: creative::ROW_BOTTOM,
                column: 6,
                kind: creative::KIND_INVENTORY,
                flags: creative::FLAG_NO_SCROLL | creative::FLAG_ALIGNED_RIGHT,
                items: vec![],
            },
        ];
        assert!(tabs[2].operator_gated());
        let bytes = encode_creative_tabs(&tabs, true).expect("encodes");
        assert_eq!(decode_creative_tabs(&bytes).unwrap(), (true, tabs.clone()));
        let false_bytes = encode_creative_tabs(&tabs, false).unwrap();
        assert_eq!(
            decode_creative_tabs(&false_bytes).unwrap(),
            (false, tabs.clone())
        );
        // Empty feed: version, permissions, zero tabs.
        let empty = encode_creative_tabs(&[], false).unwrap();
        assert_eq!(empty, vec![1, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(decode_creative_tabs(&empty).unwrap(), (false, vec![]));
        // Exact layout of one minimal tab with one item.
        let one = encode_creative_tabs(
            &[JavaCreativeTab {
                id: "a".into(),
                title_key: "k".into(),
                title: String::new(),
                icon: String::new(),
                row: 1,
                column: 8,
                kind: creative::KIND_HOTBAR,
                flags: creative::FLAG_NO_SCROLL,
                items: vec![JavaCreativeItem {
                    item: "i".into(),
                    count: 2,
                    components: 3,
                    damage: 4,
                    max_damage: 5,
                }],
            }],
            true,
        )
        .unwrap();
        assert_eq!(
            one,
            vec![
                1, 0, 0, 0, // version
                1, // has_permissions
                1, 0, 0, 0, // tab count
                1, 0, b'a', // id
                1, 0, b'k', // title_key
                0, 0, // title ""
                0, 0, // icon ""
                1, 8, 2, 4, // row, column, kind HOTBAR, flags NO_SCROLL
                1, 0, 0, 0, // item count
                1, 0, b'i', // item id
                2, 0, 0, 0, // count
                3, 0, 0, 0, // components
                4, 0, 0, 0, // damage
                5, 0, 0, 0, // max_damage
            ]
        );
        // Every shorter prefix is an error, never a panic.
        for cut in 0..bytes.len() {
            assert!(
                decode_creative_tabs(&bytes[..cut]).is_err(),
                "cut at {cut}"
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode_creative_tabs(&trailing).is_err());
        let raw = |version: i32, perm: u8, count: i32, body: &[u8]| -> Vec<u8> {
            let mut b = Vec::new();
            put_i32(&mut b, version);
            b.push(perm);
            put_i32(&mut b, count);
            b.extend_from_slice(body);
            b
        };
        // Wrong version and bad permissions.
        for version in [0i32, 2, -1] {
            let bad = raw(version, 0, 0, &[]);
            assert!(decode_creative_tabs(&bad).is_err(), "version {version}");
        }
        for perm in [2u8, 0xFF] {
            let bad = raw(1, perm, 0, &[]);
            assert!(decode_creative_tabs(&bad).is_err(), "perm {perm}");
        }
        // Tab counts: negative, above 128 and past the buffer.
        for count in [-1i32, 129, i32::MAX] {
            let mut bad = raw(1, 0, count, &[]);
            bad.extend_from_slice(&[0; 64]);
            assert!(decode_creative_tabs(&bad).is_err(), "count {count}");
        }
        let mut two_but_one = raw(1, 0, 2, &creative_tab_bytes(("a", "k", "", "", 0, 0, 0, 0), &[]));
        // A second tab record missing: truncated, or enough bytes for a header but no second tab.
        assert!(decode_creative_tabs(&two_but_one).is_err());
        two_but_one.extend_from_slice(&[0; 24]);
        assert!(decode_creative_tabs(&two_but_one).is_err());
        // Invalid tab fields.
        let bad_tabs: [(&str, &str, &str, &str, u8, u8, u8, u8); 8] = [
            ("", "k", "", "", 0, 0, 0, 0),
            ("a", "", "", "", 0, 0, 0, 0),
            ("a", "k", "", "", 2, 0, 0, 0),
            ("a", "k", "", "", 0, 9, 0, 0),
            ("a", "k", "", "", 0, 0, 4, 0),
            ("a", "k", "", "", 0, 0, 0, 0x10),
            ("a", "k", "", "", 0, 0, 0, 0x80),
            ("a", "k", "", "", 255, 255, 255, 255),
        ];
        for header in bad_tabs {
            let bad = raw(1, 0, 1, &creative_tab_bytes(header, &[]));
            assert!(
                decode_creative_tabs(&bad).is_err(),
                "header {header:?} should be rejected"
            );
        }
        // Invalid item fields: empty id, zero/negative count, negative damage/max damage.
        let bad_items: [(&str, i32, i32, i32, i32); 5] = [
            ("", 1, 0, 0, 0),
            ("i", 0, 0, 0, 0),
            ("i", -1, 0, 0, 0),
            ("i", 1, 0, -1, 0),
            ("i", 1, 0, 0, -1),
        ];
        for item in bad_items {
            let bad = raw(1, 0, 1, &creative_tab_bytes(("a", "k", "", "", 0, 0, 0, 0), &[item]));
            assert!(
                decode_creative_tabs(&bad).is_err(),
                "item {item:?} should be rejected"
            );
        }
        // Encoder rejects the same bounds.
        let valid = tabs[0].clone();
        let mut bad = valid.clone();
        bad.id.clear();
        assert!(encode_creative_tabs(&[bad], false).is_none());
        let mut bad = valid.clone();
        bad.title_key.clear();
        bad.title.clear();
        assert!(encode_creative_tabs(&[bad], false).is_none());
        for (row, column, kind, flags) in [
            (2u8, 0u8, 0u8, 0u8),
            (0, 9, 0, 0),
            (0, 0, 4, 0),
            (0, 0, 0, 0x10),
        ] {
            let mut bad = valid.clone();
            bad.row = row;
            bad.column = column;
            bad.kind = kind;
            bad.flags = flags;
            assert!(
                encode_creative_tabs(&[bad], false).is_none(),
                "bounds {row} {column} {kind} {flags}"
            );
        }
        let mut bad = valid.clone();
        bad.items[0].item.clear();
        assert!(encode_creative_tabs(&[bad], false).is_none());
        for (count, damage, max_damage) in [(0i32, 0i32, 0i32), (-1, 0, 0), (1, -1, 0), (1, 0, -1)] {
            let mut bad = valid.clone();
            bad.items[0].count = count;
            bad.items[0].damage = damage;
            bad.items[0].max_damage = max_damage;
            assert!(
                encode_creative_tabs(&[bad], false).is_none(),
                "item bounds {count} {damage} {max_damage}"
            );
        }
        let mut bad = valid.clone();
        bad.items[0].item = "x".repeat(u16::MAX as usize + 1);
        assert!(encode_creative_tabs(&[bad], false).is_none());
        let too_many_tabs = vec![valid.clone(); creative::MAX_TABS + 1];
        assert!(encode_creative_tabs(&too_many_tabs, false).is_none());
    }

    #[test]
    fn player_list_wire_round_trips_and_rejects_malformed() {
        let entries = vec![
            JavaPlayerInfo {
                uuid: 0x8667_ba71_b85a_4004_af54_457a_9734_eed7,
                name: "Tester".into(),
                display_name_json: r#"{"text":"Tester","color":"gold"}"#.into(),
                game_mode: 0,
                latency: 42,
                listed: true,
                list_order: 0,
                show_hat: true,
            },
            JavaPlayerInfo {
                uuid: 0x2222_2222_3333_4444_5555_6666_6666_6666,
                name: "Spec".into(),
                display_name_json: r#"{"text":"Spec","color":"gray","italic":true}"#.into(),
                game_mode: 3,
                latency: -1,
                listed: false,
                list_order: -7,
                show_hat: false,
            },
        ];
        let bytes = encode_player_list(&entries);
        assert_eq!(decode_player_list(&bytes).unwrap(), entries);
        // Exact layout of one entry.
        let display = r#"{"text":"b"}"#;
        let one_entry = JavaPlayerInfo {
            uuid: (1u128 << 64) | 2,
            name: "a".into(),
            display_name_json: display.into(),
            game_mode: 3,
            latency: 17,
            listed: true,
            list_order: 5,
            show_hat: false,
        };
        let one = encode_player_list(&[one_entry]);
        let mut expected = vec![1, 0, 0, 0]; // count
        expected.extend_from_slice(&1u64.to_le_bytes()); // uuid hi
        expected.extend_from_slice(&2u64.to_le_bytes()); // uuid lo
        expected.extend_from_slice(&[1, 0, b'a']); // name
        expected.extend_from_slice(&(display.len() as u16).to_le_bytes());
        expected.extend_from_slice(display.as_bytes());
        expected.extend_from_slice(&3i32.to_le_bytes()); // game mode
        expected.extend_from_slice(&17i32.to_le_bytes()); // latency
        expected.push(1); // listed
        expected.extend_from_slice(&5i32.to_le_bytes()); // list order
        expected.push(0); // show hat
        assert_eq!(one, expected);
        // An empty list is just the count.
        assert_eq!(encode_player_list(&[]), vec![0, 0, 0, 0]);
        assert!(
            decode_player_list(&encode_player_list(&[]))
                .unwrap()
                .is_empty()
        );
        // Every shorter prefix is an error, never a panic.
        for cut in 0..bytes.len() {
            assert!(decode_player_list(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode_player_list(&trailing).is_err());
        // Counts outside 0..=1024 and counts past the buffer.
        for count in [-1i32, 1025, i32::MAX] {
            let mut bad = count.to_le_bytes().to_vec();
            bad.extend_from_slice(&[0; 64]);
            assert!(decode_player_list(&bad).is_err(), "count {count}");
        }
        let mut huge = 1024i32.to_le_bytes().to_vec();
        huge.extend_from_slice(&[0; 8]);
        assert!(decode_player_list(&huge).is_err());
        // listed and show_hat must be 0 or 1.
        let listed_at = 4 + 16 + (2 + 1) + (2 + display.len()) + 4 + 4;
        assert_eq!(one[listed_at], 1);
        for value in [2u8, 0xFF] {
            let mut bad = one.clone();
            bad[listed_at] = value;
            assert!(decode_player_list(&bad).is_err(), "listed {value}");
            let mut bad = one.clone();
            *bad.last_mut().unwrap() = value;
            assert!(decode_player_list(&bad).is_err(), "show_hat {value}");
        }
        // Names: empty, overlong and non-UTF-8 are rejected; 256 bytes is the cap.
        let raw_entry = |name: &[u8]| -> Vec<u8> {
            let mut b = Vec::new();
            put_i32(&mut b, 1);
            put_u64(&mut b, 7);
            put_u64(&mut b, 9);
            put_u16(&mut b, name.len() as u16);
            b.extend_from_slice(name);
            put_str(&mut b, r#"{"text":"x"}"#).unwrap();
            put_i32(&mut b, 1);
            put_i32(&mut b, 20);
            b.push(1);
            put_i32(&mut b, 3);
            b.push(0);
            b
        };
        assert!(decode_player_list(&raw_entry(b"Ok")).is_ok());
        assert!(decode_player_list(&raw_entry(b"")).is_err());
        assert!(decode_player_list(&raw_entry(&[0xFF, 0xFE])).is_err());
        assert!(decode_player_list(&raw_entry(&[b'a'; MAX_PLAYER_NAME])).is_ok());
        assert!(decode_player_list(&raw_entry(&[b'a'; MAX_PLAYER_NAME + 1])).is_err());
    }

    #[test]
    #[should_panic(expected = "above 1024")]
    fn player_list_encode_refuses_more_than_the_cap() {
        let entry = JavaPlayerInfo {
            uuid: 1,
            name: "a".into(),
            display_name_json: String::new(),
            game_mode: 0,
            latency: 0,
            listed: true,
            list_order: 0,
            show_hat: true,
        };
        encode_player_list(&vec![entry; MAX_PLAYER_LIST + 1]);
    }

    #[test]
    #[should_panic(expected = "empty or longer")]
    fn player_list_encode_refuses_an_empty_name() {
        encode_player_list(&[JavaPlayerInfo {
            uuid: 1,
            name: String::new(),
            display_name_json: String::new(),
            game_mode: 0,
            latency: 0,
            listed: true,
            list_order: 0,
            show_hat: true,
        }]);
    }

    #[test]
    fn recipe_book_settings_wire_round_trips_and_rejects_malformed() {
        let books = [(true, false), (false, true), (true, true), (false, false)];
        let bytes = encode_recipe_book_settings(&books);
        assert_eq!(bytes, vec![1, 0, 0, 1, 1, 1, 0, 0]);
        assert_eq!(decode_recipe_book_settings(&bytes).unwrap(), books);
        let none = [(false, false); 4];
        assert_eq!(encode_recipe_book_settings(&none), vec![0; 8]);
        assert_eq!(
            decode_recipe_book_settings(&encode_recipe_book_settings(&none)).unwrap(),
            none
        );
        // Wrong lengths (shorter and longer).
        for len in [0usize, 1, 7, 9, 16] {
            let mut bad = bytes.clone();
            bad.resize(len, 0);
            assert!(decode_recipe_book_settings(&bad).is_err(), "len {len}");
        }
        // Every byte must be 0 or 1.
        for i in 0..8 {
            for value in [2u8, 0xFF] {
                let mut bad = bytes.clone();
                bad[i] = value;
                assert!(
                    decode_recipe_book_settings(&bad).is_err(),
                    "byte {i} {value}"
                );
            }
        }
    }

    fn sample_ghost_recipe() -> JavaRecipe {
        JavaRecipe {
            id: 7,
            kind: 0,
            width: 1,
            height: 1,
            category: 3,
            group: 0,
            cells: vec![vec!["minecraft:cobblestone".into()]],
            result: "minecraft:dirt".into(),
            result_count: 2,
            requirements: vec![vec!["minecraft:cobblestone".into()]],
        }
    }

    #[test]
    fn ghost_recipe_wire_round_trips_and_rejects_malformed() {
        let shaped = sample_ghost_recipe();
        let bytes = encode_ghost_recipe(0, &shaped).unwrap();
        // Exact layout: int container, int id, then the single recipe body after the id
        // (no outer count).
        let recipe_bytes = encode_recipes(std::slice::from_ref(&shaped));
        assert_eq!(&recipe_bytes[..4], &1i32.to_le_bytes());
        let mut from_recipes = 0i32.to_le_bytes().to_vec();
        from_recipes.extend_from_slice(&recipe_bytes[4..]);
        assert_eq!(bytes, from_recipes);
        let cobble = b"minecraft:cobblestone";
        let result = b"minecraft:dirt";
        let mut exact = 0i32.to_le_bytes().to_vec(); // container
        exact.extend_from_slice(&7i32.to_le_bytes()); // id
        exact.extend_from_slice(&[0, 1, 1]); // kind 0, width 1, height 1
        exact.extend_from_slice(&3i32.to_le_bytes()); // category
        exact.extend_from_slice(&0i32.to_le_bytes()); // group
        exact.extend_from_slice(&1u16.to_le_bytes()); // cell count
        exact.extend_from_slice(&1u16.to_le_bytes()); // cell option count
        exact.extend_from_slice(&(cobble.len() as u16).to_le_bytes());
        exact.extend_from_slice(cobble);
        exact.extend_from_slice(&(result.len() as u16).to_le_bytes());
        exact.extend_from_slice(result);
        exact.extend_from_slice(&2u32.to_le_bytes()); // result count
        exact.extend_from_slice(&1u16.to_le_bytes()); // requirement count
        exact.extend_from_slice(&1u16.to_le_bytes()); // requirement option count
        exact.extend_from_slice(&(cobble.len() as u16).to_le_bytes());
        exact.extend_from_slice(cobble);
        assert_eq!(bytes, exact);
        assert_eq!(decode_ghost_recipe(&bytes).unwrap(), (0, shaped.clone()));
        assert_eq!(
            decode_ghost_recipe(&encode_ghost_recipe(-5, &shaped).unwrap()).unwrap(),
            (-5, shaped.clone())
        );
        // Shapeless and furnace recipes round-trip too, with multiple options.
        for recipe in [
            JavaRecipe {
                id: 8,
                kind: 1,
                width: 0,
                height: 0,
                category: 1,
                group: 2,
                cells: vec![
                    vec!["minecraft:oak_planks".into(), "minecraft:birch_planks".into()],
                    vec!["minecraft:stick".into()],
                ],
                result: "minecraft:barrel".into(),
                result_count: 1,
                requirements: vec![vec!["minecraft:oak_planks".into()]],
            },
            JavaRecipe {
                id: 9,
                kind: 2,
                width: 0,
                height: 0,
                category: 4,
                group: 0,
                cells: vec![vec!["minecraft:raw_iron".into(), "minecraft:iron_ore".into()]],
                result: "minecraft:iron_ingot".into(),
                result_count: 3,
                requirements: vec![],
            },
        ] {
            let b = encode_ghost_recipe(3, &recipe).unwrap();
            assert_eq!(decode_ghost_recipe(&b).unwrap(), (3, recipe));
        }
        // Every shorter prefix is an error, never a panic.
        for cut in 0..bytes.len() {
            assert!(decode_ghost_recipe(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode_ghost_recipe(&trailing).is_err());
        // Invalid recipes are not encoded.
        let small = shaped.clone();
        let many: Vec<String> = vec!["minecraft:stone".into(); 257];
        let mut bads: Vec<JavaRecipe> = Vec::new();
        let mut bad = small.clone();
        bad.kind = 3;
        bads.push(bad);
        let mut bad = small.clone();
        bad.width = 10;
        bads.push(bad);
        let mut bad = small.clone();
        bad.height = 10;
        bads.push(bad);
        let mut bad = small.clone();
        bad.width = 0;
        bads.push(bad);
        let mut bad = small.clone();
        bad.category = 13;
        bads.push(bad);
        let mut bad = small.clone();
        bad.category = -1;
        bads.push(bad);
        let mut bad = small.clone();
        bad.group = -1;
        bads.push(bad);
        let mut bad = small.clone();
        bad.cells = vec![vec!["a".into()], vec!["b".into()]];
        bads.push(bad);
        let mut bad = small.clone();
        bad.cells = vec![]; // shaped empty grid already fails width; also empty cells
        bad.kind = 1;
        bad.width = 0;
        bad.height = 0;
        bads.push(bad); // shapeless with no cells
        let mut bad = small.clone();
        bad.cells = vec![vec![]]; // one empty cell is fine for shaped; test empty option item instead
        bad.cells = vec![vec![String::new()]];
        bads.push(bad);
        let mut bad = small.clone();
        bad.cells = vec![many.clone()];
        bads.push(bad);
        let mut bad = small.clone();
        bad.requirements = vec![vec![]];
        bads.push(bad);
        let mut bad = small.clone();
        bad.requirements = vec![many.clone()];
        bads.push(bad);
        let mut bad = small.clone();
        bad.requirements = vec![vec!["x".into()]; 82];
        bads.push(bad);
        let mut bad = small.clone();
        bad.cells = vec![vec!["x".into()]; 82];
        bad.kind = 1;
        bad.width = 0;
        bad.height = 0;
        bads.push(bad);
        let mut bad = small.clone();
        bad.result.clear();
        bads.push(bad);
        let mut bad = small.clone();
        bad.result_count = 0;
        bads.push(bad);
        let mut bad = small.clone();
        bad.result = "x".repeat(u16::MAX as usize + 1);
        bads.push(bad);
        for (i, bad) in bads.iter().enumerate() {
            assert!(
                encode_ghost_recipe(0, bad).is_none(),
                "invalid recipe {i} encoded: {bad:?}"
            );
        }
        // A shaped recipe with one empty cell and no requirements is valid.
        let mut empty_cell = small.clone();
        empty_cell.width = 2;
        empty_cell.height = 1;
        empty_cell.cells = vec![vec![], vec!["minecraft:stick".into()]];
        empty_cell.requirements.clear();
        let b = encode_ghost_recipe(0, &empty_cell).unwrap();
        assert_eq!(decode_ghost_recipe(&b).unwrap(), (0, empty_cell));
        // Decoding rejects the same violations.
        let x: &[u8] = b"x";
        let bad_utf8: &[u8] = &[0xFF, 0xFE];
        let ok_cell = || raw_recipe_options(&[x]);
        #[allow(clippy::too_many_arguments)]
        let raw = |kind: u8,
                   width: u8,
                   height: u8,
                   category: i32,
                   group: i32,
                   cells: &[Vec<u8>],
                   result: &str,
                   count: u32,
                   reqs: &[Vec<u8>]|
         -> Vec<u8> {
            let recipe = raw_recipe_v2(
                kind, width, height, category, group, cells, result, count, reqs,
            );
            let mut b = 0i32.to_le_bytes().to_vec(); // container
            b.extend_from_slice(&recipe[4..]);
            b
        };
        assert!(decode_ghost_recipe(&raw(3, 0, 0, 3, 0, &[ok_cell()], "b", 1, &[])).is_err());
        assert!(decode_ghost_recipe(&raw(0, 10, 1, 3, 0, &[], "b", 1, &[])).is_err());
        assert!(decode_ghost_recipe(&raw(0, 0, 0, 3, 0, &[], "b", 1, &[])).is_err());
        assert!(
            decode_ghost_recipe(&raw(
                0,
                2,
                2,
                3,
                0,
                &[ok_cell(), ok_cell(), ok_cell()],
                "b",
                1,
                &[]
            ))
            .is_err()
        );
        assert!(decode_ghost_recipe(&raw(1, 0, 0, 3, 0, &[], "b", 1, &[])).is_err());
        assert!(decode_ghost_recipe(&raw(1, 0, 0, 13, 0, &[ok_cell()], "b", 1, &[])).is_err());
        assert!(decode_ghost_recipe(&raw(1, 0, 0, 3, -1, &[ok_cell()], "b", 1, &[])).is_err());
        assert!(decode_ghost_recipe(&raw(1, 0, 0, 3, 0, &[ok_cell()], "", 1, &[])).is_err());
        assert!(decode_ghost_recipe(&raw(1, 0, 0, 3, 0, &[ok_cell()], "b", 0, &[])).is_err());
        assert!(
            decode_ghost_recipe(&raw(1, 0, 0, 3, 0, &[ok_cell()], "b", 1, &[raw_recipe_options(&[])]))
                .is_err()
        );
        assert!(decode_ghost_recipe(&raw(1, 0, 0, 3, 0, &[ok_cell()], "b", 1, &[])).is_ok());
        // Non-UTF-8 option bytes.
        assert!(
            decode_ghost_recipe(&raw(
                1,
                0,
                0,
                3,
                0,
                &[raw_recipe_options(&[bad_utf8])],
                "b",
                1,
                &[]
            ))
            .is_err()
        );
    }

    #[test]
    fn recipe_encode_accepts_empty_cells_and_requirements() {
        let mut shaped = sample_ghost_recipe();
        shaped.requirements.clear();
        shaped.cells = vec![vec![]];
        let bytes = encode_recipes(&[shaped.clone()]);
        assert_eq!(decode_recipes(&bytes).unwrap(), vec![shaped]);
        let mut furnace = sample_ghost_recipe();
        furnace.kind = 2;
        furnace.width = 0;
        furnace.height = 0;
        furnace.cells = vec![vec!["minecraft:raw_iron".into()]];
        furnace.requirements.clear();
        let bytes = encode_recipes(&[furnace.clone()]);
        assert_eq!(decode_recipes(&bytes).unwrap(), vec![furnace]);
        // Shapeless recipes may keep meaningful multi-option cells and groups.
        let shapeless = JavaRecipe {
            id: 12,
            kind: 1,
            width: 0,
            height: 0,
            category: 10,
            group: 7,
            cells: vec![
                vec!["minecraft:stone".into(), "minecraft:cobblestone".into()],
                vec!["minecraft:stick".into()],
            ],
            result: "minecraft:stonecutter".into(),
            result_count: 1,
            requirements: vec![vec!["minecraft:stone".into(), "minecraft:cobblestone".into()]],
        };
        let bytes = encode_recipes(&[shapeless.clone()]);
        assert_eq!(decode_recipes(&bytes).unwrap(), vec![shapeless]);
    }

    #[test]
    fn merchant_offers_wire_round_trip_and_reject_malformed() {
        let offers = vec![
            JavaMerchantOffer {
                cost_a_item: "minecraft:emerald".into(),
                cost_a_count: 3,
                cost_b_item: Some("minecraft:wheat".into()),
                cost_b_count: 10,
                result_item: "minecraft:bread".into(),
                result_count: 2,
                uses: 1,
                max_uses: 12,
                reward_exp: true,
                special_price_diff: -5,
                demand: 3,
                price_multiplier: 0.05,
                xp: 2,
            },
            JavaMerchantOffer {
                cost_a_item: "minecraft:emerald".into(),
                cost_a_count: 1,
                cost_b_item: None,
                cost_b_count: 0,
                result_item: "minecraft:cooked_beef".into(),
                result_count: 1,
                uses: 0,
                max_uses: 0,
                reward_exp: false,
                special_price_diff: 0,
                demand: 0,
                price_multiplier: 1.0,
                xp: 0,
            },
        ];
        let bytes = encode_merchant_offers(&offers);
        assert_eq!(decode_merchant_offers(&bytes).unwrap(), offers);
        // Exact layout of one minimal offer without a second cost.
        let one = encode_merchant_offers(&[JavaMerchantOffer {
            cost_a_item: "a".into(),
            cost_a_count: 1,
            cost_b_item: None,
            cost_b_count: 0,
            result_item: "b".into(),
            result_count: 2,
            uses: 0,
            max_uses: 4,
            reward_exp: false,
            special_price_diff: 0,
            demand: 0,
            price_multiplier: 1.0,
            xp: 0,
        }]);
        assert_eq!(
            one,
            vec![
                1, 0, 0, 0, // count
                1, 0, b'a', // cost A item
                1, 0, 0, 0, // cost A count
                0, // no cost B
                1, 0, b'b', // result item
                2, 0, 0, 0, // result count
                0, 0, 0, 0, // uses
                4, 0, 0, 0, // max uses
                0, // reward exp
                0, 0, 0, 0, // special price diff
                0, 0, 0, 0, // demand
                0, 0, 128, 63, // price multiplier 1.0
                0, 0, 0, 0, // xp
            ]
        );
        assert!(
            decode_merchant_offers(&encode_merchant_offers(&[]))
                .unwrap()
                .is_empty()
        );
        for cut in 0..bytes.len() {
            assert!(
                decode_merchant_offers(&bytes[..cut]).is_err(),
                "cut at {cut}"
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode_merchant_offers(&trailing).is_err());
        let mut negative = (-1i32).to_le_bytes().to_vec();
        negative.extend_from_slice(&[0; 40]);
        assert!(decode_merchant_offers(&negative).is_err());
        let mut huge = i32::MAX.to_le_bytes().to_vec();
        huge.extend_from_slice(&[0; 64]);
        assert!(decode_merchant_offers(&huge).is_err());

        #[allow(clippy::too_many_arguments)]
        fn raw_offer(
            cost_a: &[u8],
            cost_a_count: i32,
            has_b: u8,
            cost_b: Option<(&[u8], i32)>,
            result: &[u8],
            result_count: i32,
            uses: i32,
            max_uses: i32,
            reward_exp: u8,
            special: i32,
            demand: i32,
            price_multiplier: f32,
            xp: i32,
        ) -> Vec<u8> {
            let mut b = Vec::new();
            put_i32(&mut b, 1);
            put_u16(&mut b, cost_a.len() as u16);
            b.extend_from_slice(cost_a);
            put_i32(&mut b, cost_a_count);
            b.push(has_b);
            if let Some((item, count)) = cost_b {
                put_u16(&mut b, item.len() as u16);
                b.extend_from_slice(item);
                put_i32(&mut b, count);
            }
            put_u16(&mut b, result.len() as u16);
            b.extend_from_slice(result);
            put_i32(&mut b, result_count);
            put_i32(&mut b, uses);
            put_i32(&mut b, max_uses);
            b.push(reward_exp);
            put_i32(&mut b, special);
            put_i32(&mut b, demand);
            put_f32(&mut b, price_multiplier);
            put_i32(&mut b, xp);
            b
        }
        let ok = raw_offer(b"a", 1, 0, None, b"b", 1, 0, 4, 0, 0, 0, 1.0, 0);
        assert_eq!(decode_merchant_offers(&ok).unwrap().len(), 1);
        let bad = raw_offer(b"a", 1, 1, Some((b"c", 2)), b"b", 1, 0, 4, 0, 0, 0, 1.0, 0);
        assert_eq!(decode_merchant_offers(&bad).unwrap()[0].cost_b_count, 2);
        assert!(
            decode_merchant_offers(&raw_offer(b"", 1, 0, None, b"b", 1, 0, 4, 0, 0, 0, 1.0, 0))
                .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(b"a", 0, 0, None, b"b", 1, 0, 4, 0, 0, 0, 1.0, 0))
                .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(b"a", 1, 2, None, b"b", 1, 0, 4, 0, 0, 0, 1.0, 0))
                .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(
                b"a",
                1,
                1,
                Some((b"", 1)),
                b"b",
                1,
                0,
                4,
                0,
                0,
                0,
                1.0,
                0
            ))
            .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(
                b"a",
                1,
                1,
                Some((b"c", 0)),
                b"b",
                1,
                0,
                4,
                0,
                0,
                0,
                1.0,
                0
            ))
            .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(b"a", 1, 0, None, b"", 1, 0, 4, 0, 0, 0, 1.0, 0))
                .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(b"a", 1, 0, None, b"b", 0, 0, 4, 0, 0, 0, 1.0, 0))
                .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(
                b"a", 1, 0, None, b"b", 1, 0, -1, 0, 0, 0, 1.0, 0
            ))
            .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(b"a", 1, 0, None, b"b", 1, 0, 4, 2, 0, 0, 1.0, 0))
                .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(
                b"a",
                1,
                0,
                None,
                b"b",
                1,
                0,
                4,
                0,
                0,
                0,
                f32::NAN,
                0
            ))
            .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(
                b"a",
                1,
                0,
                None,
                b"b",
                1,
                0,
                4,
                0,
                0,
                0,
                f32::INFINITY,
                0
            ))
            .is_err()
        );
        assert!(
            decode_merchant_offers(&raw_offer(
                &[0xFF],
                1,
                0,
                None,
                b"b",
                1,
                0,
                4,
                0,
                0,
                0,
                1.0,
                0
            ))
            .is_err()
        );
    }

    #[test]
    fn block_model_wire_round_trips_and_rejects_malformed() {
        assert_eq!(block_model_key("minecraft:stone", &[]), "minecraft:stone");
        assert_eq!(
            block_model_key("minecraft:oak_log", &[("axis".into(), "x".into())]),
            "minecraft:oak_log[axis=x]"
        );
        assert_eq!(
            block_model_key(
                "minecraft:oak_log",
                &[
                    ("axis".into(), "x".into()),
                    ("waterlogged".into(), "false".into())
                ]
            ),
            "minecraft:oak_log[axis=x,waterlogged=false]"
        );
        let quad_a = JavaModelQuad {
            sprite: "minecraft:block/oak_log".into(),
            tint_index: -1,
            cull: 2,
            facing: 0,
            shade: true,
            ambient_occlusion: true,
            block_light: 0,
            sky_light: 0,
            color: 0,
            positions: [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            uv: [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        };
        let quad_b = JavaModelQuad {
            sprite: "minecraft:block/stone".into(),
            tint_index: 127,
            cull: -1,
            facing: 5,
            shade: false,
            ambient_occlusion: false,
            block_light: 7,
            sky_light: 13,
            color: 0x80FF_00FFu32 as i32,
            positions: [
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            uv: [[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]],
        };
        let feed = JavaBlockModels {
            models: vec![
                JavaBakedModel {
                    ambient_occlusion: true,
                    quads: vec![quad_a.clone(), quad_b.clone()],
                },
                JavaBakedModel {
                    ambient_occlusion: false,
                    quads: vec![quad_b.clone()],
                },
                JavaBakedModel {
                    ambient_occlusion: true,
                    quads: vec![],
                },
            ],
            states: vec![
                JavaStateModel {
                    key: "minecraft:oak_log[axis=x]".into(),
                    choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Single { model: 0 }),
                },
                JavaStateModel {
                    key: "minecraft:grass_block".into(),
                    choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Weighted {
                        total: 4,
                        entries: vec![(1, 0), (3, 1)],
                    }),
                },
                JavaStateModel {
                    key: "minecraft:oak_fence".into(),
                    choice: JavaModelChoiceGroup::Multipart(vec![
                        JavaModelChoice::Single { model: 0 },
                        JavaModelChoice::Weighted {
                            total: 4,
                            entries: vec![(1, 1), (3, 2)],
                        },
                    ]),
                },
                JavaStateModel {
                    key: "minecraft:air".into(),
                    choice: JavaModelChoiceGroup::Multipart(Vec::new()),
                },
            ],
        };
        let bytes = encode_block_models(&feed);
        assert_eq!(decode_block_models(&bytes).unwrap(), feed);
        // The empty feed is just the header: version, zero states, zero models.
        let empty = encode_block_models(&JavaBlockModels::default());
        assert_eq!(
            empty,
            vec![
                3, 0, 0, 0, // format version
                0, 0, 0, 0, // state count
                0, 0, 0, 0, // model count
            ]
        );
        assert_eq!(
            decode_block_models(&empty).unwrap(),
            JavaBlockModels::default()
        );
        // Exact layout of one model with one quad and one single-variant state.
        let one_quad = JavaModelQuad {
            sprite: "s".into(),
            tint_index: -1,
            cull: -1,
            facing: 0,
            shade: false,
            ambient_occlusion: false,
            block_light: 0,
            sky_light: 0,
            color: 0,
            positions: [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            uv: [[0.0; 2]; 4],
        };
        let one = JavaBlockModels {
            models: vec![JavaBakedModel {
                ambient_occlusion: false,
                quads: vec![one_quad.clone()],
            }],
            states: vec![JavaStateModel {
                key: "k".into(),
                choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Single { model: 0 }),
            }],
        };
        let one_bytes = encode_block_models(&one);
        // 12 header + 2 quad_count + 1 model_flags + 3 sprite "s" + 10 fixed bytes + 80 vertex
        // floats + 3 key "k" + 1 state kind + 1 choice kind + 4 model index = 117.
        assert_eq!(one_bytes.len(), 117);
        assert_eq!(
            &one_bytes[..19],
            &[3, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 0, b's', 0xFF]
        );
        assert_eq!(
            &one_bytes[18..28],
            &[0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            f32::from_le_bytes(one_bytes[28..32].try_into().unwrap()),
            0.0,
            "first vertex x"
        );
        assert_eq!(
            f32::from_le_bytes(one_bytes[48..52].try_into().unwrap()),
            1.0,
            "second vertex x"
        );
        assert_eq!(&one_bytes[108..], &[1, 0, b'k', 0, 0, 0, 0, 0, 0]);
        for cut in 0..bytes.len() {
            assert!(decode_block_models(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        for cut in 0..one_bytes.len() {
            assert!(
                decode_block_models(&one_bytes[..cut]).is_err(),
                "cut one at {cut}"
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode_block_models(&trailing).is_err());
        // Wrong format version (2 was the previous format).
        for version in [1i32, 2, 4, -1] {
            let mut bad = bytes.clone();
            bad[..4].copy_from_slice(&version.to_le_bytes());
            assert!(decode_block_models(&bad).is_err(), "version {version}");
        }
        let header = |states: i32, models: i32| -> Vec<u8> {
            let mut b = Vec::new();
            put_i32(&mut b, block_models::FORMAT_VERSION);
            put_i32(&mut b, states);
            put_i32(&mut b, models);
            b
        };
        // State and model counts outside 0..=65535, and counts past the buffer.
        for (states, models) in [(-1, 0), (65536, 0), (0, -1), (0, 65536)] {
            let mut bad = header(states, models);
            bad.extend_from_slice(&[0; 32]);
            assert!(decode_block_models(&bad).is_err(), "{states} {models}");
        }
        let mut negative = header(0, 0);
        negative.extend_from_slice(&[0; 16]);
        assert!(decode_block_models(&negative).is_err());
        let mut huge = header(i32::MAX, i32::MAX);
        huge.extend_from_slice(&[0; 32]);
        assert!(decode_block_models(&huge).is_err());
        // Empty state key (a full valid record except the key).
        let mut empty_key = header(1, 1);
        put_u16(&mut empty_key, 0); // model 0: zero quads
        empty_key.push(0); // model flags: ambient occlusion off
        put_u16(&mut empty_key, 0); // key ""
        empty_key.push(0); // variant
        empty_key.push(0); // single
        put_i32(&mut empty_key, 0);
        let err = decode_block_models(&empty_key).unwrap_err();
        assert!(err.contains("empty"), "{err}");
        // Duplicate state key.
        let mut duplicate_key = header(2, 1);
        put_u16(&mut duplicate_key, 0); // model 0: zero quads
        duplicate_key.push(0); // model flags
        for _ in 0..2 {
            put_u16(&mut duplicate_key, 1);
            duplicate_key.push(b'k');
            duplicate_key.push(0); // variant
            duplicate_key.push(0); // single
            put_i32(&mut duplicate_key, 0);
        }
        let err = decode_block_models(&duplicate_key).unwrap_err();
        assert!(err.contains("duplicate"), "{err}");
        // Invalid UTF-8 state key.
        let mut bad_key_utf8 = header(1, 0);
        put_u16(&mut bad_key_utf8, 2);
        bad_key_utf8.extend([0xFF, 0xFE]);
        bad_key_utf8.extend_from_slice(&[0; 8]);
        assert!(decode_block_models(&bad_key_utf8).is_err());
        // Bad state kind and bad choice kind bytes.
        let mut bad_state_kind = one_bytes.clone();
        bad_state_kind[111] = 2;
        assert!(decode_block_models(&bad_state_kind).is_err());
        let mut bad_choice_kind = one_bytes.clone();
        bad_choice_kind[112] = 2;
        assert!(decode_block_models(&bad_choice_kind).is_err());
        // Single model indices out of range (one model in the feed: index 0 only).
        for model in [1i32, -1] {
            let mut bad = one_bytes.clone();
            bad[113..117].copy_from_slice(&model.to_le_bytes());
            assert!(decode_block_models(&bad).is_err(), "single model {model}");
        }
        // Model flags: bit 0 is the model's ambient occlusion, unknown bits are rejected.
        let mut model_ao = one_bytes.clone();
        model_ao[14] = 1;
        assert!(
            decode_block_models(&model_ao).unwrap().models[0].ambient_occlusion,
            "model flags bit 0 sets ambient occlusion"
        );
        for flags in [2u8, 0x80] {
            let mut bad = one_bytes.clone();
            bad[14] = flags;
            assert!(decode_block_models(&bad).is_err(), "model flags {flags}");
        }
        // Weighted choices: header 12 + model quad_count 2 + model flags 1 + key "k" 3 +
        // state kind 1 + choice kind 1 + total 4 + entry_count 2 + two (weight, model) pairs
        // 16 = 42.
        let weighted = JavaBlockModels {
            models: vec![JavaBakedModel {
                ambient_occlusion: true,
                quads: vec![],
            }],
            states: vec![JavaStateModel {
                key: "k".into(),
                choice: JavaModelChoiceGroup::Variant(JavaModelChoice::Weighted {
                    total: 4,
                    entries: vec![(1, 0), (3, 0)],
                }),
            }],
        };
        let weighted_bytes = encode_block_models(&weighted);
        assert_eq!(weighted_bytes.len(), 42);
        assert_eq!(decode_block_models(&weighted_bytes).unwrap(), weighted);
        for (at, value, what) in [
            (20usize, 0i32, "zero total"),
            (20, 5, "total mismatch"),
            (26, 0, "zero weight"),
            (26, -1, "negative weight"),
            (30, 1, "weighted model index out of range"),
            (30, -1, "negative weighted model index"),
        ] {
            let mut bad = weighted_bytes.clone();
            bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert!(decode_block_models(&bad).is_err(), "{what}");
        }
        for entry_count in [0u16, 4097] {
            let mut bad = weighted_bytes.clone();
            bad[24..26].copy_from_slice(&entry_count.to_le_bytes());
            assert!(
                decode_block_models(&bad).is_err(),
                "entry count {entry_count}"
            );
        }
        // Weight overflow is rejected even when total is i32::MAX.
        let mut overflow = weighted_bytes.clone();
        overflow[20..24].copy_from_slice(&i32::MAX.to_le_bytes());
        overflow[26..30].copy_from_slice(&i32::MAX.to_le_bytes());
        overflow[34..38].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(decode_block_models(&overflow).is_err());
        // Multipart: an empty part list round-trips; 64 parts is the cap and 65 is rejected.
        let empty_multipart = JavaBlockModels {
            models: vec![],
            states: vec![JavaStateModel {
                key: "k".into(),
                choice: JavaModelChoiceGroup::Multipart(Vec::new()),
            }],
        };
        let multipart_bytes = encode_block_models(&empty_multipart);
        assert_eq!(multipart_bytes.len(), 18);
        assert_eq!(
            decode_block_models(&multipart_bytes).unwrap(),
            empty_multipart
        );
        let mut too_many_parts = multipart_bytes.clone();
        too_many_parts[16..18].copy_from_slice(&65u16.to_le_bytes());
        assert!(decode_block_models(&too_many_parts).is_err());
        let max_parts = JavaBlockModels {
            models: vec![JavaBakedModel {
                ambient_occlusion: true,
                quads: vec![],
            }],
            states: vec![JavaStateModel {
                key: "k".into(),
                choice: JavaModelChoiceGroup::Multipart(vec![
                    JavaModelChoice::Single { model: 0 };
                    64
                ]),
            }],
        };
        let max_parts_bytes = encode_block_models(&max_parts);
        assert_eq!(decode_block_models(&max_parts_bytes).unwrap(), max_parts);
        // Exactly 4096 quads round-trips; 4097 is rejected before reading quad bytes.
        let max_quads = JavaBlockModels {
            models: vec![JavaBakedModel {
                ambient_occlusion: true,
                quads: vec![one_quad.clone(); 4096],
            }],
            states: vec![],
        };
        let max_bytes = encode_block_models(&max_quads);
        assert_eq!(decode_block_models(&max_bytes).unwrap(), max_quads);
        let mut compiles_4097 = header(0, 1);
        put_u16(&mut compiles_4097, 4097);
        compiles_4097.push(0); // model flags (satisfies the decoder's model header size guard)
        let err = decode_block_models(&compiles_4097).unwrap_err();
        assert!(err.contains("4096"), "{err}");
        // Empty and non-UTF-8 sprites (padded to fit the decoder's per-quad buffer guard).
        let mut empty_sprite = header(0, 1);
        put_u16(&mut empty_sprite, 1);
        empty_sprite.push(0); // model flags
        put_u16(&mut empty_sprite, 0);
        empty_sprite.extend_from_slice(&[0; 90]);
        let err = decode_block_models(&empty_sprite).unwrap_err();
        assert!(err.contains("empty"), "{err}");
        let mut bad_sprite_utf8 = header(0, 1);
        put_u16(&mut bad_sprite_utf8, 1);
        bad_sprite_utf8.push(0); // model flags
        put_u16(&mut bad_sprite_utf8, 2);
        bad_sprite_utf8.extend([0xFF, 0xFE]);
        bad_sprite_utf8.extend_from_slice(&[0; 90]);
        let err = decode_block_models(&bad_sprite_utf8).unwrap_err();
        assert!(err.contains("UTF-8"), "{err}");
        // Quad field ranges: one_bytes fields sit at tint 18, cull 19, facing 20, flags 21,
        // block light 22, sky light 23, color 24..28, first position float 28..32, last uv float
        // 104..108.
        let mut bad = one_bytes.clone();
        bad[18] = 0xFE; // tint_index -2
        assert!(decode_block_models(&bad).is_err());
        for (at, value, what) in [
            (19usize, 6u8, "cull 6"),
            (19, 0x3E, "cull 62"),
            (19, 0xFE, "cull -2"),
            (20, 6, "facing 6"),
            (20, 0xFF, "facing -1"),
            (21, 4, "quad flags bit 2"),
            (21, 0x80, "quad flags bit 7"),
            (22, 16, "block light 16"),
            (23, 16, "sky light 16"),
        ] {
            let mut bad = one_bytes.clone();
            bad[at] = value;
            assert!(decode_block_models(&bad).is_err(), "{what}");
        }
        // Quad flags: shade bit 0 and effective ambient occlusion bit 1 round-trip, and lights
        // 15 are valid.
        let mut flags_ok = one_bytes.clone();
        flags_ok[21] = 3;
        flags_ok[22] = 15;
        flags_ok[23] = 15;
        let decoded = decode_block_models(&flags_ok).unwrap();
        let quad = &decoded.models[0].quads[0];
        assert!(quad.shade && quad.ambient_occlusion);
        assert_eq!((quad.block_light, quad.sky_light), (15, 15));
        // Any ARGB value is a valid color.
        let mut colored = one_bytes.clone();
        colored[24..28].copy_from_slice(&(0x80FF_00FFu32 as i32).to_le_bytes());
        assert_eq!(
            decode_block_models(&colored).unwrap().models[0].quads[0].color,
            0x80FF_00FFu32 as i32
        );
        let mut bad = one_bytes.clone();
        bad[28..32].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_block_models(&bad).is_err());
        let mut bad = one_bytes.clone();
        bad[104..108].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(decode_block_models(&bad).is_err());
    }

    fn screen_test_item(item: &str, count: u32, nbt: Option<Vec<u8>>) -> WorldItemStack {
        WorldItemStack {
            item: item.into(),
            count,
            components: 0,
            damage: 0,
            max_damage: 0,
            nbt,
        }
    }

    fn screen_test_blade() -> WorldItemStack {
        WorldItemStack {
            item: "minecraft:diamond_sword".into(),
            count: 1,
            components: 7,
            damage: 12,
            max_damage: 250,
            nbt: Some(vec![10, 0, 0]),
        }
    }

    #[test]
    fn screen_items_round_trip_all_ops() {
        let blade = screen_test_blade();
        let cobble = screen_test_item("minecraft:cobblestone", 12, None);
        let ops = vec![
            ScreenOp::Content {
                container_id: 4,
                state_id: 7,
                slots: vec![Some(cobble.clone()), None, Some(blade.clone()), None],
                carried: Some(blade.clone()),
            },
            ScreenOp::Content {
                container_id: 0,
                state_id: 0,
                slots: vec![],
                carried: None,
            },
            ScreenOp::Slot {
                container_id: 4,
                state_id: 8,
                slot: 2,
                stack: Some(cobble.clone()),
            },
            ScreenOp::Slot {
                container_id: 4,
                state_id: 9,
                slot: 3,
                stack: None,
            },
            ScreenOp::Cursor {
                stack: Some(blade.clone()),
            },
            ScreenOp::Cursor { stack: None },
            ScreenOp::Inventory {
                slot: 0,
                stack: Some(cobble),
            },
            ScreenOp::Inventory { slot: 40, stack: None },
            ScreenOp::Data {
                container_id: 4,
                data_id: 1,
                value: 42,
            },
        ];
        let bytes = encode_screen_ops(&ops).expect("screen ops encode");
        assert_eq!(decode_screen_ops(&bytes).unwrap(), ops);
        // The empty blob is a valid empty op list.
        assert_eq!(encode_screen_ops(&[]), Some(Vec::new()));
        assert_eq!(decode_screen_ops(&[]).unwrap(), vec![]);
    }

    #[test]
    fn screen_items_wire_bytes_match_the_facade_layout() {
        // 1 CONTENT, container 4, state 7, 1 slot (present, cobblestone x12), no carried.
        let content = encode_screen_ops(&[ScreenOp::Content {
            container_id: 4,
            state_id: 7,
            slots: vec![Some(screen_test_item("minecraft:cobblestone", 12, None))],
            carried: None,
        }])
        .unwrap();
        assert_eq!(&content[0..1], &[1]);
        assert_eq!(i32::from_le_bytes(content[1..5].try_into().unwrap()), 4);
        assert_eq!(i32::from_le_bytes(content[5..9].try_into().unwrap()), 7);
        assert_eq!(u16::from_le_bytes(content[9..11].try_into().unwrap()), 1);
        assert_eq!(content[11], 1, "slot 0 present");
        let name_len = u16::from_le_bytes(content[12..14].try_into().unwrap()) as usize;
        assert_eq!(&content[14..14 + name_len], b"minecraft:cobblestone");
        let mut at = 14 + name_len;
        assert_eq!(
            u32::from_le_bytes(content[at..at + 4].try_into().unwrap()),
            12
        );
        at += 4;
        assert_eq!(i32::from_le_bytes(content[at..at + 4].try_into().unwrap()), 0);
        at += 12;
        assert_eq!(u16::from_le_bytes(content[at..at + 2].try_into().unwrap()), 0);
        at += 2;
        assert_eq!(content[at], 0, "carried absent");
        assert_eq!(at + 1, content.len());

        // 5 DATA, container 4, data id 1, value 42.
        assert_eq!(
            encode_screen_ops(&[ScreenOp::Data {
                container_id: 4,
                data_id: 1,
                value: 42,
            }])
            .unwrap(),
            vec![5, 4, 0, 0, 0, 1, 0, 0, 0, 42, 0, 0, 0]
        );
        // 3 CURSOR with no stack, 4 INVENTORY slot 3 empty.
        assert_eq!(
            encode_screen_ops(&[ScreenOp::Cursor { stack: None }]).unwrap(),
            vec![3, 0]
        );
        assert_eq!(
            encode_screen_ops(&[ScreenOp::Inventory {
                slot: 3,
                stack: None,
            }])
            .unwrap(),
            vec![4, 3, 0, 0, 0, 0]
        );
    }

    #[test]
    fn screen_items_reject_malformed_truncated_and_out_of_range() {
        let blade = screen_test_blade();
        let ops = vec![
            ScreenOp::Content {
                container_id: 4,
                state_id: 7,
                slots: vec![Some(blade.clone()), None],
                carried: Some(blade.clone()),
            },
            ScreenOp::Slot {
                container_id: 4,
                state_id: 8,
                slot: 1,
                stack: Some(blade.clone()),
            },
            ScreenOp::Cursor {
                stack: Some(blade.clone()),
            },
            ScreenOp::Inventory {
                slot: 40,
                stack: None,
            },
            ScreenOp::Data {
                container_id: 4,
                data_id: 0,
                value: -3,
            },
        ];
        // Truncating any single op before its end is an error, never a panic.
        for op in &ops {
            let bytes = encode_screen_ops(std::slice::from_ref(op)).unwrap();
            for cut in 1..bytes.len() {
                assert!(
                    decode_screen_ops(&bytes[..cut]).is_err(),
                    "cut {cut} of {op:?} at {:?}",
                    &bytes[..cut]
                );
            }
        }
        // Unknown ops, trailing bytes and non-UTF-8 items are errors.
        assert!(decode_screen_ops(&[99]).unwrap_err().contains("unknown op"));
        assert!(decode_screen_ops(&[5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7]).is_err());
        let mut bad_utf8 = vec![4, 0, 0, 0, 0, 1];
        bad_utf8.extend(2u16.to_le_bytes());
        bad_utf8.extend([0xFF, 0xFE]);
        assert!(decode_screen_ops(&bad_utf8).unwrap_err().contains("UTF-8"));
        // Content with more than 4096 slots is rejected before reading slots.
        let mut too_many = vec![1];
        too_many.extend(0i32.to_le_bytes());
        too_many.extend(0i32.to_le_bytes());
        too_many.extend(4097u16.to_le_bytes());
        assert!(
            decode_screen_ops(&too_many)
                .unwrap_err()
                .contains("4096")
        );
        // Out-of-range present flags, slots and container/state/data ids.
        assert!(decode_screen_ops(&[3, 2]).is_err());
        assert!(decode_screen_ops(&[4, 41, 0, 0, 0, 0]).is_err());
        assert!(decode_screen_ops(&[4, 0xFF, 0xFF, 0xFF, 0xFF, 0]).is_err());
        let mut bad_slot = vec![2];
        bad_slot.extend(4i32.to_le_bytes());
        bad_slot.extend(0i32.to_le_bytes());
        bad_slot.extend((-1i32).to_le_bytes());
        bad_slot.push(0);
        assert!(decode_screen_ops(&bad_slot).is_err());
        let mut bad_container = vec![5];
        bad_container.extend(256i32.to_le_bytes());
        bad_container.extend(0i32.to_le_bytes());
        bad_container.extend(0i32.to_le_bytes());
        assert!(decode_screen_ops(&bad_container).is_err());
        // Encoder rejects the same boundaries.
        assert!(
            encode_screen_ops(&[ScreenOp::Content {
                container_id: 4,
                state_id: 1,
                slots: vec![None; screen::MAX_SLOTS + 1],
                carried: None,
            }])
            .is_none()
        );
        assert!(
            encode_screen_ops(&[ScreenOp::Slot {
                container_id: 4,
                state_id: 1,
                slot: screen::MAX_SLOTS as i32,
                stack: None,
            }])
            .is_none()
        );
        assert!(
            encode_screen_ops(&[ScreenOp::Inventory {
                slot: 41,
                stack: None,
            }])
            .is_none()
        );
        assert!(
            encode_screen_ops(&[ScreenOp::Content {
                container_id: 256,
                state_id: 1,
                slots: vec![],
                carried: None,
            }])
            .is_none()
        );
        assert!(
            encode_screen_ops(&[ScreenOp::Content {
                container_id: 0,
                state_id: 0,
                slots: vec![Some(screen_test_item("minecraft:stone", 0, None))],
                carried: None,
            }])
            .is_none()
        );
        assert!(
            encode_screen_ops(&[ScreenOp::Cursor {
                stack: Some(WorldItemStack {
                    nbt: Some(vec![0u8; world::MAX_ITEM_NBT + 1]),
                    ..screen_test_item("minecraft:stone", 1, None)
                }),
            }])
            .is_none()
        );
        // An item with a maximum NBT length round-trips.
        let max_nbt = screen_test_item("minecraft:stone", 1, Some(vec![7u8; world::MAX_ITEM_NBT]));
        let bytes = encode_screen_ops(&[ScreenOp::Cursor {
            stack: Some(max_nbt.clone()),
        }])
        .unwrap();
        assert_eq!(
            decode_screen_ops(&bytes).unwrap(),
            vec![ScreenOp::Cursor {
                stack: Some(max_nbt)
            }]
        );
    }
}
