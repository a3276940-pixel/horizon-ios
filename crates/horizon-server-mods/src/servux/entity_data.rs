//! Channels `servux:entity_data` and `servux:tweaks` (protocol version 1): Servux 0.6.1's
//! entity and block-entity NBT sync, shared by MiniHUD's entity data and Tweakeroo.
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
//! | 10 | S2C | VarInt transaction id, NBT (start of a full response) |
//! | 11 | S2C | raw bytes of a split response ([`split_nbt_response`]) |
//! | 12 | C2S | VarInt transaction id, NBT (start of a client response) |
//! | 13 | C2S | raw bytes of a split client response |
//!
//! `servux:tweaks` uses the same payload layout and the same [`EntityDataPacket`] type; its
//! metadata names the channel `"tweaks_data"`, and packet type 7 (a litematics-only request)
//! is not valid there. NBT bodies are opaque network-NBT bytes (root tag type byte + payload,
//! no root name); a missing body decodes as `[0]`, the End tag.
//!
//! A reply too large for one custom payload is sent with Servux's splitter: the buffer
//! `VarInt(transaction) + nbt` is split into type 11 payloads by [`split_nbt_response`],
//! the first carrying the VarInt total length of the buffer.

use super::nbt::{Tag, compound, write_network};
use super::protocol::{
    Cursor, MAX_PAYLOAD_PER_PACKET_S2C, SERVUX_MOD_STRING, split_s2c_with_limit, write_block_pos,
    write_nbt_body, write_varint,
};

/// Protocol version Servux 0.6.1 announces for `servux:entity_data` and `servux:tweaks`.
pub const PROTOCOL_VERSION: i32 = 1;

pub const TYPE_METADATA: i32 = 1;
pub const TYPE_METADATA_REQUEST: i32 = 2;
pub const TYPE_BLOCK_ENTITY_REQUEST: i32 = 3;
pub const TYPE_ENTITY_REQUEST: i32 = 4;
pub const TYPE_BLOCK_RESPONSE_SIMPLE: i32 = 5;
pub const TYPE_ENTITY_RESPONSE_SIMPLE: i32 = 6;
pub const TYPE_NBT_RESPONSE_START: i32 = 10;
pub const TYPE_NBT_RESPONSE_DATA: i32 = 11;
pub const TYPE_C2S_NBT_RESPONSE_START: i32 = 12;
pub const TYPE_C2S_NBT_RESPONSE_DATA: i32 = 13;

/// One `servux:entity_data` or `servux:tweaks` packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntityDataPacket {
    /// 1 S2C: the metadata compound ([`entity_data_metadata_nbt`] / [`tweaks_metadata_nbt`]).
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

/// Decodes a `servux:entity_data` payload: VarInt packet type, then the body.
pub fn entity_data_decode(data: &[u8]) -> Result<EntityDataPacket, String> {
    decode_packet(data, "servux:entity_data")
}

/// Encodes a `servux:entity_data` payload: VarInt packet type, then the body. Empty NBT
/// bodies are written as the single End byte `0`, like vanilla's `writeNbt(null)`.
pub fn entity_data_encode(packet: &EntityDataPacket) -> Vec<u8> {
    encode_packet(packet)
}

/// Decodes a `servux:tweaks` payload. The layout is identical to `servux:entity_data`'s
/// (packet types 1..=6 and 10..=13); type 7 is not a valid tweaks packet.
pub fn tweaks_decode(data: &[u8]) -> Result<EntityDataPacket, String> {
    decode_packet(data, "servux:tweaks")
}

/// Encodes a `servux:tweaks` payload, byte for byte the same layout as
/// [`entity_data_encode`].
pub fn tweaks_encode(packet: &EntityDataPacket) -> Vec<u8> {
    encode_packet(packet)
}

