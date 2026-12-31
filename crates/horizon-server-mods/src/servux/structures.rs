//! Channel `servux:structures` (protocol version 2): the structure bounding-box metadata
//! MiniHUD reads (`name = "structure_bounding_boxes"`) and the structure data Litematica
//! reads, plus the spawn metadata and weather data packets of Servux 0.6.1.
//!
//! Wire packet types (VarInt at the start of every payload):
//!
//! | id | direction | body |
//! |----|-----------|------|
//! | 1  | S2C | metadata NBT |
//! | 2  | S2C | raw splitter chunk bytes of the structure reply |
//! | 3  | C2S | register (an NBT compound the server ignores) |
//! | 4  | C2S | unregister (trailing body ignored) |
//! | 5  | S2C | structure data start, NBT (sent through the splitter, never raw) |
//! | 10 | S2C | spawn metadata NBT |
//! | 11 | C2S | spawn metadata request NBT |
//! | 12 | S2C | weather data NBT |
//!
//! The structure reply NBT is `{ "Structures": List<Compound> }`; each entry carries the
//! structure `id`, its `ChunkX`/`ChunkZ`, `references` (0), `ExpandBox` (byte) and
//! `Children`, a list of `{ "BB": IntArray[minX, minY, minZ, maxX, maxY, maxZ] }` pieces.

use super::nbt::{Tag, compound, write_network};
use super::protocol::{Cursor, SERVUX_MOD_STRING, split_s2c, write_nbt_body, write_varint};

/// Protocol version Servux 0.6.1 announces for `servux:structures`.
pub const PROTOCOL_VERSION: i32 = 2;

pub const TYPE_METADATA: i32 = 1;
pub const TYPE_STRUCTURE_DATA: i32 = 2;
pub const TYPE_REGISTER: i32 = 3;
pub const TYPE_UNREGISTER: i32 = 4;
pub const TYPE_STRUCTURE_DATA_START: i32 = 5;
pub const TYPE_SPAWN_METADATA: i32 = 10;
pub const TYPE_REQUEST_SPAWN_METADATA: i32 = 11;
pub const TYPE_WEATHER_DATA: i32 = 12;

/// The structures Servux never sends unless the blacklist is disabled or edited.
pub const DEFAULT_BLACKLIST: &[&str] = &["minecraft:buried_treasure"];

/// One `servux:structures` packet, decoded from or to be encoded as a custom payload body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructuresPacket {
    /// 1 S2C: the metadata compound ([`metadata_nbt`]).
    Metadata(Vec<u8>),
    /// 2 S2C: one chunk of a split structure reply, as [`split_structure_data`] builds it.
    StructureData(Vec<u8>),
    /// 3 C2S: a client asked for structure data. Its NBT body is not needed; trailing bytes
    /// are accepted.
    Register,
    /// 4 C2S: a client stopped wanting structure data; trailing bytes are accepted.
    Unregister,
    /// 5 S2C: structure data NBT sent through the splitter (never sent raw).
    StructureDataStart(Vec<u8>),
    /// 10 S2C: spawn metadata NBT.
    SpawnMetadata(Vec<u8>),
    /// 11 C2S: a client's spawn metadata request NBT.
    RequestSpawnMetadata(Vec<u8>),
    /// 12 S2C: weather data NBT.
    WeatherData(Vec<u8>),
}

/// Decodes a `servux:structures` payload: VarInt packet type, then the body.
pub fn structures_decode(data: &[u8]) -> Result<StructuresPacket, String> {
    let mut cursor = Cursor::new(data);
    let packet_type = cursor.varint()?;
    match packet_type {
        TYPE_METADATA => Ok(StructuresPacket::Metadata(cursor.take_nbt_rest()?)),
        TYPE_STRUCTURE_DATA => Ok(StructuresPacket::StructureData(cursor.rest().to_vec())),
        TYPE_REGISTER => Ok(StructuresPacket::Register),
        TYPE_UNREGISTER => Ok(StructuresPacket::Unregister),
        TYPE_STRUCTURE_DATA_START => Ok(StructuresPacket::StructureDataStart(
            cursor.take_nbt_rest()?,
        )),
        TYPE_SPAWN_METADATA => Ok(StructuresPacket::SpawnMetadata(cursor.take_nbt_rest()?)),
        TYPE_REQUEST_SPAWN_METADATA => Ok(StructuresPacket::RequestSpawnMetadata(
            cursor.take_nbt_rest()?,
        )),
        TYPE_WEATHER_DATA => Ok(StructuresPacket::WeatherData(cursor.take_nbt_rest()?)),
        other => Err(format!("unknown servux:structures packet type {other}")),
    }
}

