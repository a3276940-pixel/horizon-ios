//! Channel `servux:debug_service` (protocol version 1): Servux 0.6.1's debug-service packet
//! codec, a port of `PDebug.java` / `HDebug.java`.
//!
//! Wire packet types (VarInt at the start of every payload):
//!
//! | id | direction | body |
//! |----|-----------|------|
//! | 1  | S2C | metadata NBT |
//! | 2  | C2S | metadata request NBT |
//! | 3  | C2S | metadata confirm NBT |
//! | 4  | C2S | debug service register NBT |
//! | 5  | C2S | debug service unregister NBT |
//! | 10 | S2C | NBT response start: NBT body only (no transaction id) |
//! | 11 | S2C | raw bytes of a split response ([`split_nbt_response`]) |
//!
//! NBT bodies are opaque network-NBT bytes (root tag type byte + payload, no root name); a
//! missing body decodes as `[0]`, the End tag vanilla's `writeNbt(null)` writes. Type 10
//! carries the NBT directly, as `HDebug` writes it with `buffer.writeNbt(compound)`, unlike
//! the entity-data and litematics channels whose start packet prefixes a transaction id.
//!
//! A reply too large for one custom payload is written as one network-NBT buffer and split
//! into type 11 payloads by [`split_nbt_response`], the first carrying the VarInt total
//! length of the buffer.
//!
//! Servux 0.6.1's `DebugDataProvider` relays vanilla `Debug*CustomPayload` packets (structures,
//! raids, game events, neighbor updates, paths and the future POI/village/worldgen/game-test
//! channels) to registered players. [`structures_payload`], [`raids_payload`],
//! [`game_event_payload`], [`neighbors_update_payload`] and [`path_payload`] encode those
//! vanilla `minecraft:debug/*` payloads (the remaining channels have encoders here too, ready
//! for call sites). Horizon's glue sends them to registered debug clients and keeps the
//! best-effort [`status_nbt`] compound as a fallback. It keeps the
//! original status keys (`id`, `servux`, `version`, `tps`, `mspt`, `gameTime`, `tick`,
//! `players`, `dimension`, `raining`, `thundering`) and adds the clock state (`tickRate`,
//! `millisPerTick`, `frozen`, `sprinting`, `stepping`), `dayTime`, spawn position and chunk
//! radius, the registered `services`, per-dimension `dimensionPlayers`, the weather timers,
//! `loadedChunks` and an optional `seed`.

use super::nbt::{Tag, compound, write_network};
use super::protocol::{
    Cursor, DEBUG_CHANNEL, SERVUX_MOD_STRING, split_s2c, write_block_pos, write_nbt_body,
    write_string, write_varint,
};

/// Protocol version Servux 0.6.1 announces for `servux:debug_service`.
pub const PROTOCOL_VERSION: i32 = 1;

pub const TYPE_METADATA: i32 = 1;
pub const TYPE_METADATA_REQUEST: i32 = 2;
pub const TYPE_METADATA_CONFIRM: i32 = 3;
pub const TYPE_DEBUG_SERVICE_REGISTER: i32 = 4;
pub const TYPE_DEBUG_SERVICE_UNREGISTER: i32 = 5;
pub const TYPE_NBT_RESPONSE_START: i32 = 10;
pub const TYPE_NBT_RESPONSE_DATA: i32 = 11;

/// One `servux:debug_service` packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugPacket {
    /// 1 S2C: the metadata compound ([`metadata_nbt`]).
    Metadata(Vec<u8>),
    /// 2 C2S: a client's metadata request NBT.
    MetadataRequest(Vec<u8>),
    /// 3 C2S: a client confirms the metadata it received.
    MetadataConfirm(Vec<u8>),
    /// 4 C2S: a client registers for a debug service.
    DebugServiceRegister(Vec<u8>),
    /// 5 C2S: a client unregisters from a debug service.
    DebugServiceUnregister(Vec<u8>),
    /// 10 S2C: the network-NBT body of a full response (no transaction id), split into type
    /// 11 payloads by [`split_nbt_response`].
    NbtResponseStart(Vec<u8>),
    /// 11 S2C: raw bytes of a split response (see [`split_nbt_response`]).
    NbtResponseData(Vec<u8>),
}

/// Decodes a `servux:debug_service` payload: VarInt packet type, then the body.
pub fn debug_decode(data: &[u8]) -> Result<DebugPacket, String> {
    let mut cursor = Cursor::new(data);
    let packet_type = cursor.varint()?;
    match packet_type {
        TYPE_METADATA => Ok(DebugPacket::Metadata(cursor.take_nbt_rest()?)),
        TYPE_METADATA_REQUEST => Ok(DebugPacket::MetadataRequest(cursor.take_nbt_rest()?)),
        TYPE_METADATA_CONFIRM => Ok(DebugPacket::MetadataConfirm(cursor.take_nbt_rest()?)),
        TYPE_DEBUG_SERVICE_REGISTER => {
            Ok(DebugPacket::DebugServiceRegister(cursor.take_nbt_rest()?))
        }
        TYPE_DEBUG_SERVICE_UNREGISTER => {
            Ok(DebugPacket::DebugServiceUnregister(cursor.take_nbt_rest()?))
        }
        TYPE_NBT_RESPONSE_START => Ok(DebugPacket::NbtResponseStart(cursor.take_nbt_rest()?)),
        TYPE_NBT_RESPONSE_DATA => Ok(DebugPacket::NbtResponseData(cursor.rest().to_vec())),
        other => Err(format!("unknown {DEBUG_CHANNEL} packet type {other}")),
    }
}