fn decode_packet(data: &[u8], channel: &str) -> Result<EntityDataPacket, String> {
    let mut cursor = Cursor::new(data);
    let packet_type = cursor.varint()?;
    match packet_type {
        TYPE_METADATA => Ok(EntityDataPacket::Metadata(cursor.take_nbt_rest()?)),
        TYPE_METADATA_REQUEST => Ok(EntityDataPacket::MetadataRequest(cursor.take_nbt_rest()?)),
        TYPE_BLOCK_ENTITY_REQUEST => {
            let transaction = cursor.varint()?;
            let pos = cursor.block_pos()?;
            Ok(EntityDataPacket::BlockEntityRequest { transaction, pos })
        }
        TYPE_ENTITY_REQUEST => {
            let transaction = cursor.varint()?;
            let entity_id = cursor.varint()?;
            Ok(EntityDataPacket::EntityRequest {
                transaction,
                entity_id,
            })
        }
        TYPE_BLOCK_RESPONSE_SIMPLE => {
            let pos = cursor.block_pos()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(EntityDataPacket::BlockResponseSimple { pos, nbt })
        }
        TYPE_ENTITY_RESPONSE_SIMPLE => {
            let entity_id = cursor.varint()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(EntityDataPacket::EntityResponseSimple { entity_id, nbt })
        }
        TYPE_NBT_RESPONSE_START => {
            let transaction = cursor.varint()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(EntityDataPacket::NbtResponseStart { transaction, nbt })
        }
        TYPE_NBT_RESPONSE_DATA => Ok(EntityDataPacket::NbtResponseData(cursor.rest().to_vec())),
        TYPE_C2S_NBT_RESPONSE_START => {
            let transaction = cursor.varint()?;
            let nbt = cursor.take_nbt_rest()?;
            Ok(EntityDataPacket::C2sNbtResponseStart { transaction, nbt })
        }
        TYPE_C2S_NBT_RESPONSE_DATA => {
            Ok(EntityDataPacket::C2sNbtResponseData(cursor.rest().to_vec()))
        }
        other => Err(format!("unknown {channel} packet type {other}")),
    }
}

fn encode_packet(packet: &EntityDataPacket) -> Vec<u8> {
    let mut out = Vec::new();
    match packet {
        EntityDataPacket::Metadata(nbt) => {
            write_varint(&mut out, TYPE_METADATA);
            write_nbt_body(&mut out, nbt);
        }
        EntityDataPacket::MetadataRequest(nbt) => {
            write_varint(&mut out, TYPE_METADATA_REQUEST);
            write_nbt_body(&mut out, nbt);
        }
        EntityDataPacket::BlockEntityRequest { transaction, pos } => {
            write_varint(&mut out, TYPE_BLOCK_ENTITY_REQUEST);
            write_varint(&mut out, *transaction);
            write_block_pos(&mut out, *pos);
        }
        EntityDataPacket::EntityRequest {
            transaction,
            entity_id,
        } => {
            write_varint(&mut out, TYPE_ENTITY_REQUEST);
            write_varint(&mut out, *transaction);
            write_varint(&mut out, *entity_id);
        }
        EntityDataPacket::BlockResponseSimple { pos, nbt } => {
            write_varint(&mut out, TYPE_BLOCK_RESPONSE_SIMPLE);
            write_block_pos(&mut out, *pos);
            write_nbt_body(&mut out, nbt);
        }
        EntityDataPacket::EntityResponseSimple { entity_id, nbt } => {
            write_varint(&mut out, TYPE_ENTITY_RESPONSE_SIMPLE);
            write_varint(&mut out, *entity_id);
            write_nbt_body(&mut out, nbt);
        }
        EntityDataPacket::NbtResponseStart { transaction, nbt } => {
            write_varint(&mut out, TYPE_NBT_RESPONSE_START);
            write_varint(&mut out, *transaction);
            write_nbt_body(&mut out, nbt);
        }
        EntityDataPacket::NbtResponseData(bytes) => {
            write_varint(&mut out, TYPE_NBT_RESPONSE_DATA);
            out.extend_from_slice(bytes);
        }
        EntityDataPacket::C2sNbtResponseStart { transaction, nbt } => {
            write_varint(&mut out, TYPE_C2S_NBT_RESPONSE_START);
            write_varint(&mut out, *transaction);
            write_nbt_body(&mut out, nbt);
        }
        EntityDataPacket::C2sNbtResponseData(bytes) => {
            write_varint(&mut out, TYPE_C2S_NBT_RESPONSE_DATA);
            out.extend_from_slice(bytes);
        }
    }
    out
}