/// Encodes a `servux:structures` payload: VarInt packet type, then the body. NBT bodies that
/// are empty are written as the single End byte `0`, like vanilla's `writeNbt(null)`.
pub fn structures_encode(packet: &StructuresPacket) -> Vec<u8> {
    let mut out = Vec::new();
    match packet {
        StructuresPacket::Metadata(nbt) => {
            write_varint(&mut out, TYPE_METADATA);
            write_nbt_body(&mut out, nbt);
        }
        StructuresPacket::StructureData(bytes) => {
            write_varint(&mut out, TYPE_STRUCTURE_DATA);
            out.extend_from_slice(bytes);
        }
        StructuresPacket::Register => write_varint(&mut out, TYPE_REGISTER),
        StructuresPacket::Unregister => write_varint(&mut out, TYPE_UNREGISTER),
        StructuresPacket::StructureDataStart(nbt) => {
            write_varint(&mut out, TYPE_STRUCTURE_DATA_START);
            write_nbt_body(&mut out, nbt);
        }
        StructuresPacket::SpawnMetadata(nbt) => {
            write_varint(&mut out, TYPE_SPAWN_METADATA);
            write_nbt_body(&mut out, nbt);
        }
        StructuresPacket::RequestSpawnMetadata(nbt) => {
            write_varint(&mut out, TYPE_REQUEST_SPAWN_METADATA);
            write_nbt_body(&mut out, nbt);
        }
        StructuresPacket::WeatherData(nbt) => {
            write_varint(&mut out, TYPE_WEATHER_DATA);
            write_nbt_body(&mut out, nbt);
        }
    }
    out
}

/// The `servux:structures` metadata compound Servux 0.6.1 sends to a client that registers:
/// `name = "structure_bounding_boxes"`, `id = "servux:structures"`, `version = 2`,
/// `servux = SERVUX_MOD_STRING`, `timeout = 600` seconds.
pub fn metadata_nbt() -> Vec<u8> {
    write_network(&compound([
        ("name", Tag::string("structure_bounding_boxes")),
        ("id", Tag::string("servux:structures")),
        ("version", Tag::int(PROTOCOL_VERSION)),
        ("servux", Tag::string(SERVUX_MOD_STRING)),
        ("timeout", Tag::int(600)),
    ]))
}

/// One structure bounding box group: the structure `id`, the chunk its box is filed under,
/// whether the box should be expanded, and its pieces as `[minX, minY, minZ, maxX, maxY,
/// maxZ]` boxes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructureEntry {
    pub id: String,
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub expand_box: bool,
    pub pieces: Vec<[i32; 6]>,
}

/// Builds the NBT of a `servux:structures` reply: `{ "Structures": List<Compound> }` with
/// each entry's `id`, `ChunkX`, `ChunkZ`, `references` (0), `ExpandBox` (byte 1/0) and
/// `Children` list of `{ "BB": IntArray }` piece boxes.
pub fn structure_data_nbt(entries: &[StructureEntry]) -> Vec<u8> {
    let structures = entries
        .iter()
        .map(|entry| {
            let children = entry
                .pieces
                .iter()
                .map(|piece| compound([("BB", Tag::int_array(piece.to_vec()))]))
                .collect::<Vec<_>>();
            compound([
                ("id", Tag::string(entry.id.clone())),
                ("ChunkX", Tag::int(entry.chunk_x)),
                ("ChunkZ", Tag::int(entry.chunk_z)),
                ("references", Tag::int(0)),
                ("ExpandBox", Tag::byte(if entry.expand_box { 1 } else { 0 })),
                ("Children", Tag::List(children)),
            ])
        })
        .collect::<Vec<_>>();
    write_network(&compound([("Structures", Tag::List(structures))]))
}

/// Splits the structure reply NBT into `servux:structures` type 2 payloads for the client's
/// splitter.
pub fn split_structure_data(nbt: &[u8]) -> Vec<Vec<u8>> {
    split_s2c(nbt, TYPE_STRUCTURE_DATA)
}