/// Encodes a `servux:debug_service` payload: VarInt packet type, then the body. Empty NBT
/// bodies are written as the single End byte `0`, like vanilla's `writeNbt(null)`; type 11
/// split chunks stay raw.
pub fn debug_encode(packet: &DebugPacket) -> Vec<u8> {
    let mut out = Vec::new();
    match packet {
        DebugPacket::Metadata(nbt) => {
            write_varint(&mut out, TYPE_METADATA);
            write_nbt_body(&mut out, nbt);
        }
        DebugPacket::MetadataRequest(nbt) => {
            write_varint(&mut out, TYPE_METADATA_REQUEST);
            write_nbt_body(&mut out, nbt);
        }
        DebugPacket::MetadataConfirm(nbt) => {
            write_varint(&mut out, TYPE_METADATA_CONFIRM);
            write_nbt_body(&mut out, nbt);
        }
        DebugPacket::DebugServiceRegister(nbt) => {
            write_varint(&mut out, TYPE_DEBUG_SERVICE_REGISTER);
            write_nbt_body(&mut out, nbt);
        }
        DebugPacket::DebugServiceUnregister(nbt) => {
            write_varint(&mut out, TYPE_DEBUG_SERVICE_UNREGISTER);
            write_nbt_body(&mut out, nbt);
        }
        DebugPacket::NbtResponseStart(nbt) => {
            write_varint(&mut out, TYPE_NBT_RESPONSE_START);
            write_nbt_body(&mut out, nbt);
        }
        DebugPacket::NbtResponseData(bytes) => {
            write_varint(&mut out, TYPE_NBT_RESPONSE_DATA);
            out.extend_from_slice(bytes);
        }
    }
    out
}

/// The `servux:debug_service` metadata compound: `name = "debug_data"`,
/// `id = "servux:debug_service"`, `version = 1`, `servux = SERVUX_MOD_STRING`.
pub fn metadata_nbt() -> Vec<u8> {
    write_network(&compound([
        ("name", Tag::string("debug_data")),
        ("id", Tag::string(DEBUG_CHANNEL)),
        ("version", Tag::int(PROTOCOL_VERSION)),
        ("servux", Tag::string(SERVUX_MOD_STRING)),
    ]))
}

/// The fields Horizon's debug-service status compound carries.
#[derive(Clone, Debug, PartialEq)]
pub struct DebugStatus {
    pub tps: f64,
    pub mspt: f64,
    /// Ticks per second from `TickRateManager.tickrate`.
    pub tick_rate: f64,
    /// Milliseconds one tick targets at `tick_rate` (50 when the rate is non-positive).
    pub millis_per_tick: f64,
    pub frozen: bool,
    pub sprinting: bool,
    pub stepping: bool,
    pub game_time: i64,
    pub day_time: i64,
    pub tick: i64,
    pub players: i32,
    pub dimension: String,
    pub raining: bool,
    pub thundering: bool,
    pub clear_weather_time: i32,
    pub rain_weather_time: i32,
    pub thunder_weather_time: i32,
    pub spawn: [i32; 3],
    pub spawn_chunk_radius: i32,
    /// The debug service names the player registered.
    pub services: Vec<String>,
    /// Placed players per dimension, sorted by dimension id.
    pub dimension_players: Vec<(String, i32)>,
    pub loaded_chunks: i32,
    /// The world seed, when HUD's seed sharing and permission allow it.
    pub seed: Option<i64>,
}

/// The debug-service status compound: `id = "servux:debug_service"`,
/// `servux = SERVUX_MOD_STRING`, `version = PROTOCOL_VERSION`, the clock, world, player,
/// weather, service and spawn fields of [`DebugStatus`].
pub fn status_nbt(status: &DebugStatus) -> Vec<u8> {
    let mut dimension_players: Vec<(String, i32)> = status.dimension_players.clone();
    dimension_players.sort_by(|a, b| a.0.cmp(&b.0));
    let mut entries: Vec<(String, Tag)> = vec![
        ("id".to_owned(), Tag::string(DEBUG_CHANNEL)),
        ("servux".to_owned(), Tag::string(SERVUX_MOD_STRING)),
        ("version".to_owned(), Tag::int(PROTOCOL_VERSION)),
        ("tps".to_owned(), Tag::double(status.tps)),
        ("mspt".to_owned(), Tag::double(status.mspt)),
        ("tickRate".to_owned(), Tag::double(status.tick_rate)),
        (
            "millisPerTick".to_owned(),
            Tag::double(status.millis_per_tick),
        ),
        ("frozen".to_owned(), Tag::byte(i8::from(status.frozen))),
        (
            "sprinting".to_owned(),
            Tag::byte(i8::from(status.sprinting)),
        ),
        ("stepping".to_owned(), Tag::byte(i8::from(status.stepping))),
        ("gameTime".to_owned(), Tag::long(status.game_time)),
        ("dayTime".to_owned(), Tag::long(status.day_time)),
        ("tick".to_owned(), Tag::long(status.tick)),
        ("players".to_owned(), Tag::int(status.players)),
        (
            "dimension".to_owned(),
            Tag::string(status.dimension.as_str()),
        ),
        ("raining".to_owned(), Tag::byte(i8::from(status.raining))),
        (
            "thundering".to_owned(),
            Tag::byte(i8::from(status.thundering)),
        ),
        (
            "clearWeatherTime".to_owned(),
            Tag::int(status.clear_weather_time),
        ),
        (
            "rainWeatherTime".to_owned(),
            Tag::int(status.rain_weather_time),
        ),
        (
            "thunderWeatherTime".to_owned(),
            Tag::int(status.thunder_weather_time),
        ),
        ("spawnX".to_owned(), Tag::int(status.spawn[0])),
        ("spawnY".to_owned(), Tag::int(status.spawn[1])),
        ("spawnZ".to_owned(), Tag::int(status.spawn[2])),
        (
            "spawnChunkRadius".to_owned(),
            Tag::int(status.spawn_chunk_radius),
        ),
        (
            "services".to_owned(),
            Tag::list(
                status
                    .services
                    .iter()
                    .map(|service| Tag::string(service.as_str()))
                    .collect(),
            ),
        ),
        (
            "dimensionPlayers".to_owned(),
            Tag::compound(
                dimension_players
                    .into_iter()
                    .map(|(dimension, count)| (dimension, Tag::int(count))),
            ),
        ),
        ("loadedChunks".to_owned(), Tag::int(status.loaded_chunks)),
    ];
    if let Some(seed) = status.seed {
        entries.push(("seed".to_owned(), Tag::long(seed)));
    }
    write_network(&Tag::Compound(entries))
}

