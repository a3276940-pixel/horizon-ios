//! Channel `servux:litematics` (protocol version 1): Servux 0.6.1's Litematica data exchange.
//! It uses the same packet layout as `servux:entity_data` plus one request of its own: type 7,
//! a bulk request for every block entity and entity of a chunk.
//!
//! Wire packet types (VarInt at the start of every payload):
//!
//! | id | direction | body |
//! |----|-----------|------|
//! | 1  | S2C | metadata NBT |
//! | 2  | C2S | metadata request NBT |
//! | 3  | C2S | VarInt transaction id, BlockPos |
//! | 4  | C2S | VarInt transaction id, VarInt entity id |
//! | 5  | S2C | BlockPos, block-entity NBT |
//! | 6  | S2C | VarInt entity id, entity NBT |
//! | 7  | C2S | ChunkPos (packed `i64`), request NBT |
//! | 10 | S2C | VarInt transaction id, NBT (start of a full response) |
//! | 11 | S2C | raw bytes of a split response ([`split_nbt_response`]) |
//! | 12 | C2S | VarInt transaction id, NBT (start of a client response) |
//! | 13 | C2S | raw bytes of a split client response |
//!
//! The reply to a bulk request is an NBT compound built by [`bulk_entity_reply_nbt`]:
//! `{ Task: "BulkEntityReply", chunkX, chunkZ, TileEntities: List<Compound>,
//! Entities: List<Compound> }`. A reassembled client response (type 13) carries either a
//! paste request or one of the `Litematic-Transmit*` file-transfer tasks parsed by
//! [`super::transmit`].

use super::nbt::{
    TAG_COMPOUND, TAG_END, TAG_INT, TAG_LIST, TAG_STRING, Tag, compound, write_network,
};
use super::protocol::{
    Cursor, MAX_PAYLOAD_PER_PACKET_S2C, SERVUX_MOD_STRING, split_s2c_with_limit, write_block_pos,
    write_chunk_pos, write_nbt_body, write_varint,
};

/// Protocol version Servux 0.6.1 announces for `servux:litematics`.
pub const PROTOCOL_VERSION: i32 = 1;

pub const TYPE_METADATA: i32 = 1;
pub const TYPE_METADATA_REQUEST: i32 = 2;
pub const TYPE_BLOCK_ENTITY_REQUEST: i32 = 3;
pub const TYPE_ENTITY_REQUEST: i32 = 4;
pub const TYPE_BLOCK_RESPONSE_SIMPLE: i32 = 5;
pub const TYPE_ENTITY_RESPONSE_SIMPLE: i32 = 6;
pub const TYPE_BULK_ENTITY_NBT_REQUEST: i32 = 7;
pub const TYPE_NBT_RESPONSE_START: i32 = 10;
pub const TYPE_NBT_RESPONSE_DATA: i32 = 11;
pub const TYPE_C2S_NBT_RESPONSE_START: i32 = 12;
pub const TYPE_C2S_NBT_RESPONSE_DATA: i32 = 13;

/// One `servux:litematics` packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LitematicsPacket {
    /// 1 S2C: the metadata compound ([`metadata_nbt`]).
    Metadata(Vec<u8>),
    /// 2 C2S: a client's metadata request NBT.
    MetadataRequest(Vec<u8>),
    /// 3 C2S: a client asks for one block entity's NBT.
    BlockEntityRequest { transaction: i32, pos: [i32; 3] },
    /// 4 C2S: a client asks for one entity's NBT.
    EntityRequest { transaction: i32, entity_id: i32 },
    /// 5 S2C: a block entity's NBT, sent whole.
    BlockResponseSimple { pos: [i32; 3], nbt: Vec<u8> },
    /// 6 S2C: an entity's NBT, sent whole.
    EntityResponseSimple { entity_id: i32, nbt: Vec<u8> },
    /// 7 C2S: a bulk request for the block entities and entities of one chunk. `nbt` is the
    /// client's request compound; the reply is built by [`bulk_entity_reply_nbt`].
    BulkEntityNbtRequest { chunk: [i32; 2], nbt: Vec<u8> },
    /// 10 S2C: a full NBT response: the transaction id and the NBT, split into type 11
    /// payloads by [`split_nbt_response`]. Encoding it directly writes type 10, the
    /// transaction id and the NBT; the server sends big replies only through the splitter.
    NbtResponseStart { transaction: i32, nbt: Vec<u8> },
    /// 11 S2C: raw bytes of a split response (see [`split_nbt_response`]).
    NbtResponseData(Vec<u8>),
    /// 12 C2S: a client's full NBT response start: transaction id then NBT.
    C2sNbtResponseStart { transaction: i32, nbt: Vec<u8> },
    /// 13 C2S: raw bytes of a split client response.
    C2sNbtResponseData(Vec<u8>),
}