/// The metadata compound for an entity-data-family channel: `name`, `id = channel`,
/// `version = 1`, `servux = SERVUX_MOD_STRING`.
pub fn metadata_nbt(name: &str, channel: &str) -> Vec<u8> {
    write_network(&compound([
        ("name", Tag::string(name)),
        ("id", Tag::string(channel)),
        ("version", Tag::int(PROTOCOL_VERSION)),
        ("servux", Tag::string(SERVUX_MOD_STRING)),
    ]))
}

/// The `servux:entity_data` metadata compound: `name = "entity_data"`,
/// `id = "servux:entity_data"`.
pub fn entity_data_metadata_nbt() -> Vec<u8> {
    metadata_nbt("entity_data", "servux:entity_data")
}

/// The `servux:tweaks` metadata compound: `name = "tweaks_data"`, `id = "servux:tweaks"`.
pub fn tweaks_metadata_nbt() -> Vec<u8> {
    metadata_nbt("tweaks_data", "servux:tweaks")
}

/// Splits a full NBT response into `servux:entity_data` / `servux:tweaks` type 11 payloads
/// with the default payload size ([`MAX_PAYLOAD_PER_PACKET_S2C`]): the buffer
/// `VarInt(transaction) + nbt` is cut into chunks, the first payload starting with the VarInt
/// total length of the buffer.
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

#[cfg(test)]
mod tests {
    use super::super::nbt::test_support::{compound_get, parse_network_exact};
    use super::super::protocol::{MAX_PACKET_S2C, SplitterSession, read_varint};
    use super::*;

    fn empty_compound() -> Vec<u8> {
        write_network(&Tag::compound(Vec::<(String, Tag)>::new()))
    }

    fn sample_packets() -> Vec<(EntityDataPacket, Vec<u8>)> {
        vec![
            (
                EntityDataPacket::Metadata(vec![0x0A, 0x00]),
                vec![1, 0x0A, 0x00],
            ),
            (
                EntityDataPacket::MetadataRequest(vec![0x0A, 0x00]),
                vec![2, 0x0A, 0x00],
            ),
            (
                EntityDataPacket::BlockEntityRequest {
                    transaction: 7,
                    pos: [1, 2, 3],
                },
                vec![3, 7, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02],
            ),
            (
                EntityDataPacket::EntityRequest {
                    transaction: 300,
                    entity_id: 42,
                },
                vec![4, 0xAC, 0x02, 42],
            ),
            (
                EntityDataPacket::BlockResponseSimple {
                    pos: [-1, 64, 200],
                    nbt: vec![0x0A, 0x00],
                },
                vec![
                    5, 0xFF, 0xFF, 0xFF, 0xC0, 0x00, 0x0C, 0x80, 0x40, 0x0A, 0x00,
                ],
            ),
            (
                EntityDataPacket::EntityResponseSimple {
                    entity_id: 128,
                    nbt: vec![0x0A, 0x00],
                },
                vec![6, 0x80, 0x01, 0x0A, 0x00],
            ),
            (
                EntityDataPacket::NbtResponseStart {
                    transaction: -1,
                    nbt: vec![0x0A, 0x00],
                },
                vec![10, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x0A, 0x00],
            ),
            (
                EntityDataPacket::NbtResponseData(vec![0xDE, 0xAD]),
                vec![11, 0xDE, 0xAD],
            ),
            (
                EntityDataPacket::C2sNbtResponseStart {
                    transaction: 5,
                    nbt: vec![0x0A, 0x00],
                },
                vec![12, 5, 0x0A, 0x00],
            ),
            (
                EntityDataPacket::C2sNbtResponseData(vec![1, 2, 3]),
                vec![13, 1, 2, 3],
            ),
        ]
    }