/// Splits a full network-NBT response into `servux:debug_service` type 11 payloads with the
/// default payload size: the NBT bytes are cut into chunks and the first payload starts with
/// the VarInt total length of the buffer. There is no transaction id on this channel.
pub fn split_nbt_response(nbt: &[u8]) -> Vec<Vec<u8>> {
    split_s2c(nbt, TYPE_NBT_RESPONSE_DATA)
}

// ---------------------------------------------------------------------------
// Vanilla `minecraft:debug/*` payloads relayed by Servux's `DebugDataProvider`.

/// `minecraft:debug/structures`: dimension, main bounding box, structure pieces.
pub const VANILLA_DEBUG_STRUCTURES: &str = "minecraft:debug/structures";
/// `minecraft:debug/raids`: raid centers.
pub const VANILLA_DEBUG_RAIDS: &str = "minecraft:debug/raids";
/// `minecraft:debug/game_event`: event id and position.
pub const VANILLA_DEBUG_GAME_EVENT: &str = "minecraft:debug/game_event";
/// `minecraft:debug/neighbors_update`: game time and block position.
pub const VANILLA_DEBUG_NEIGHBORS_UPDATE: &str = "minecraft:debug/neighbors_update";
/// `minecraft:debug/path`: entity path and its debug node sets.
pub const VANILLA_DEBUG_PATH: &str = "minecraft:debug/path";
/// `minecraft:debug/game_event_listeners`: listener position source and range.
pub const VANILLA_DEBUG_GAME_EVENT_LISTENERS: &str = "minecraft:debug/game_event_listeners";
/// `minecraft:debug/poi_added`: POI position, type and free ticket count.
pub const VANILLA_DEBUG_POI_ADDED: &str = "minecraft:debug/poi_added";
/// `minecraft:debug/poi_removed`: POI position.
pub const VANILLA_DEBUG_POI_REMOVED: &str = "minecraft:debug/poi_removed";
/// `minecraft:debug/poi_ticket_count`: POI position and ticket count.
pub const VANILLA_DEBUG_POI_TICKET_COUNT: &str = "minecraft:debug/poi_ticket_count";
/// `minecraft:debug/village_sections`: village and non-village section sets.
pub const VANILLA_DEBUG_VILLAGE_SECTIONS: &str = "minecraft:debug/village_sections";
/// `minecraft:debug/worldgen_attempt`: block position and attempt color.
pub const VANILLA_DEBUG_WORLDGEN_ATTEMPT: &str = "minecraft:debug/worldgen_attempt";
/// `minecraft:debug/game_test_add_marker`: block position, color, text and duration.
pub const VANILLA_DEBUG_GAME_TEST_ADD_MARKER: &str = "minecraft:debug/game_test_add_marker";
/// `minecraft:debug/game_test_clear`: empty payload clearing game-test markers.
pub const VANILLA_DEBUG_GAME_TEST_CLEAR: &str = "minecraft:debug/game_test_clear";

/// Vanilla `PathType` ordinals run `0..=25`; Horizon's extra
/// `BigMobsCloseToDanger` (26) clamps to the last vanilla ordinal.
const MAX_PATH_TYPE_ORDINAL: i32 = 25;

fn write_bool(out: &mut Vec<u8>, value: bool) {
    out.push(u8::from(value));
}