/// Decodes a `servux:litematics` payload: VarInt packet type, then the body.
pub fn litematics_decode(data: &[u8]) -> Result<LitematicsPacket, String> {
    let mut cursor = Cursor::new(data);
    let packet_type = cursor.varint()?;
    match packet_type {
        TYPE_METADATA => Ok(LitematicsPacket::Metadata(cursor.take_nbt_rest()?)),
        TYPE_METADATA_REQUEST => Ok(LitematicsPacket::MetadataRequest(cursor.take_nbt_rest()?)),
        TYPE_BLOCK_ENTITY_REQUEST => {
            let transaction = cursor.varint()?;
            let pos = cursor.block_pos()?;
            Ok(LitematicsPacket::BlockEntityRequest { transaction, pos })
        }
        TYPE_ENTITY_REQUEST => {
            let transaction = cursor.varint()?;
            let entity_id = cursor.varint()?;
            Ok(LitematicsPacket::EntityRequest {
                transaction,
                entity_id,
            })
        }
        TYPE_BLOCK_RESPONSE_SIMPLE => {
            let pos = cursor.block_pos()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(LitematicsPacket::BlockResponseSimple { pos, nbt })
        }
        TYPE_ENTITY_RESPONSE_SIMPLE => {
            let entity_id = cursor.varint()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(LitematicsPacket::EntityResponseSimple { entity_id, nbt })
        }
        TYPE_BULK_ENTITY_NBT_REQUEST => {
            let chunk = cursor.chunk_pos()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(LitematicsPacket::BulkEntityNbtRequest { chunk, nbt })
        }
        TYPE_NBT_RESPONSE_START => {
            let transaction = cursor.varint()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(LitematicsPacket::NbtResponseStart { transaction, nbt })
        }
        TYPE_NBT_RESPONSE_DATA => Ok(LitematicsPacket::NbtResponseData(cursor.rest().to_vec())),
        TYPE_C2S_NBT_RESPONSE_START => {
            let transaction = cursor.varint()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(LitematicsPacket::C2sNbtResponseStart { transaction, nbt })
        }
        TYPE_C2S_NBT_RESPONSE_DATA => {
            Ok(LitematicsPacket::C2sNbtResponseData(cursor.rest().to_vec()))
        }
        other => Err(format!("unknown servux:litematics packet type {other}")),
    }
}

