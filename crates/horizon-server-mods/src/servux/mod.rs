//! Servux 0.6.1's server side as plain wire logic: the plugin channels
//! (`servux:structures`, `servux:hud_metadata`, `servux:entity_data`, `servux:litematics`,
//! `servux:tweaks`, `servux:debug_service`), the packet codecs, the splitter for large
//! payloads, the metadata and structure NBT builders, the litematic parser and placement
//! planner, and the C2S paste upload parsers.
//!
//! The game glue (in `horizon-client`) tracks which channels each player registered through
//! `minecraft:register` / `minecraft:unregister`, decodes the incoming C2S payloads with
//! these modules, gathers the world data, and sends the encoded S2C payloads as play
//! CustomPayload packets. Entity and block-entity NBT is encoded with `horizon-world` and
//! passed in as already-encoded network-NBT bytes.
//!
//! - [`protocol`]: channels, VarInt/string/position codecs, the network-NBT body helpers
//!   and `PacketSplitter` (the splitter and its reassembly session).
//! - [`nbt`]: the minimal NBT writer and reader the metadata, reply and paste builders are
//!   made of.
//! - [`structures`]: channel `servux:structures`, protocol version 2.
//! - [`entity_data`]: channels `servux:entity_data` and `servux:tweaks`, protocol version 1.
//! - [`litematics`]: channel `servux:litematics`, protocol version 1, including the bulk
//!   entity reply builder.
//! - [`debug`]: channel `servux:debug_service`, protocol version 1, a port of `PDebug` /
//!   `HDebug`, plus the vanilla `minecraft:debug/*` payload encoders its debug relay uses.
//! - [`litematic`]: the pure `.litematic` NBT parser, block-state bit array decoder and
//!   WorldEdit-free placement plan.
//! - [`convert`]: vanilla structure NBT and Sponge schematic v2/v3 conversion to a
//!   [`litematic::Litematic`].
//! - [`paste`]: C2S paste upload parsing for litematic, entity/block-entity and tweaks
//!   paste requests.
//! - [`transmit`]: the `Litematic-Transmit*` file-transfer task packets and per-player slice
//!   reassembly sessions.
//!
//! Every multi-byte integer is big-endian, VarInts are Minecraft's LEB128 (at most 5
//! bytes), and a payload is a VarInt packet type followed by the packet body. NBT is
//! Minecraft network NBT (root tag type byte + payload, no root name; an empty compound is
//! `0A 00`, and a missing tag is the single byte `00`).

pub mod convert;
pub mod debug;
pub mod entity_data;
pub mod litematic;
pub mod litematics;
pub mod nbt;
pub mod paste;
pub mod protocol;
pub mod structures;
pub mod transmit;