fn write_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn write_f32(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn write_f64(out: &mut Vec<u8>, value: f64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Writes a Minecraft VarLong: 7 bits per byte, low group first, the high bit of every byte
/// but the last set; logical right shifts so negative values take 10 bytes.
fn write_var_long(out: &mut Vec<u8>, value: i64) {
    let mut value = value as u64;
    while value & !0x7F != 0 {
        out.push(((value & 0x7F) | 0x80) as u8);
        value >>= 7;
    }
    out.push(value as u8);
}

fn write_count(out: &mut Vec<u8>, len: usize) {
    write_varint(out, i32::try_from(len).unwrap_or(i32::MAX));
}

/// Packs a `SectionPos.asLong`: `x` (22 bits) at bit 42, `z` (22 bits) at bit 20 and `y`
/// (20 bits) at bit 0.
pub fn pack_section_pos(pos: [i32; 3]) -> i64 {
    ((i64::from(pos[0]) & 0x3F_FFFF) << 42)
        | ((i64::from(pos[2]) & 0x3F_FFFF) << 20)
        | (i64::from(pos[1]) & 0xF_FFFF)
}

fn write_section_pos(out: &mut Vec<u8>, pos: [i32; 3]) {
    out.extend_from_slice(&pack_section_pos(pos).to_be_bytes());
}

/// One block of `minecraft:debug/structures`: UTF dimension, main bounding box
/// `[minX, minY, minZ, maxX, maxY, maxZ]`, then each piece's bounding box and whether it is
/// the start piece (the first one).
pub fn structures_payload(dimension: &str, main_bb: [i32; 6], pieces: &[[i32; 6]]) -> Vec<u8> {
    let mut out = Vec::new();
    write_string(&mut out, dimension);
    for value in main_bb {
        write_i32(&mut out, value);
    }
    write_count(&mut out, pieces.len());
    for (index, piece) in pieces.iter().enumerate() {
        for &value in piece {
            write_i32(&mut out, value);
        }
        write_bool(&mut out, index == 0);
    }
    out
}

/// `minecraft:debug/raids`: a counted list of packed block positions. An empty list is
/// `[0x00]`, which tells clients to clear their raid markers.
pub fn raids_payload(centers: &[[i32; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    write_count(&mut out, centers.len());
    for &center in centers {
        write_block_pos(&mut out, center);
    }
    out
}

/// `minecraft:debug/game_event`: UTF event id and a `Vec3` of three big-endian `f64`s.
pub fn game_event_payload(event: &str, pos: [f64; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    write_string(&mut out, event);
    for value in pos {
        write_f64(&mut out, value);
    }
    out
}

/// `minecraft:debug/neighbors_update`: VarLong game time and packed block position.
pub fn neighbors_update_payload(time: i64, pos: [i32; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    write_var_long(&mut out, time);
    write_block_pos(&mut out, pos);
    out
}

/// One `Path.Node` in `minecraft:debug/path` (and its debug node sets).
#[derive(Clone, Debug, PartialEq)]
pub struct DebugPathNode {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub walked_distance: f32,
    pub cost_malus: f32,
    pub closed: bool,
    /// Horizon `PathType` ordinal; clamped to `0..=25` when encoded.
    pub path_type: i32,
    pub f: f32,
}

impl DebugPathNode {
    /// The synthetic target node at `pos`: zero costs, open, type `BLOCKED` (0).
    pub fn target(pos: [i32; 3]) -> Self {
        Self {
            x: pos[0],
            y: pos[1],
            z: pos[2],
            walked_distance: 0.0,
            cost_malus: 0.0,
            closed: false,
            path_type: 0,
            f: 0.0,
        }
    }
}

/// A full `minecraft:debug/path` body: the entity id is passed separately to
/// [`path_payload`].
#[derive(Clone, Debug, PartialEq)]
pub struct DebugPath {
    pub reached: bool,
    pub next_node_index: i32,
    pub target: [i32; 3],
    pub nodes: Vec<DebugPathNode>,
    /// `Path.DebugData.targetNodes`; the encoder writes one synthesized target node when
    /// this is empty so clients always receive at least one.
    pub target_nodes: Vec<DebugPathNode>,
    pub open_set: Vec<DebugPathNode>,
    pub closed_set: Vec<DebugPathNode>,
    pub max_node_distance: f32,
}

fn write_path_node(out: &mut Vec<u8>, node: &DebugPathNode) {
    write_i32(out, node.x);
    write_i32(out, node.y);
    write_i32(out, node.z);
    write_f32(out, node.walked_distance);
    write_f32(out, node.cost_malus);
    write_bool(out, node.closed);
    write_varint(out, node.path_type.clamp(0, MAX_PATH_TYPE_ORDINAL));
    write_f32(out, node.f);
}

fn write_path_node_list(out: &mut Vec<u8>, nodes: &[DebugPathNode]) {
    write_count(out, nodes.len());
    for node in nodes {
        write_path_node(out, node);
    }
}

/// `minecraft:debug/path`: entity id, `Path.writeToStream` fields, `Path.DebugData` node
/// sets, then `maxNodeDistance`.
pub fn path_payload(entity_id: i32, path: &DebugPath) -> Vec<u8> {
    let mut out = Vec::new();
    write_i32(&mut out, entity_id);
    write_bool(&mut out, path.reached);
    write_i32(&mut out, path.next_node_index);
    write_block_pos(&mut out, path.target);
    write_path_node_list(&mut out, &path.nodes);
    if path.target_nodes.is_empty() {
        write_count(&mut out, 1);
        write_path_node(&mut out, &DebugPathNode::target(path.target));
    } else {
        write_path_node_list(&mut out, &path.target_nodes);
    }
    write_path_node_list(&mut out, &path.open_set);
    write_path_node_list(&mut out, &path.closed_set);
    write_f32(&mut out, path.max_node_distance);
    out
}

/// The position source of `minecraft:debug/game_event_listeners`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DebugPositionSource {
    /// `BlockPositionSource` (registry id 0).
    Block([i32; 3]),
    /// `EntityPositionSource` (registry id 1).
    Entity { entity_id: i32, y_offset: f32 },
}

/// `minecraft:debug/game_event_listeners`: position source (VarInt id then the source's
/// fields), then the listener's VarInt range.
pub fn game_event_listeners_payload(source: DebugPositionSource, range: i32) -> Vec<u8> {
    let mut out = Vec::new();
    match source {
        DebugPositionSource::Block(pos) => {
            write_varint(&mut out, 0);
            write_block_pos(&mut out, pos);
        }
        DebugPositionSource::Entity {
            entity_id,
            y_offset,
        } => {
            write_varint(&mut out, 1);
            write_varint(&mut out, entity_id);
            write_f32(&mut out, y_offset);
        }
    }
    write_varint(&mut out, range);
    out
}

/// `minecraft:debug/poi_added`: packed block position, UTF POI type and free ticket count.
pub fn poi_added_payload(pos: [i32; 3], poi_type: &str, free_tickets: i32) -> Vec<u8> {
    let mut out = Vec::new();
    write_block_pos(&mut out, pos);
    write_string(&mut out, poi_type);
    write_i32(&mut out, free_tickets);
    out
}

/// `minecraft:debug/poi_removed`: packed block position.
pub fn poi_removed_payload(pos: [i32; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    write_block_pos(&mut out, pos);
    out
}

/// `minecraft:debug/poi_ticket_count`: packed block position and ticket count.
pub fn poi_ticket_count_payload(pos: [i32; 3], tickets: i32) -> Vec<u8> {
    let mut out = Vec::new();
    write_block_pos(&mut out, pos);
    write_i32(&mut out, tickets);
    out
}

/// `minecraft:debug/village_sections`: counted sets of packed `SectionPos` values for the
/// village sections then the non-village sections.
pub fn village_sections_payload(
    village_sections: &[[i32; 3]],
    not_village_sections: &[[i32; 3]],
) -> Vec<u8> {
    let mut out = Vec::new();
    write_count(&mut out, village_sections.len());
    for &pos in village_sections {
        write_section_pos(&mut out, pos);
    }
    write_count(&mut out, not_village_sections.len());
    for &pos in not_village_sections {
        write_section_pos(&mut out, pos);
    }
    out
}

/// `minecraft:debug/worldgen_attempt`: block position then scale and RGBA floats.
pub fn worldgen_attempt_payload(
    pos: [i32; 3],
    scale: f32,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
) -> Vec<u8> {
    let mut out = Vec::new();
    write_block_pos(&mut out, pos);
    for value in [scale, red, green, blue, alpha] {
        write_f32(&mut out, value);
    }
    out
}

/// `minecraft:debug/game_test_add_marker`: packed block position, color, UTF text and
/// duration in milliseconds.
pub fn game_test_add_marker_payload(
    pos: [i32; 3],
    color: i32,
    text: &str,
    duration_ms: i32,
) -> Vec<u8> {
    let mut out = Vec::new();
    write_block_pos(&mut out, pos);
    write_i32(&mut out, color);
    write_string(&mut out, text);
    write_i32(&mut out, duration_ms);
    out
}

/// `minecraft:debug/game_test_clear`: empty payload.
pub fn game_test_clear_payload() -> Vec<u8> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::super::nbt::test_support::{compound_get, parse_network_exact};
    use super::super::protocol::{
        MAX_PACKET_S2C, MAX_PAYLOAD_PER_PACKET_S2C, SplitterSession, read_varint,
        split_s2c_with_limit,
    };
    use super::*;

    fn sample_packets() -> Vec<(DebugPacket, Vec<u8>)> {
        vec![
            (DebugPacket::Metadata(vec![0x0A, 0x00]), vec![1, 0x0A, 0x00]),
            (
                DebugPacket::MetadataRequest(vec![0x0A, 0x00]),
                vec![2, 0x0A, 0x00],
            ),
            (
                DebugPacket::MetadataConfirm(vec![0x0A, 0x00]),
                vec![3, 0x0A, 0x00],
            ),
            (
                DebugPacket::DebugServiceRegister(vec![0x0A, 0x00]),
                vec![4, 0x0A, 0x00],
            ),
            (
                DebugPacket::DebugServiceUnregister(vec![0x0A, 0x00]),
                vec![5, 0x0A, 0x00],
            ),
            (
                DebugPacket::NbtResponseStart(vec![0x0A, 0x00]),
                vec![10, 0x0A, 0x00],
            ),
            (
                DebugPacket::NbtResponseData(vec![0xDE, 0xAD]),
                vec![11, 0xDE, 0xAD],
            ),
        ]
    }

    #[test]
    fn every_variant_round_trips_with_its_type_id() {
        for (packet, wire) in sample_packets() {
            assert_eq!(debug_encode(&packet), wire, "encoding {packet:?}");
            assert_eq!(debug_decode(&wire).unwrap(), packet, "decoding {wire:?}");
        }
    }

    #[test]
    fn nbt_response_start_has_no_transaction_id() {
        let nbt = write_network(&Tag::compound([("a", Tag::int(1))]));
        let packet = DebugPacket::NbtResponseStart(nbt.clone());
        let wire = debug_encode(&packet);
        assert_eq!(wire[0], 10);
        assert_eq!(&wire[1..], nbt.as_slice());
        assert_eq!(debug_decode(&wire).unwrap(), packet);
        // A type 10 body is exactly the NBT bytes: `0A 00` is an empty compound.
        assert_eq!(
            debug_decode(&[10, 0x0A, 0x00]).unwrap(),
            DebugPacket::NbtResponseStart(vec![0x0A, 0x00])
        );
    }

    #[test]
    fn empty_nbt_bodies_map_to_the_end_tag_and_split_data_stays_raw() {
        for (packet_type, packet) in [
            (1, DebugPacket::Metadata(vec![0])),
            (2, DebugPacket::MetadataRequest(vec![0])),
            (3, DebugPacket::MetadataConfirm(vec![0])),
            (4, DebugPacket::DebugServiceRegister(vec![0])),
            (5, DebugPacket::DebugServiceUnregister(vec![0])),
            (10, DebugPacket::NbtResponseStart(vec![0])),
        ] {
            assert_eq!(
                debug_decode(&[packet_type]).unwrap(),
                packet,
                "decoding empty body of type {packet_type}"
            );
            let empty = match packet {
                DebugPacket::Metadata(_) => DebugPacket::Metadata(Vec::new()),
                DebugPacket::MetadataRequest(_) => DebugPacket::MetadataRequest(Vec::new()),
                DebugPacket::MetadataConfirm(_) => DebugPacket::MetadataConfirm(Vec::new()),
                DebugPacket::DebugServiceRegister(_) => {
                    DebugPacket::DebugServiceRegister(Vec::new())
                }
                DebugPacket::DebugServiceUnregister(_) => {
                    DebugPacket::DebugServiceUnregister(Vec::new())
                }
                DebugPacket::NbtResponseStart(_) => DebugPacket::NbtResponseStart(Vec::new()),
                DebugPacket::NbtResponseData(_) => unreachable!(),
            };
            assert_eq!(
                debug_encode(&empty),
                [packet_type, 0],
                "encoding empty body of type {packet_type}"
            );
        }
        // Type 11 is raw splitter data: empty stays empty and bytes are never interpreted.
        assert_eq!(
            debug_decode(&[11]).unwrap(),
            DebugPacket::NbtResponseData(Vec::new())
        );
        assert_eq!(
            debug_decode(&[11, 0xFF, 0x00]).unwrap(),
            DebugPacket::NbtResponseData(vec![0xFF, 0x00])
        );
        assert_eq!(
            debug_encode(&DebugPacket::NbtResponseData(Vec::new())),
            [11]
        );
    }

    #[test]
    fn unknown_types_and_bad_nbt_roots_are_rejected() {
        assert!(debug_decode(&[]).is_err());
        assert!(debug_decode(&[0x80]).is_err());
        for packet_type in [0i32, 6, 7, 8, 9, 12, 13, 100] {
            let mut wire = Vec::new();
            write_varint(&mut wire, packet_type);
            assert!(debug_decode(&wire).is_err(), "type {packet_type}");
        }
        // Tag type 13 is not a valid NBT root tag type.
        for packet_type in [1u8, 2, 3, 4, 5, 10] {
            assert!(
                debug_decode(&[packet_type, 13]).is_err(),
                "bad NBT root after type {packet_type}"
            );
        }
        // Type 11 raw splitter data accepts any byte.
        assert_eq!(
            debug_decode(&[11, 13]).unwrap(),
            DebugPacket::NbtResponseData(vec![13])
        );
    }

    #[test]
    fn metadata_nbt_names_debug_data_and_the_servux_version() {
        let bytes = metadata_nbt();
        let expected = write_network(&Tag::compound([
            ("name", Tag::string("debug_data")),
            ("id", Tag::string("servux:debug_service")),
            ("version", Tag::int(1)),
            ("servux", Tag::string(SERVUX_MOD_STRING)),
        ]));
        assert_eq!(bytes, expected);
        let tag = parse_network_exact(&bytes);
        assert_eq!(compound_get(&tag, "name"), &Tag::string("debug_data"));
        assert_eq!(
            compound_get(&tag, "id"),
            &Tag::string("servux:debug_service")
        );
        assert_eq!(compound_get(&tag, "version"), &Tag::int(PROTOCOL_VERSION));
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );
        let Tag::Compound(entries) = &tag else {
            panic!("metadata is not a compound");
        };
        assert_eq!(entries.len(), 4);
    }

    #[test]
    fn split_nbt_response_writes_type_11_chunks_without_a_transaction_id() {
        let nbt = write_network(&Tag::compound([("a", Tag::int(1))]));
        let payloads = split_nbt_response(&nbt);
        assert_eq!(payloads.len(), 1);
        // One payload: type 11, total length of the NBT buffer, then the NBT.
        let total = nbt.len() as u8;
        let mut expected = vec![11, total];
        expected.extend_from_slice(&nbt);
        assert_eq!(payloads[0], expected);

        let mut session = SplitterSession::new();
        let mut pos = 0;
        assert_eq!(read_varint(&payloads[0], &mut pos).unwrap(), 11);
        let buffer = session
            .receive(&payloads[0][pos..], MAX_PACKET_S2C)
            .unwrap()
            .expect("a complete split payload");
        assert_eq!(buffer, nbt);
        // The reassembled buffer is the network NBT directly: parse it as one tag.
        let tag = parse_network_exact(&buffer);
        assert_eq!(compound_get(&tag, "a"), &Tag::int(1));
    }

    #[test]
    fn split_nbt_response_spreads_large_buffers_and_reassembles() {
        let nbt = vec![0x5Au8; MAX_PAYLOAD_PER_PACKET_S2C + 3];
        let payloads = split_nbt_response(&nbt);
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0].len(), 1 + 3 + MAX_PAYLOAD_PER_PACKET_S2C);
        assert_eq!(payloads[1].len(), 1 + 3);
        for payload in &payloads {
            let mut pos = 0;
            assert_eq!(read_varint(payload, &mut pos).unwrap(), 11);
        }
        let mut session = SplitterSession::new();
        assert_eq!(
            session.receive(&payloads[0][1..], MAX_PACKET_S2C).unwrap(),
            None
        );
        let buffer = session
            .receive(&payloads[1][1..], MAX_PACKET_S2C)
            .unwrap()
            .expect("complete after the second payload");
        assert_eq!(buffer, nbt);
    }

    #[test]
    fn split_nbt_response_can_be_split_further_and_sends_nothing_for_empty_nbt() {
        assert!(split_nbt_response(&[]).is_empty());
        let nbt: Vec<u8> = (0..10).collect();
        let chunks = split_s2c_with_limit(&nbt, TYPE_NBT_RESPONSE_DATA, 4);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0], [11, 10, 0, 1, 2, 3]);
        assert_eq!(chunks[1], [11, 4, 5, 6, 7]);
        assert_eq!(chunks[2], [11, 8, 9]);
        let mut session = SplitterSession::new();
        let mut done = None;
        for chunk in &chunks {
            let mut pos = 0;
            assert_eq!(read_varint(chunk, &mut pos).unwrap(), 11);
            done = session.receive(&chunk[pos..], MAX_PACKET_S2C).unwrap();
        }
        assert_eq!(done, Some(nbt));
    }

    #[test]
    fn status_nbt_carries_clock_world_player_weather_service_and_seed_fields() {
        let status = DebugStatus {
            tps: 19.5,
            mspt: 51.25,
            tick_rate: 20.0,
            millis_per_tick: 50.0,
            frozen: true,
            sprinting: false,
            stepping: true,
            game_time: 1234,
            day_time: 6000,
            tick: 99,
            players: 3,
            dimension: "minecraft:overworld".to_owned(),
            raining: true,
            thundering: false,
            clear_weather_time: 0,
            rain_weather_time: 12000,
            thunder_weather_time: 3600,
            spawn: [10, 64, -20],
            spawn_chunk_radius: 2,
            services: vec!["chunk_watcher".to_owned(), "poi".to_owned()],
            dimension_players: vec![
                ("minecraft:the_nether".to_owned(), 1),
                ("minecraft:overworld".to_owned(), 2),
            ],
            loaded_chunks: 441,
            seed: Some(-42),
        };
        let bytes = status_nbt(&status);
        let tag = parse_network_exact(&bytes);
        assert_eq!(
            compound_get(&tag, "id"),
            &Tag::string("servux:debug_service")
        );
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );
        assert_eq!(compound_get(&tag, "version"), &Tag::int(1));
        assert_eq!(compound_get(&tag, "tps"), &Tag::double(19.5));
        assert_eq!(compound_get(&tag, "mspt"), &Tag::double(51.25));
        assert_eq!(compound_get(&tag, "tickRate"), &Tag::double(20.0));
        assert_eq!(compound_get(&tag, "millisPerTick"), &Tag::double(50.0));
        assert_eq!(compound_get(&tag, "frozen"), &Tag::byte(1));
        assert_eq!(compound_get(&tag, "sprinting"), &Tag::byte(0));
        assert_eq!(compound_get(&tag, "stepping"), &Tag::byte(1));
        assert_eq!(compound_get(&tag, "gameTime"), &Tag::long(1234));
        assert_eq!(compound_get(&tag, "dayTime"), &Tag::long(6000));
        assert_eq!(compound_get(&tag, "tick"), &Tag::long(99));
        assert_eq!(compound_get(&tag, "players"), &Tag::int(3));
        assert_eq!(
            compound_get(&tag, "dimension"),
            &Tag::string("minecraft:overworld")
        );
        assert_eq!(compound_get(&tag, "raining"), &Tag::byte(1));
        assert_eq!(compound_get(&tag, "thundering"), &Tag::byte(0));
        assert_eq!(compound_get(&tag, "clearWeatherTime"), &Tag::int(0));
        assert_eq!(compound_get(&tag, "rainWeatherTime"), &Tag::int(12000));
        assert_eq!(compound_get(&tag, "thunderWeatherTime"), &Tag::int(3600));
        assert_eq!(compound_get(&tag, "spawnX"), &Tag::int(10));
        assert_eq!(compound_get(&tag, "spawnY"), &Tag::int(64));
        assert_eq!(compound_get(&tag, "spawnZ"), &Tag::int(-20));
        assert_eq!(compound_get(&tag, "spawnChunkRadius"), &Tag::int(2));
        assert_eq!(
            compound_get(&tag, "services"),
            &Tag::list(vec![Tag::string("chunk_watcher"), Tag::string("poi"),])
        );
        assert_eq!(
            compound_get(&tag, "dimensionPlayers"),
            &Tag::compound([
                ("minecraft:overworld", Tag::int(2)),
                ("minecraft:the_nether", Tag::int(1)),
            ])
        );
        assert_eq!(compound_get(&tag, "loadedChunks"), &Tag::int(441));
        assert_eq!(compound_get(&tag, "seed"), &Tag::long(-42));

        // Without a seed the field is absent; empty service and dimension lists write as
        // empty lists.
        let no_seed = DebugStatus {
            services: Vec::new(),
            dimension_players: Vec::new(),
            seed: None,
            ..status
        };
        let tag = parse_network_exact(&status_nbt(&no_seed));
        assert_eq!(tag.get("seed"), None);
        let empty_services = Tag::list(Vec::new());
        assert_eq!(tag.get("services"), Some(&empty_services));
        let empty_dimensions = Tag::compound(Vec::<(String, Tag)>::new());
        assert_eq!(tag.get("dimensionPlayers"), Some(&empty_dimensions));
    }

    #[test]
    fn structures_payload_writes_dimension_boxes_and_start_piece() {
        let bytes = structures_payload(
            "minecraft:overworld",
            [10, 64, -20, 20, 80, -10],
            &[[12, 65, -18, 16, 70, -14], [17, 65, -13, 19, 72, -11]],
        );
        let mut expected = vec![0x13];
        expected.extend_from_slice(b"minecraft:overworld");
        expected.extend_from_slice(&[
            0x00, 0x00, 0x00, 0x0A, // minX 10
            0x00, 0x00, 0x00, 0x40, // minY 64
            0xFF, 0xFF, 0xFF, 0xEC, // minZ -20
            0x00, 0x00, 0x00, 0x14, // maxX 20
            0x00, 0x00, 0x00, 0x50, // maxY 80
            0xFF, 0xFF, 0xFF, 0xF6, // maxZ -10
            0x02, // two pieces
            0x00, 0x00, 0x00, 0x0C, 0x00, 0x00, 0x00, 0x41, 0xFF, 0xFF, 0xFF, 0xEE, 0x00, 0x00,
            0x00, 0x10, 0x00, 0x00, 0x00, 0x46, 0xFF, 0xFF, 0xFF, 0xF2,
            0x01, // the first piece is the start
            0x00, 0x00, 0x00, 0x11, 0x00, 0x00, 0x00, 0x41, 0xFF, 0xFF, 0xFF, 0xF3, 0x00, 0x00,
            0x00, 0x13, 0x00, 0x00, 0x00, 0x48, 0xFF, 0xFF, 0xFF, 0xF5,
            0x00, // later pieces are not starts
        ]);
        assert_eq!(bytes, expected);
    }

    #[test]
    fn raids_payload_writes_empty_and_center_lists() {
        assert_eq!(raids_payload(&[]), vec![0x00]);
        assert_eq!(
            raids_payload(&[[1, 2, 3], [-1, -64, -1]]),
            vec![
                0x02, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, // [1, 2, 3]
                0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xC0, // [-1, -64, -1]
            ]
        );
    }

    #[test]
    fn game_event_payload_writes_the_event_id_and_vec3() {
        let mut expected = vec![0x0E];
        expected.extend_from_slice(b"minecraft:step");
        expected.extend_from_slice(&[
            0x3F, 0xF8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // 1.5
            0x40, 0x50, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, // 64.25
            0xC0, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // -3.0
        ]);
        assert_eq!(
            game_event_payload("minecraft:step", [1.5, 64.25, -3.0]),
            expected
        );
    }

    #[test]
    fn neighbors_update_payload_writes_varlong_time_and_block_pos() {
        assert_eq!(
            neighbors_update_payload(300, [1, 2, 3]),
            vec![
                0xAC, 0x02, // VarLong 300
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, // [1, 2, 3]
            ]
        );
        let mut expected = vec![0xFF; 9];
        expected.push(0x01);
        expected.extend_from_slice(&[0; 8]);
        assert_eq!(neighbors_update_payload(-1, [0, 0, 0]), expected);
        let mut expected = vec![0x80; 9];
        expected.push(0x01);
        expected.extend_from_slice(&[0; 8]);
        assert_eq!(neighbors_update_payload(i64::MIN, [0, 0, 0]), expected);
    }

    #[test]
    fn path_payload_writes_nodes_debug_data_and_clamps_the_path_type() {
        let target_node = DebugPathNode {
            x: 5,
            y: 64,
            z: -3,
            walked_distance: 0.0,
            cost_malus: 0.0,
            closed: false,
            path_type: 0,
            f: 0.0,
        };
        let path = DebugPath {
            reached: true,
            next_node_index: 1,
            target: [5, 64, -3],
            nodes: vec![
                DebugPathNode {
                    x: 1,
                    y: 64,
                    z: -3,
                    walked_distance: 1.0,
                    cost_malus: 0.5,
                    closed: true,
                    path_type: 2,
                    f: 1.5,
                },
                DebugPathNode {
                    x: 2,
                    y: 65,
                    z: -3,
                    walked_distance: 2.25,
                    cost_malus: -1.0,
                    closed: false,
                    path_type: 26,
                    f: 3.0,
                },
            ],
            target_nodes: vec![target_node.clone()],
            open_set: Vec::new(),
            closed_set: vec![target_node],
            max_node_distance: 0.75,
        };
        let expected = vec![
            0x00, 0x00, 0x00, 0x2A, // entity id 42
            0x01, // reached
            0x00, 0x00, 0x00, 0x01, // next node index 1
            0x00, 0x00, 0x01, 0x7F, 0xFF, 0xFF, 0xD0, 0x40, // target [5, 64, -3]
            0x02, // two path nodes
            // node 0: (1, 64, -3), walked 1.0, cost 0.5, closed, WALKABLE (2), f 1.5
            0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x40, 0xFF, 0xFF, 0xFF, 0xFD, 0x3F, 0x80,
            0x00, 0x00, 0x3F, 0x00, 0x00, 0x00, 0x01, 0x02, 0x3F, 0xC0, 0x00, 0x00,
            // node 1: (2, 65, -3), walked 2.25, cost -1.0, open, type 26 -> 25, f 3.0
            0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x41, 0xFF, 0xFF, 0xFF, 0xFD, 0x40, 0x10,
            0x00, 0x00, 0xBF, 0x80, 0x00, 0x00, 0x00, 0x19, 0x40, 0x40, 0x00, 0x00,
            // DebugData: one target node at [5, 64, -3]
            0x01, // targetNodes count
            0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x40, 0xFF, 0xFF, 0xFF, 0xFD, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, // openSet count
            0x01, // closedSet count
            0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x40, 0xFF, 0xFF, 0xFF, 0xFD, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3F, 0x40,
            0x00, 0x00, // max node distance 0.75
        ];
        assert_eq!(path_payload(42, &path), expected);
    }

    #[test]
    fn path_payload_always_writes_at_least_one_target_node() {
        let path = DebugPath {
            reached: false,
            next_node_index: 0,
            target: [0, 0, 0],
            nodes: Vec::new(),
            target_nodes: Vec::new(),
            open_set: Vec::new(),
            closed_set: Vec::new(),
            max_node_distance: 0.5,
        };
        let mut expected = vec![
            0x00, 0x00, 0x00, 0x07, // entity id 7
            0x00, // not reached
            0x00, 0x00, 0x00, 0x00, // next node index 0
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // target [0, 0, 0]
            0x00, // no path nodes
            0x01, // one synthesized target node
        ];
        // Target node at [0, 0, 0]: x, y, z, walked, cost, closed, BLOCKED (0), f.
        expected.extend_from_slice(&[0x00; 26]);
        expected.extend_from_slice(&[
            0x00, // openSet count
            0x00, // closedSet count
            0x3F, 0x00, 0x00, 0x00, // max node distance 0.5
        ]);
        assert_eq!(path_payload(7, &path), expected);
    }

    #[test]
    fn game_event_listeners_payload_writes_block_and_entity_sources() {
        assert_eq!(
            game_event_listeners_payload(DebugPositionSource::Block([1, 2, 3]), 16),
            vec![
                0x00, // BlockPositionSource
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, // [1, 2, 3]
                0x10, // range 16
            ]
        );
        assert_eq!(
            game_event_listeners_payload(
                DebugPositionSource::Entity {
                    entity_id: 300,
                    y_offset: 0.25,
                },
                8,
            ),
            vec![
                0x01, // EntityPositionSource
                0xAC, 0x02, // entity id 300
                0x3E, 0x80, 0x00, 0x00, // y offset 0.25
                0x08, // range 8
            ]
        );
    }

    #[test]
    fn poi_payloads_write_positions_type_and_counts() {
        assert_eq!(
            poi_added_payload([1, 2, 3], "minecraft:home", 7),
            vec![
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, 0x0E, b'm', b'i', b'n', b'e', b'c',
                b'r', b'a', b'f', b't', b':', b'h', b'o', b'm', b'e', 0x00, 0x00, 0x00, 0x07,
            ]
        );
        assert_eq!(
            poi_removed_payload([1, 2, 3]),
            vec![0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02]
        );
        assert_eq!(
            poi_ticket_count_payload([1, 2, 3], 12),
            vec![
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, 0x00, 0x00, 0x00, 0x0C,
            ]
        );
    }

    #[test]
    fn village_sections_payload_writes_two_section_sets() {
        assert_eq!(
            village_sections_payload(&[[1, 2, 3]], &[[-1, -1, -1]]),
            vec![
                0x01, // one village section
                0x00, 0x00, 0x04, 0x00, 0x00, 0x30, 0x00, 0x02,
                0x01, // one non-village section
                0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            ]
        );
        assert_eq!(pack_section_pos([1, 2, 3]), 0x0000_0400_0030_0002);
        assert_eq!(pack_section_pos([-1, -1, -1]), -1);
    }

    #[test]
    fn worldgen_attempt_and_game_test_payloads_match_vanilla_bytes() {
        assert_eq!(
            worldgen_attempt_payload([1, 2, 3], 1.0, 0.25, 0.5, 0.75, 1.0),
            vec![
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, 0x3F, 0x80, 0x00, 0x00, 0x3E, 0x80,
                0x00, 0x00, 0x3F, 0x00, 0x00, 0x00, 0x3F, 0x40, 0x00, 0x00, 0x3F, 0x80, 0x00, 0x00,
            ]
        );
        assert_eq!(
            game_test_add_marker_payload([1, 2, 3], -1, "ok", 1000),
            vec![
                0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02, 0xFF, 0xFF, 0xFF, 0xFF, 0x02, b'o',
                b'k', 0x00, 0x00, 0x03, 0xE8,
            ]
        );
        assert!(game_test_clear_payload().is_empty());
    }
}