/// Encodes a `servux:litematics` payload: VarInt packet type, then the body. Empty NBT bodies
/// are written as the single End byte `0`, like vanilla's `writeNbt(null)`.
pub fn litematics_encode(packet: &LitematicsPacket) -> Vec<u8> {
    let mut out = Vec::new();
    match packet {
        LitematicsPacket::Metadata(nbt) => {
            write_varint(&mut out, TYPE_METADATA);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::MetadataRequest(nbt) => {
            write_varint(&mut out, TYPE_METADATA_REQUEST);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::BlockEntityRequest { transaction, pos } => {
            write_varint(&mut out, TYPE_BLOCK_ENTITY_REQUEST);
            write_varint(&mut out, *transaction);
            write_block_pos(&mut out, *pos);
        }
        LitematicsPacket::EntityRequest {
            transaction,
            entity_id,
        } => {
            write_varint(&mut out, TYPE_ENTITY_REQUEST);
            write_varint(&mut out, *transaction);
            write_varint(&mut out, *entity_id);
        }
        LitematicsPacket::BlockResponseSimple { pos, nbt } => {
            write_varint(&mut out, TYPE_BLOCK_RESPONSE_SIMPLE);
            write_block_pos(&mut out, *pos);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::EntityResponseSimple { entity_id, nbt } => {
            write_varint(&mut out, TYPE_ENTITY_RESPONSE_SIMPLE);
            write_varint(&mut out, *entity_id);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::BulkEntityNbtRequest { chunk, nbt } => {
            write_varint(&mut out, TYPE_BULK_ENTITY_NBT_REQUEST);
            write_chunk_pos(&mut out, *chunk);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::NbtResponseStart { transaction, nbt } => {
            write_varint(&mut out, TYPE_NBT_RESPONSE_START);
            write_varint(&mut out, *transaction);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::NbtResponseData(bytes) => {
            write_varint(&mut out, TYPE_NBT_RESPONSE_DATA);
            out.extend_from_slice(bytes);
        }
        LitematicsPacket::C2sNbtResponseStart { transaction, nbt } => {
            write_varint(&mut out, TYPE_C2S_NBT_RESPONSE_START);
            write_varint(&mut out, *transaction);
            write_nbt_body(&mut out, nbt);
        }
        LitematicsPacket::C2sNbtResponseData(bytes) => {
            write_varint(&mut out, TYPE_C2S_NBT_RESPONSE_DATA);
            out.extend_from_slice(bytes);
        }
    }
    out
}

/// The `servux:litematics` metadata compound: `name = "litematics"`,
/// `id = "servux:litematics"`, `version = 1`, `servux = SERVUX_MOD_STRING`.
pub fn metadata_nbt() -> Vec<u8> {
    write_network(&compound([
        ("name", Tag::string("litematics")),
        ("id", Tag::string("servux:litematics")),
        ("version", Tag::int(PROTOCOL_VERSION)),
        ("servux", Tag::string(SERVUX_MOD_STRING)),
    ]))
}

/// Splits a full NBT response into `servux:litematics` type 11 payloads with the default
/// payload size ([`MAX_PAYLOAD_PER_PACKET_S2C`]): the buffer `VarInt(transaction) + nbt` is
/// cut into chunks, the first payload starting with the VarInt total length of the buffer.
pub fn split_nbt_response(transaction: i32, nbt: &[u8]) -> Vec<Vec<u8>> {
    split_response_with_limit(transaction, nbt, MAX_PAYLOAD_PER_PACKET_S2C)
}

/// [`split_nbt_response`] with an explicit payload size, for tests and small limits.
///
/// # Panics
///
/// Panics when `limit` is zero.
pub fn split_response_with_limit(transaction: i32, nbt: &[u8], limit: usize) -> Vec<Vec<u8>> {
    let mut buffer = Vec::with_capacity(5 + nbt.len());
    write_varint(&mut buffer, transaction);
    buffer.extend_from_slice(nbt);
    split_s2c_with_limit(&buffer, TYPE_NBT_RESPONSE_DATA, limit)
}

/// The data of a reply to a [`LitematicsPacket::BulkEntityNbtRequest`]: the chunk the client
/// asked about, its block entities' NBT and its entities' NBT (each a complete network-NBT
/// compound encoding with the leading `0x0A` root tag byte, as `horizon-world` writes them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkEntityReply {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub block_entities: Vec<Vec<u8>>,
    pub entities: Vec<Vec<u8>>,
}

impl BulkEntityReply {
    /// Encodes this reply with [`bulk_entity_reply_nbt`].
    pub fn to_nbt(&self) -> Vec<u8> {
        bulk_entity_reply_nbt(
            self.chunk_x,
            self.chunk_z,
            &self.block_entities,
            &self.entities,
        )
    }
}

/// Builds the NBT of the reply to a [`LitematicsPacket::BulkEntityNbtRequest`]:
///
/// ```text
/// { Task: "BulkEntityReply", chunkX: Int, chunkZ: Int,
///   TileEntities: List<Compound>, Entities: List<Compound> }
/// ```
///
/// Each entry of `tile_entities_nbt` and `entities_nbt` is one complete network-NBT compound
/// encoding (root tag byte `0x0A` followed by the compound payload, as `horizon-world`
/// writes). The root tag byte is stripped and the payload spliced in as one element of the
/// matching compound list, so an empty list is written with element type End, as
/// [`Tag::List`] does. The order of the elements is kept.
///
/// # Panics
///
/// Panics when an input is empty or does not start with the Compound tag byte `0x0A`.
pub fn bulk_entity_reply_nbt(
    chunk_x: i32,
    chunk_z: i32,
    tile_entities_nbt: &[Vec<u8>],
    entities_nbt: &[Vec<u8>],
) -> Vec<u8> {
    let tile_entities = compound_payloads(tile_entities_nbt, "TileEntities");
    let entities = compound_payloads(entities_nbt, "Entities");
    let mut out = Vec::new();
    out.push(TAG_COMPOUND);
    write_named_string(&mut out, "Task", "BulkEntityReply");
    write_named_int(&mut out, "chunkX", chunk_x);
    write_named_int(&mut out, "chunkZ", chunk_z);
    write_named_compound_list(&mut out, "TileEntities", &tile_entities);
    write_named_compound_list(&mut out, "Entities", &entities);
    out.push(TAG_END);
    out
}

/// Strips the leading Compound tag byte from each input, panicking on anything else.
fn compound_payloads<'a>(inputs: &'a [Vec<u8>], list_name: &str) -> Vec<&'a [u8]> {
    inputs
        .iter()
        .map(|nbt| {
            let Some((&tag, payload)) = nbt.split_first() else {
                panic!("{list_name} NBT is empty; expected a compound (leading tag 0x0A)");
            };
            if tag != TAG_COMPOUND {
                panic!("{list_name} NBT must be a compound (leading tag 0x0A), got tag type {tag}");
            }
            payload
        })
        .collect()
}

/// Writes a `u16` byte length followed by UTF-8 bytes.
fn write_utf(out: &mut Vec<u8>, s: &str) {
    let len = u16::try_from(s.len()).expect("NBT string longer than 65535 bytes");
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn write_named_string(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(TAG_STRING);
    write_utf(out, name);
    write_utf(out, value);
}

fn write_named_int(out: &mut Vec<u8>, name: &str, value: i32) {
    out.push(TAG_INT);
    write_utf(out, name);
    out.extend_from_slice(&value.to_be_bytes());
}

/// Writes a named `List<Compound>` whose elements are already-encoded compound payloads
/// (without their root tag byte).
fn write_named_compound_list(out: &mut Vec<u8>, name: &str, payloads: &[&[u8]]) {
    out.push(TAG_LIST);
    write_utf(out, name);
    // An empty list has element type End, matching `nbt::Tag::List(vec![])`.
    out.push(if payloads.is_empty() {
        TAG_END
    } else {
        TAG_COMPOUND
    });
    let count = i32::try_from(payloads.len()).expect("bulk reply list longer than i32::MAX");
    out.extend_from_slice(&count.to_be_bytes());
    for payload in payloads {
        out.extend_from_slice(payload);
    }
}

#[cfg(test)]
mod tests {
    use super::super::nbt::test_support::{compound_get, parse_network_exact};
    use super::super::protocol::{MAX_PACKET_S2C, SplitterSession, read_varint};
    use super::*;

    fn sample_packets() -> Vec<(LitematicsPacket, Vec<u8>)> {
        vec![
            (
                LitematicsPacket::Metadata(vec![0x0A, 0x00]),
                vec![1, 0x0A, 0x00],
            ),
            (
                LitematicsPacket::MetadataRequest(vec![0x0A, 0x00]),
                vec![2, 0x0A, 0x00],
            ),
            (
                LitematicsPacket::BlockEntityRequest {
                    transaction: 7,
                    pos: [1, 2, 3],
                },
                vec![3, 7, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02],
            ),
            (
                LitematicsPacket::EntityRequest {
                    transaction: 300,
                    entity_id: 42,
                },
                vec![4, 0xAC, 0x02, 42],
            ),
            (
                LitematicsPacket::BlockResponseSimple {
                    pos: [-1, 64, 200],
                    nbt: vec![0x0A, 0x00],
                },
                vec![
                    5, 0xFF, 0xFF, 0xFF, 0xC0, 0x00, 0x0C, 0x80, 0x40, 0x0A, 0x00,
                ],
            ),
            (
                LitematicsPacket::EntityResponseSimple {
                    entity_id: 128,
                    nbt: vec![0x0A, 0x00],
                },
                vec![6, 0x80, 0x01, 0x0A, 0x00],
            ),
            (
                LitematicsPacket::BulkEntityNbtRequest {
                    chunk: [1, 2],
                    nbt: vec![0x0A, 0x00],
                },
                vec![7, 0, 0, 0, 2, 0, 0, 0, 1, 0x0A, 0x00],
            ),
            (
                LitematicsPacket::NbtResponseStart {
                    transaction: -1,
                    nbt: vec![0x0A, 0x00],
                },
                vec![10, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x0A, 0x00],
            ),
            (
                LitematicsPacket::NbtResponseData(vec![0xDE, 0xAD]),
                vec![11, 0xDE, 0xAD],
            ),
            (
                LitematicsPacket::C2sNbtResponseStart {
                    transaction: 5,
                    nbt: vec![0x0A, 0x00],
                },
                vec![12, 5, 0x0A, 0x00],
            ),
            (
                LitematicsPacket::C2sNbtResponseData(vec![1, 2, 3]),
                vec![13, 1, 2, 3],
            ),
        ]
    }

    #[test]
    fn every_variant_round_trips_with_its_type_id() {
        for (packet, wire) in sample_packets() {
            assert_eq!(litematics_encode(&packet), wire, "encoding {packet:?}");
            assert_eq!(
                litematics_decode(&wire).unwrap(),
                packet,
                "decoding {wire:?}"
            );
        }
    }

    #[test]
    fn bulk_entity_nbt_request_puts_the_chunk_pos_before_the_nbt() {
        let packet = LitematicsPacket::BulkEntityNbtRequest {
            chunk: [-1, 3],
            nbt: vec![0x0A, 0x00],
        };
        let wire = litematics_encode(&packet);
        assert_eq!(wire, [7, 0, 0, 0, 3, 0xFF, 0xFF, 0xFF, 0xFF, 0x0A, 0x00]);
        assert_eq!(litematics_decode(&wire).unwrap(), packet);

        // Missing or truncated chunk position.
        assert!(litematics_decode(&[7]).is_err());
        assert!(litematics_decode(&[7, 0, 0, 0, 3]).is_err());
        // No NBT body after the chunk position reads as a missing NBT (the End tag).
        assert_eq!(
            litematics_decode(&[7, 0, 0, 0, 3, 0xFF, 0xFF, 0xFF, 0xFF]).unwrap(),
            LitematicsPacket::BulkEntityNbtRequest {
                chunk: [-1, 3],
                nbt: vec![0],
            }
        );
        // An invalid NBT root tag after the chunk position is rejected.
        assert!(litematics_decode(&[7, 0, 0, 0, 3, 0, 0, 0, 2, 13]).is_err());
    }

    #[test]
    fn unknown_types_and_bad_nbt_roots_are_rejected() {
        assert!(litematics_decode(&[]).is_err());
        assert!(litematics_decode(&[0x80]).is_err());
        for packet_type in [0i32, 8, 9, 14, 100] {
            let mut wire = Vec::new();
            write_varint(&mut wire, packet_type);
            assert!(litematics_decode(&wire).is_err(), "type {packet_type}");
        }
        assert!(litematics_decode(&[1, 13]).is_err());
        assert!(litematics_decode(&[2, 13]).is_err());
        assert!(litematics_decode(&[10, 1, 13]).is_err());
        assert!(litematics_decode(&[12, 1, 13]).is_err());
    }

    #[test]
    fn empty_nbt_bodies_map_to_end_tag_and_split_data_stays_raw() {
        assert_eq!(
            litematics_encode(&LitematicsPacket::Metadata(Vec::new())),
            [1, 0]
        );
        assert_eq!(
            litematics_decode(&[1]).unwrap(),
            LitematicsPacket::Metadata(vec![0])
        );
        assert_eq!(
            litematics_decode(&[11]).unwrap(),
            LitematicsPacket::NbtResponseData(Vec::new())
        );
        assert_eq!(
            litematics_decode(&[13, 0xFF]).unwrap(),
            LitematicsPacket::C2sNbtResponseData(vec![0xFF])
        );
        assert_eq!(
            litematics_encode(&LitematicsPacket::NbtResponseData(Vec::new())),
            [11]
        );
    }

    #[test]
    fn metadata_nbt_names_litematics_and_the_servux_version() {
        let bytes = metadata_nbt();
        let expected = write_network(&Tag::compound([
            ("name", Tag::string("litematics")),
            ("id", Tag::string("servux:litematics")),
            ("version", Tag::int(1)),
            ("servux", Tag::string(SERVUX_MOD_STRING)),
        ]));
        assert_eq!(bytes, expected);
        let tag = parse_network_exact(&bytes);
        assert_eq!(compound_get(&tag, "name"), &Tag::string("litematics"));
        assert_eq!(compound_get(&tag, "id"), &Tag::string("servux:litematics"));
        assert_eq!(compound_get(&tag, "version"), &Tag::int(1));
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );
    }

    #[test]
    fn split_nbt_response_reassembles_after_the_type_11_payloads() {
        let nbt = write_network(&Tag::compound([("chunkX", Tag::int(4))]));
        let transaction = 300;

        // One payload for a small buffer: type 11, total length, VarInt(300), NBT.
        let payloads = split_nbt_response(transaction, &nbt);
        assert_eq!(payloads.len(), 1);
        let total = (2 + nbt.len()) as u8;
        let mut expected = vec![11, total, 0xAC, 0x02];
        expected.extend_from_slice(&nbt);
        assert_eq!(payloads[0], expected);

        let mut session = SplitterSession::new();
        let buffer = session
            .receive(&payloads[0][1..], MAX_PACKET_S2C)
            .unwrap()
            .expect("a complete split payload");
        let mut cursor = Cursor::new(&buffer);
        assert_eq!(cursor.varint().unwrap(), transaction);
        assert_eq!(cursor.take_nbt_rest().unwrap(), nbt);

        // A small limit spreads it over several type 11 chunks that reassemble.
        let chunks = split_response_with_limit(transaction, &nbt, 5);
        assert!(chunks.len() > 2);
        let mut session = SplitterSession::new();
        let mut result: Option<Vec<u8>> = None;
        for chunk in &chunks {
            let mut pos = 0;
            assert_eq!(read_varint(chunk, &mut pos).unwrap(), 11);
            result = session.receive(&chunk[pos..], MAX_PACKET_S2C).unwrap();
        }
        let buffer = result.expect("all chunks reassemble");
        let mut cursor = Cursor::new(&buffer);
        assert_eq!(cursor.varint().unwrap(), transaction);
        assert_eq!(cursor.take_nbt_rest().unwrap(), nbt);
        assert_eq!(cursor.remaining(), 0);
    }

    #[test]
    fn bulk_reply_splices_block_entity_and_entity_compounds_into_lists() {
        let chest = write_network(&Tag::compound([
            ("id", Tag::string("minecraft:chest")),
            ("LootTableSeed", Tag::long(7)),
        ]));
        let sign = write_network(&Tag::compound([("id", Tag::string("minecraft:sign"))]));
        let pig = write_network(&Tag::compound([
            ("id", Tag::string("minecraft:pig")),
            ("Health", Tag::float(10.0)),
        ]));

        let reply = bulk_entity_reply_nbt(-3, 7, &[chest.clone(), sign.clone()], &[pig.clone()]);
        let via_struct = BulkEntityReply {
            chunk_x: -3,
            chunk_z: 7,
            block_entities: vec![chest.clone(), sign.clone()],
            entities: vec![pig.clone()],
        };
        assert_eq!(via_struct.to_nbt(), reply);
        assert_eq!(reply[0], 0x0A);

        // The reply equals the same compound written with the nbt::Tag encoder.
        let tile_entities = vec![parse_network_exact(&chest), parse_network_exact(&sign)];
        let entities = vec![parse_network_exact(&pig)];
        let expected = write_network(&Tag::compound([
            ("Task", Tag::string("BulkEntityReply")),
            ("chunkX", Tag::int(-3)),
            ("chunkZ", Tag::int(7)),
            ("TileEntities", Tag::List(tile_entities.clone())),
            ("Entities", Tag::List(entities.clone())),
        ]));
        assert_eq!(reply, expected);

        let parsed = parse_network_exact(&reply);
        assert_eq!(
            compound_get(&parsed, "Task"),
            &Tag::string("BulkEntityReply")
        );
        assert_eq!(compound_get(&parsed, "chunkX"), &Tag::int(-3));
        assert_eq!(compound_get(&parsed, "chunkZ"), &Tag::int(7));
        assert_eq!(
            compound_get(&parsed, "TileEntities"),
            &Tag::List(tile_entities)
        );
        assert_eq!(compound_get(&parsed, "Entities"), &Tag::List(entities));
        let Tag::Compound(fields) = &parsed else {
            panic!("bulk reply is not a compound");
        };
        assert_eq!(fields.len(), 5);
    }

    #[test]
    fn bulk_reply_with_empty_lists_uses_the_end_element_type() {
        let reply = bulk_entity_reply_nbt(0, -1, &[], &[]);
        let expected = write_network(&Tag::compound([
            ("Task", Tag::string("BulkEntityReply")),
            ("chunkX", Tag::int(0)),
            ("chunkZ", Tag::int(-1)),
            ("TileEntities", Tag::List(vec![])),
            ("Entities", Tag::List(vec![])),
        ]));
        assert_eq!(reply, expected);

        let parsed = parse_network_exact(&reply);
        assert_eq!(compound_get(&parsed, "chunkX"), &Tag::int(0));
        assert_eq!(compound_get(&parsed, "chunkZ"), &Tag::int(-1));
        assert_eq!(compound_get(&parsed, "TileEntities"), &Tag::List(vec![]));
        assert_eq!(compound_get(&parsed, "Entities"), &Tag::List(vec![]));

        // The TileEntities header: List tag, name, End element type, count 0.
        let mut header = vec![TAG_LIST, 0x00, 0x0C];
        header.extend_from_slice(b"TileEntities");
        header.extend_from_slice(&[TAG_END, 0, 0, 0, 0]);
        assert!(
            reply
                .windows(header.len())
                .any(|window| window == header.as_slice()),
            "missing empty TileEntities header in {reply:?}"
        );
    }

    #[test]
    #[should_panic(expected = "compound")]
    fn bulk_reply_rejects_a_non_compound_response() {
        let _ = bulk_entity_reply_nbt(0, 0, &[vec![0x00]], &[]);
    }

    #[test]
    #[should_panic(expected = "compound")]
    fn bulk_reply_rejects_an_empty_entity_response() {
        let _ = bulk_entity_reply_nbt(0, 0, &[], &[Vec::new()]);
    }
}