    #[test]
    fn every_variant_round_trips_with_its_type_id() {
        for (packet, wire) in sample_packets() {
            assert_eq!(entity_data_encode(&packet), wire, "encoding {packet:?}");
            assert_eq!(
                entity_data_decode(&wire).unwrap(),
                packet,
                "decoding {wire:?}"
            );
        }
    }

    #[test]
    fn block_entity_and_entity_requests_put_the_transaction_before_the_target() {
        assert_eq!(
            entity_data_encode(&EntityDataPacket::BlockEntityRequest {
                transaction: 1,
                pos: [0, 0, 0],
            }),
            [3, 1, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            entity_data_encode(&EntityDataPacket::EntityRequest {
                transaction: 2,
                entity_id: 9,
            }),
            [4, 2, 9]
        );
        // Missing the position / entity id after the transaction id.
        assert!(entity_data_decode(&[3]).is_err());
        assert!(entity_data_decode(&[3, 1]).is_err());
        assert!(entity_data_decode(&[3, 1, 2, 3, 4]).is_err());
        assert!(entity_data_decode(&[4]).is_err());
        assert!(entity_data_decode(&[4, 1]).is_err());
    }

    #[test]
    fn responses_carry_their_nbt_after_the_position_or_entity_id() {
        let nbt = write_network(&Tag::compound([("id", Tag::string("minecraft:chest"))]));
        let packet = EntityDataPacket::BlockResponseSimple {
            pos: [-3, 70, 5],
            nbt: nbt.clone(),
        };
        let wire = entity_data_encode(&packet);
        assert_eq!(wire[0], 5);
        assert_eq!(wire.len(), 1 + 8 + nbt.len());
        assert_eq!(entity_data_decode(&wire).unwrap(), packet);

        let packet = EntityDataPacket::EntityResponseSimple {
            entity_id: 300,
            nbt: nbt.clone(),
        };
        let wire = entity_data_encode(&packet);
        assert_eq!(&wire[..3], &[6u8, 0xAC, 0x02][..]);
        assert_eq!(&wire[3..], nbt.as_slice());
        assert_eq!(entity_data_decode(&wire).unwrap(), packet);

        // Truncated block position or missing body still needs something valid.
        assert!(entity_data_decode(&[5, 0, 0, 0]).is_err());
        assert!(entity_data_decode(&[6]).is_err());
        // A response with no body reads as a missing NBT (the End tag).
        assert_eq!(
            entity_data_decode(&[6, 5]).unwrap(),
            EntityDataPacket::EntityResponseSimple {
                entity_id: 5,
                nbt: vec![0],
            }
        );
    }

    #[test]
    fn empty_nbt_bodies_map_to_the_end_tag_and_split_data_stays_raw() {
        assert_eq!(
            entity_data_decode(&[1]).unwrap(),
            EntityDataPacket::Metadata(vec![0])
        );
        assert_eq!(
            entity_data_encode(&EntityDataPacket::Metadata(Vec::new())),
            [1, 0]
        );
        assert_eq!(
            entity_data_encode(&EntityDataPacket::Metadata(vec![0])),
            [1, 0]
        );
        assert_eq!(
            entity_data_decode(&[2]).unwrap(),
            EntityDataPacket::MetadataRequest(vec![0])
        );
        assert_eq!(
            entity_data_decode(&[10, 3]).unwrap(),
            EntityDataPacket::NbtResponseStart {
                transaction: 3,
                nbt: vec![0],
            }
        );
        assert_eq!(
            entity_data_decode(&[12, 4]).unwrap(),
            EntityDataPacket::C2sNbtResponseStart {
                transaction: 4,
                nbt: vec![0],
            }
        );
        // Types 11 and 13 are raw splitter chunks: empty stays empty.
        assert_eq!(
            entity_data_decode(&[11]).unwrap(),
            EntityDataPacket::NbtResponseData(Vec::new())
        );
        assert_eq!(
            entity_data_decode(&[13]).unwrap(),
            EntityDataPacket::C2sNbtResponseData(Vec::new())
        );
        assert_eq!(
            entity_data_encode(&EntityDataPacket::NbtResponseData(Vec::new())),
            [11]
        );
        assert_eq!(
            entity_data_encode(&EntityDataPacket::C2sNbtResponseData(vec![9])),
            [13, 9]
        );
        // Splitter chunks do not have their bytes interpreted as NBT.
        assert_eq!(
            entity_data_decode(&[11, 0xFF]).unwrap(),
            EntityDataPacket::NbtResponseData(vec![0xFF])
        );
    }

    #[test]
    fn unknown_types_and_bad_nbt_roots_are_rejected() {
        assert!(entity_data_decode(&[]).is_err());
        assert!(entity_data_decode(&[0x80]).is_err());
        for packet_type in [0i32, 7, 8, 9, 14, 100] {
            let mut wire = Vec::new();
            write_varint(&mut wire, packet_type);
            assert!(entity_data_decode(&wire).is_err(), "type {packet_type}");
            assert!(tweaks_decode(&wire).is_err(), "tweaks type {packet_type}");
        }
        // Tag type 13 is not a valid NBT root.
        assert!(entity_data_decode(&[1, 13]).is_err());
        assert!(entity_data_decode(&[2, 13]).is_err());
        assert!(entity_data_decode(&[10, 1, 13]).is_err());
        assert!(entity_data_decode(&[12, 1, 13]).is_err());
        let mut block: Vec<u8> = vec![5, 0, 0, 0, 0, 0, 0, 0, 0];
        block.push(13);
        assert!(entity_data_decode(&block).is_err());
    }

    #[test]
    fn tweaks_uses_the_same_layout_as_entity_data() {
        for (packet, wire) in sample_packets() {
            assert_eq!(tweaks_encode(&packet), wire, "encoding {packet:?}");
            assert_eq!(tweaks_encode(&packet), entity_data_encode(&packet));
            assert_eq!(tweaks_decode(&wire).unwrap(), packet, "decoding {wire:?}");
            assert_eq!(
                tweaks_decode(&wire).unwrap(),
                entity_data_decode(&wire).unwrap()
            );
        }
    }

    #[test]
    fn metadata_nbt_names_the_channel_and_the_servux_version() {
        let entity = entity_data_metadata_nbt();
        let expected = write_network(&Tag::compound([
            ("name", Tag::string("entity_data")),
            ("id", Tag::string("servux:entity_data")),
            ("version", Tag::int(1)),
            ("servux", Tag::string(SERVUX_MOD_STRING)),
        ]));
        assert_eq!(entity, expected);
        let tag = parse_network_exact(&entity);
        assert_eq!(compound_get(&tag, "name"), &Tag::string("entity_data"));
        assert_eq!(compound_get(&tag, "id"), &Tag::string("servux:entity_data"));
        assert_eq!(compound_get(&tag, "version"), &Tag::int(1));
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );

        let tweaks = tweaks_metadata_nbt();
        let tag = parse_network_exact(&tweaks);
        assert_eq!(compound_get(&tag, "name"), &Tag::string("tweaks_data"));
        assert_eq!(compound_get(&tag, "id"), &Tag::string("servux:tweaks"));
        assert_eq!(compound_get(&tag, "version"), &Tag::int(1));
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );
    }

    #[test]
    fn metadata_nbt_builder_uses_the_given_name_and_channel() {
        let bytes = metadata_nbt("hud_metadata", "servux:hud_metadata");
        let tag = parse_network_exact(&bytes);
        assert_eq!(compound_get(&tag, "name"), &Tag::string("hud_metadata"));
        assert_eq!(
            compound_get(&tag, "id"),
            &Tag::string("servux:hud_metadata")
        );
        assert_eq!(compound_get(&tag, "version"), &Tag::int(PROTOCOL_VERSION));
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );
    }

    #[test]
    fn split_nbt_response_writes_type_11_chunks_whose_first_carries_the_total_length() {
        let nbt = write_network(&Tag::compound([("a", Tag::int(1))]));
        // A small response fits one payload: type 11, total length, VarInt(300), NBT.
        let payloads = split_nbt_response(300, &nbt);
        assert_eq!(payloads.len(), 1);
        let total = (2 + nbt.len()) as u8;
        let mut expected = vec![11, total, 0xAC, 0x02];
        expected.extend_from_slice(&nbt);
        assert_eq!(payloads[0], expected);

        let mut session = SplitterSession::new();
        let mut pos = 0;
        assert_eq!(read_varint(&payloads[0], &mut pos).unwrap(), 11);
        let done = session
            .receive(&payloads[0][pos..], MAX_PACKET_S2C)
            .unwrap();
        let buffer = done.expect("a complete split payload");
        let mut cursor = Cursor::new(&buffer);
        assert_eq!(cursor.varint().unwrap(), 300);
        assert_eq!(cursor.take_nbt_rest().unwrap(), nbt);
        assert_eq!(cursor.remaining(), 0);
    }

    #[test]
    fn split_response_with_a_small_limit_reassembles_across_chunks() {
        let nbt = write_network(&Tag::compound([("id", Tag::string("minecraft:pig"))]));
        let transaction = -2;
        let payloads = split_response_with_limit(transaction, &nbt, 3);
        let count = payloads.len();
        assert!(count > 2, "expected several chunks, got {count}");

        let mut session = SplitterSession::new();
        let mut result: Option<Vec<u8>> = None;
        for payload in &payloads {
            let mut pos = 0;
            assert_eq!(read_varint(payload, &mut pos).unwrap(), 11);
            result = session.receive(&payload[pos..], MAX_PACKET_S2C).unwrap();
        }
        let buffer = result.expect("all chunks reassemble");
        let mut cursor = Cursor::new(&buffer);
        assert_eq!(cursor.varint().unwrap(), transaction);
        assert_eq!(cursor.take_nbt_rest().unwrap(), nbt);
        assert_eq!(cursor.remaining(), 0);
    }

    #[test]
    fn split_nbt_response_with_no_nbt_keeps_the_transaction_id() {
        let payloads = split_nbt_response(42, &[]);
        assert_eq!(payloads, vec![vec![11, 1, 42]]);
        let mut session = SplitterSession::new();
        let buffer = session
            .receive(&payloads[0][1..], MAX_PACKET_S2C)
            .unwrap()
            .expect("a complete split payload");
        let mut cursor = Cursor::new(&buffer);
        assert_eq!(cursor.varint().unwrap(), 42);
        assert_eq!(cursor.take_nbt_rest().unwrap(), vec![0]);
    }

    #[test]
    fn split_nbt_response_uses_the_default_payload_limit() {
        let nbt = vec![0x5Au8; MAX_PAYLOAD_PER_PACKET_S2C];
        let payloads = split_nbt_response(1, &nbt);
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0].len(), 1 + 3 + MAX_PAYLOAD_PER_PACKET_S2C);
        assert_eq!(payloads[1].len(), 1 + 1);
        let mut session = SplitterSession::new();
        assert_eq!(
            session.receive(&payloads[0][1..], MAX_PACKET_S2C).unwrap(),
            None
        );
        let done = session
            .receive(&payloads[1][1..], MAX_PACKET_S2C)
            .unwrap()
            .expect("complete after the second payload");
        assert_eq!(done.len(), 1 + MAX_PAYLOAD_PER_PACKET_S2C);
        assert_eq!(done[0], 1);
        assert_eq!(&done[1..], nbt.as_slice());
    }

    #[test]
    fn decoding_a_simple_metadata_packet_reads_back_the_metadata_compound() {
        let metadata = entity_data_metadata_nbt();
        let mut wire = Vec::new();
        write_varint(&mut wire, TYPE_METADATA);
        wire.extend_from_slice(&metadata);
        assert_eq!(
            entity_data_decode(&wire).unwrap(),
            EntityDataPacket::Metadata(metadata)
        );
        // Empty compound is `0A 00`, distinct from a missing body's `00`.
        assert_eq!(empty_compound(), [0x0A, 0x00]);
    }
}