/// Whether a structure `id` should be sent under Servux's filter rules: an enabled whitelist
/// alone decides (`whitelist.contains(id)`); otherwise an enabled blacklist rejects listed
/// ids; with neither enabled everything is sent.
pub fn should_send_structure(
    id: &str,
    whitelist_enabled: bool,
    whitelist: &[String],
    blacklist_enabled: bool,
    blacklist: &[String],
) -> bool {
    if whitelist_enabled {
        whitelist.iter().any(|allowed| allowed == id)
    } else if blacklist_enabled {
        !blacklist.iter().any(|denied| denied == id)
    } else {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::nbt::test_support::{compound_get, parse_network_exact};
    use super::super::protocol::{
        MAX_PACKET_S2C, SplitterSession, read_varint, split_s2c_with_limit,
    };
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn every_variant_round_trips_with_its_type_id() {
        let nbt = vec![0x0A, 0x00];
        let cases: Vec<(StructuresPacket, Vec<u8>)> = vec![
            (StructuresPacket::Metadata(nbt.clone()), vec![1, 0x0A, 0x00]),
            (
                StructuresPacket::StructureData(vec![0xAA, 0xBB]),
                vec![2, 0xAA, 0xBB],
            ),
            (StructuresPacket::Register, vec![3]),
            (StructuresPacket::Unregister, vec![4]),
            (
                StructuresPacket::StructureDataStart(nbt.clone()),
                vec![5, 0x0A, 0x00],
            ),
            (
                StructuresPacket::SpawnMetadata(nbt.clone()),
                vec![10, 0x0A, 0x00],
            ),
            (
                StructuresPacket::RequestSpawnMetadata(nbt.clone()),
                vec![11, 0x0A, 0x00],
            ),
            (
                StructuresPacket::WeatherData(nbt.clone()),
                vec![12, 0x0A, 0x00],
            ),
        ];
        for (packet, wire) in cases {
            assert_eq!(structures_encode(&packet), wire, "encoding {packet:?}");
            assert_eq!(
                structures_decode(&wire).unwrap(),
                packet,
                "decoding {wire:?}"
            );
        }
    }

    #[test]
    fn unknown_types_and_empty_payloads_are_rejected() {
        assert!(structures_decode(&[]).is_err());
        // Truncated type VarInt.
        assert!(structures_decode(&[0x80]).is_err());
        let cases: &[&[u8]] = &[
            &[0, 0],
            &[6, 0],
            &[7, 0],
            &[8, 0],
            &[9, 0],
            &[13, 0],
            &[99, 0],
        ];
        for data in cases {
            assert!(structures_decode(data).is_err(), "payload {data:?}");
        }
        // An NBT body whose root tag type is not a valid tag.
        assert!(structures_decode(&[1, 30]).is_err());
        assert!(structures_decode(&[5, 30]).is_err());
        assert!(structures_decode(&[10, 30]).is_err());
        assert!(structures_decode(&[11, 30]).is_err());
        assert!(structures_decode(&[12, 30]).is_err());
    }

    #[test]
    fn register_and_unregister_ignore_trailing_body_bytes() {
        // Real clients send an NBT compound with the register request.
        assert_eq!(
            structures_decode(&[3, 0x0A, 0x00]).unwrap(),
            StructuresPacket::Register
        );
        assert_eq!(structures_decode(&[3]).unwrap(), StructuresPacket::Register);
        assert_eq!(
            structures_decode(&[4, 0x0A, 0x00]).unwrap(),
            StructuresPacket::Unregister
        );
        assert_eq!(
            structures_decode(&[4, 1, 2, 3]).unwrap(),
            StructuresPacket::Unregister
        );
        // Our own encoders write just the type; the decoder accepts that too.
        assert_eq!(structures_encode(&StructuresPacket::Register), [3]);
        assert_eq!(structures_encode(&StructuresPacket::Unregister), [4]);
    }

    #[test]
    fn empty_nbt_bodies_use_the_end_tag_byte() {
        assert_eq!(
            structures_encode(&StructuresPacket::Metadata(Vec::new())),
            [1, 0]
        );
        assert_eq!(
            structures_decode(&[1]).unwrap(),
            StructuresPacket::Metadata(vec![0])
        );
        assert_eq!(
            structures_encode(&StructuresPacket::WeatherData(vec![0])),
            [12, 0]
        );
        // Splitter chunks stay raw: no End byte is added.
        assert_eq!(
            structures_encode(&StructuresPacket::StructureData(Vec::new())),
            [2]
        );
    }

    #[test]
    fn metadata_nbt_has_the_structure_bounding_boxes_fields() {
        let bytes = metadata_nbt();
        assert_eq!(bytes[0], 0x0A);
        let tag = parse_network_exact(&bytes);
        assert_eq!(
            compound_get(&tag, "name"),
            &Tag::string("structure_bounding_boxes")
        );
        assert_eq!(compound_get(&tag, "id"), &Tag::string("servux:structures"));
        assert_eq!(compound_get(&tag, "version"), &Tag::int(2));
        assert_eq!(
            compound_get(&tag, "servux"),
            &Tag::string(SERVUX_MOD_STRING)
        );
        assert_eq!(compound_get(&tag, "timeout"), &Tag::int(600));
        let Tag::Compound(entries) = &tag else {
            panic!("metadata is not a compound");
        };
        assert_eq!(entries.len(), 5);
    }

    #[test]
    fn structure_data_encodes_entries_chunks_and_piece_boxes() {
        let entries = [
            StructureEntry {
                id: "minecraft:village_plains".to_owned(),
                chunk_x: -3,
                chunk_z: 12,
                expand_box: true,
                pieces: vec![[-10, 60, 20, -1, 80, 25], [5, 63, 5, 12, 70, 12]],
            },
            StructureEntry {
                id: "minecraft:buried_treasure".to_owned(),
                chunk_x: 0,
                chunk_z: 0,
                expand_box: false,
                pieces: vec![],
            },
        ];
        let bytes = structure_data_nbt(&entries);
        assert_eq!(bytes[0], 0x0A);

        // The same compound built directly with nbt::Tag encodes to the same bytes.
        let expected = Tag::compound([(
            "Structures",
            Tag::list(vec![
                Tag::compound([
                    ("id", Tag::string("minecraft:village_plains")),
                    ("ChunkX", Tag::int(-3)),
                    ("ChunkZ", Tag::int(12)),
                    ("references", Tag::int(0)),
                    ("ExpandBox", Tag::byte(1)),
                    (
                        "Children",
                        Tag::list(vec![
                            Tag::compound([("BB", Tag::int_array([-10, 60, 20, -1, 80, 25]))]),
                            Tag::compound([("BB", Tag::int_array([5, 63, 5, 12, 70, 12]))]),
                        ]),
                    ),
                ]),
                Tag::compound([
                    ("id", Tag::string("minecraft:buried_treasure")),
                    ("ChunkX", Tag::int(0)),
                    ("ChunkZ", Tag::int(0)),
                    ("references", Tag::int(0)),
                    ("ExpandBox", Tag::byte(0)),
                    ("Children", Tag::list(vec![])),
                ]),
            ]),
        )]);
        assert_eq!(bytes, write_network(&expected));

        // And parsing it back reads the fields MiniHUD and Litematica look at.
        let tag = parse_network_exact(&bytes);
        let Tag::List(structures) = compound_get(&tag, "Structures") else {
            panic!("Structures is not a list");
        };
        assert_eq!(structures.len(), 2);

        let first = &structures[0];
        assert_eq!(
            compound_get(first, "id"),
            &Tag::string("minecraft:village_plains")
        );
        assert_eq!(compound_get(first, "ChunkX"), &Tag::int(-3));
        assert_eq!(compound_get(first, "ChunkZ"), &Tag::int(12));
        assert_eq!(compound_get(first, "references"), &Tag::int(0));
        assert_eq!(compound_get(first, "ExpandBox"), &Tag::byte(1));
        let Tag::List(children) = compound_get(first, "Children") else {
            panic!("Children is not a list");
        };
        assert_eq!(children.len(), 2);
        assert_eq!(
            compound_get(&children[0], "BB"),
            &Tag::IntArray(vec![-10, 60, 20, -1, 80, 25])
        );
        assert_eq!(
            compound_get(&children[1], "BB"),
            &Tag::IntArray(vec![5, 63, 5, 12, 70, 12])
        );

        let second = &structures[1];
        assert_eq!(
            compound_get(second, "id"),
            &Tag::string("minecraft:buried_treasure")
        );
        assert_eq!(compound_get(second, "ExpandBox"), &Tag::byte(0));
        assert_eq!(compound_get(second, "Children"), &Tag::List(vec![]));
    }

    #[test]
    fn an_empty_structure_list_is_an_empty_compound_list() {
        let bytes = structure_data_nbt(&[]);
        let expected = write_network(&Tag::compound([("Structures", Tag::list(vec![]))]));
        assert_eq!(bytes, expected);
        let tag = parse_network_exact(&bytes);
        assert_eq!(compound_get(&tag, "Structures"), &Tag::List(vec![]));
    }

    #[test]
    fn split_structure_data_reassembles_through_the_splitter_session() {
        let entries = [StructureEntry {
            id: "minecraft:fortress".to_owned(),
            chunk_x: 4,
            chunk_z: -9,
            expand_box: false,
            pieces: vec![[-10, 50, -10, 4, 70, 4], [2, 50, 2, 20, 64, 20]],
        }];
        let nbt = structure_data_nbt(&entries);

        // The default limit fits this reply in one payload: type 2, the VarInt total length,
        // then the NBT.
        let payloads = split_structure_data(&nbt);
        assert_eq!(payloads.len(), 1);
        let mut pos = 0;
        assert_eq!(read_varint(&payloads[0], &mut pos).unwrap(), 2);
        assert_eq!(pos, 1);
        let mut session = SplitterSession::new();
        let done = session
            .receive(&payloads[0][pos..], MAX_PACKET_S2C)
            .unwrap();
        assert_eq!(done, Some(nbt.clone()));

        // A small limit splits it into several type 2 payloads that reassemble to the NBT.
        let chunks = split_s2c_with_limit(&nbt, 2, 11);
        let count = chunks.len();
        assert!(count > 1, "expected several chunks, got {count}");
        let mut session = SplitterSession::new();
        let mut result: Option<Vec<u8>> = None;
        for chunk in &chunks {
            assert_eq!(chunk[0], 2);
            result = session.receive(&chunk[1..], MAX_PACKET_S2C).unwrap();
        }
        assert_eq!(result, Some(nbt));
    }

    #[test]
    fn should_send_structure_follows_whitelist_then_blacklist() {
        let whitelist = strings(&["minecraft:village_plains", "minecraft:fortress"]);
        let blacklist = strings(DEFAULT_BLACKLIST);

        // Neither list enabled: everything is sent.
        assert!(should_send_structure(
            "minecraft:village_plains",
            false,
            &[],
            false,
            &[]
        ));
        assert!(should_send_structure(
            "minecraft:buried_treasure",
            false,
            &[],
            false,
            &[]
        ));

        // A whitelist alone decides; the blacklist is not consulted while it is enabled.
        assert!(should_send_structure(
            "minecraft:village_plains",
            true,
            &whitelist,
            false,
            &[]
        ));
        assert!(!should_send_structure(
            "minecraft:desert_pyramid",
            true,
            &whitelist,
            false,
            &[]
        ));
        assert!(!should_send_structure(
            "minecraft:village_plains",
            true,
            &[],
            false,
            &[]
        ));
        assert!(should_send_structure(
            "minecraft:village_plains",
            true,
            &whitelist,
            true,
            &blacklist
        ));
        assert!(!should_send_structure(
            "minecraft:desert_pyramid",
            true,
            &whitelist,
            true,
            &blacklist
        ));

        // With no whitelist, an enabled blacklist rejects only the listed ids.
        assert!(!should_send_structure(
            "minecraft:buried_treasure",
            false,
            &[],
            true,
            &blacklist
        ));
        assert!(should_send_structure(
            "minecraft:village_plains",
            false,
            &[],
            true,
            &blacklist
        ));
    }

    #[test]
    fn default_blacklist_holds_buried_treasure() {
        assert_eq!(DEFAULT_BLACKLIST.len(), 1);
        assert_eq!(DEFAULT_BLACKLIST[0], "minecraft:buried_treasure");
        assert!(!should_send_structure(
            DEFAULT_BLACKLIST[0],
            false,
            &[],
            true,
            &strings(DEFAULT_BLACKLIST)
        ));
    }
}
