//! Carpet TIS Addition 1.71.1's `tiscm:network/v1` channel as plain wire logic: the packet
//! ids, the payload codec, the handshake and MSPT-sample NBT, and the per-player supported
//! packet state.
//!
//! Source of everything below (upstream, `Carpet-TIS-Addition` v1.71.1): `TISCMProtocol`,
//! `TISCMCustomPayload`, `TISCMServerPacketHandler`, `TISCMClientPacketHandler`, `NbtUtils`,
//! `NetworkUtils`, `ServerMsptMetricsDataSyncer` and `ServerTickType`.
//!
//! A payload on the channel is a `String packetId` (VarInt UTF-8 byte length followed by the
//! bytes, as `PacketByteBuf.writeString` writes it) followed by a Minecraft network-NBT
//! compound: root type byte `0x0A` then the compound payload with no root name (`0x0A 0x00`
//! is an empty compound). [`decode_nbt`] also accepts the pre-1.20.2 named-root form (`0x0A`,
//! the `u16` root-name length 0, then the payload), as TIS's `NetworkUtils.readNbt` does.
//!
//! Handshake (the server only handles it while rule `tiscmNetworkProtocol` is on; the rule
//! gating belongs to the game glue):
//!
//! 1. C2S `hi`: `{platform_name, platform_version}`.
//! 2. S2C `hello`: `{platform_name: "Carpet TIS Addition", platform_version: "1.71.1"}`.
//! 3. S2C `supported_c2s_packets`: `{supported_c2s_packets: {length: 4, "0": "hi", ...}}`.
//! 4. C2S `supported_s2c_packets`: `{supported_s2c_packets: {length: 7, "0": "hello", ...}}`.
//!
//! The lists are TIS's nested compound (`NbtUtils.stringList2Nbt`), not an NBT list: a
//! `length` Int and string keys `"0"`..`"length-1"`. The server keeps each player's
//! advertised S2C ids until logout ([`TiscmClients`]); a non-handshake S2C packet such as
//! `mspt_metrics_sample` is only sent to players whose set contains it. The handshake S2C
//! packets (`hello`, `supported_c2s_packets`) are always supported ([`S2c::is_handshake`]).
//!
//! `mspt_metrics_sample` carries `{version: 2, millisecond, nanosecond, type}` with the four
//! lowercased `ServerTickType` names (`full_tick`, `tick_server_method`, `scheduled_tasks`,
//! `idle`); [`mspt_metrics_sample_nbt`] builds it. Sending at most one sample per server tick
//! and type, and the `syncServerMsptMetricsData` / `tiscmNetworkProtocol` rule checks, belong
//! to the game glue.

use std::collections::{HashMap, HashSet};

use crate::servux::nbt::{TAG_COMPOUND, Tag, compound, parse_network_exact, write_network};
use crate::servux::protocol::{Cursor, write_nbt_body, write_string};

/// The custom payload channel of the TISCM network protocol.
pub const CHANNEL: &str = "tiscm:network/v1";
/// `TISCMProtocol.PLATFORM_NAME` (`CarpetTISAdditionMod.MOD_NAME`).
pub const PLATFORM_NAME: &str = "Carpet TIS Addition";
/// `TISCMProtocol.PLATFORM_VERSION` (Carpet TIS Addition's version).
pub const PLATFORM_VERSION: &str = "1.71.1";
/// `ServerMsptMetricsDataSyncer`: the `version` field of an `mspt_metrics_sample`.
pub const MSPT_SAMPLE_VERSION: i32 = 2;

const NANOS_PER_MILLI: i64 = 1_000_000;
/// Vanilla `FriendlyByteBuf.readUtf()`'s default character limit, used for the packet id.
const MAX_PACKET_ID_CHARS: usize = 32767;

// C2S packet ids (`TISCMProtocol.C2S`, enum order).
pub const C2S_HI: &str = "hi";
pub const C2S_SUPPORTED_S2C_PACKETS: &str = "supported_s2c_packets";
pub const C2S_SPEED_TEST_UPLOAD_PAYLOAD: &str = "speed_test_upload_payload";
pub const C2S_SPEED_TEST_PING: &str = "speed_test_ping";

// S2C packet ids (`TISCMProtocol.S2C`, enum order).
pub const S2C_HELLO: &str = "hello";
pub const S2C_SUPPORTED_C2S_PACKETS: &str = "supported_c2s_packets";
pub const S2C_MSPT_METRICS_SAMPLE: &str = "mspt_metrics_sample";
pub const S2C_SPEED_TEST_DOWNLOAD_PAYLOAD: &str = "speed_test_download_payload";
pub const S2C_SPEED_TEST_UPLOAD_REQUEST: &str = "speed_test_upload_request";
pub const S2C_SPEED_TEST_PING: &str = "speed_test_ping";
pub const S2C_SPEED_TEST_ABORT: &str = "speed_test_abort";

/// The C2S ids in `TISCMProtocol.C2S.ID_MAP` order, as the server sends them in its
/// `supported_c2s_packets` reply.
pub const SUPPORTED_C2S_IDS: [&str; 4] = [
    C2S_HI,
    C2S_SUPPORTED_S2C_PACKETS,
    C2S_SPEED_TEST_UPLOAD_PAYLOAD,
    C2S_SPEED_TEST_PING,
];

/// The S2C ids in `TISCMProtocol.S2C.ID_MAP` order, as a TIS client sends them in its
/// `supported_s2c_packets` reply.
pub const SUPPORTED_S2C_IDS: [&str; 7] = [
    S2C_HELLO,
    S2C_SUPPORTED_C2S_PACKETS,
    S2C_MSPT_METRICS_SAMPLE,
    S2C_SPEED_TEST_DOWNLOAD_PAYLOAD,
    S2C_SPEED_TEST_UPLOAD_REQUEST,
    S2C_SPEED_TEST_PING,
    S2C_SPEED_TEST_ABORT,
];

/// A client-to-server `tiscm:network/v1` packet (`TISCMProtocol.C2S`); its wire id is the
/// lowercase enum name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum C2s {
    Hi,
    SupportedS2cPackets,
    SpeedTestUploadPayload,
    SpeedTestPing,
}

impl C2s {
    pub const ALL: [C2s; 4] = [
        C2s::Hi,
        C2s::SupportedS2cPackets,
        C2s::SpeedTestUploadPayload,
        C2s::SpeedTestPing,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            C2s::Hi => C2S_HI,
            C2s::SupportedS2cPackets => C2S_SUPPORTED_S2C_PACKETS,
            C2s::SpeedTestUploadPayload => C2S_SPEED_TEST_UPLOAD_PAYLOAD,
            C2s::SpeedTestPing => C2S_SPEED_TEST_PING,
        }
    }

    /// `TISCMProtocol.C2S.fromId`.
    pub fn parse(id: &str) -> Option<C2s> {
        Self::ALL.into_iter().find(|packet| packet.as_str() == id)
    }

    /// `TISCMProtocol.C2S.isHandshake`: `hi` and `supported_s2c_packets`.
    pub fn is_handshake(self) -> bool {
        matches!(self, C2s::Hi | C2s::SupportedS2cPackets)
    }
}

/// A server-to-client `tiscm:network/v1` packet (`TISCMProtocol.S2C`); its wire id is the
/// lowercase enum name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum S2c {
    Hello,
    SupportedC2sPackets,
    MsptMetricsSample,
    SpeedTestDownloadPayload,
    SpeedTestUploadRequest,
    SpeedTestPing,
    SpeedTestAbort,
}

impl S2c {
    pub const ALL: [S2c; 7] = [
        S2c::Hello,
        S2c::SupportedC2sPackets,
        S2c::MsptMetricsSample,
        S2c::SpeedTestDownloadPayload,
        S2c::SpeedTestUploadRequest,
        S2c::SpeedTestPing,
        S2c::SpeedTestAbort,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            S2c::Hello => S2C_HELLO,
            S2c::SupportedC2sPackets => S2C_SUPPORTED_C2S_PACKETS,
            S2c::MsptMetricsSample => S2C_MSPT_METRICS_SAMPLE,
            S2c::SpeedTestDownloadPayload => S2C_SPEED_TEST_DOWNLOAD_PAYLOAD,
            S2c::SpeedTestUploadRequest => S2C_SPEED_TEST_UPLOAD_REQUEST,
            S2c::SpeedTestPing => S2C_SPEED_TEST_PING,
            S2c::SpeedTestAbort => S2C_SPEED_TEST_ABORT,
        }
    }

    /// `TISCMProtocol.S2C.fromId`.
    pub fn parse(id: &str) -> Option<S2c> {
        Self::ALL.into_iter().find(|packet| packet.as_str() == id)
    }

    /// `TISCMProtocol.S2C.isHandshake`: `hello` and `supported_c2s_packets`. TIS's
    /// `doesClientSupport` answers true for these two without a stored set.
    pub fn is_handshake(self) -> bool {
        matches!(self, S2c::Hello | S2c::SupportedC2sPackets)
    }
}

/// The `type` of an `mspt_metrics_sample`: vanilla's `ServerTickType` (backported by TIS for
/// older versions), lowercased on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MsptKind {
    FullTick,
    TickServerMethod,
    ScheduledTasks,
    Idle,
}

impl MsptKind {
    /// The four `ServerTickType` values in ordinal order.
    pub const ALL: [MsptKind; 4] = [
        MsptKind::FullTick,
        MsptKind::TickServerMethod,
        MsptKind::ScheduledTasks,
        MsptKind::Idle,
    ];

    /// `ServerTickType.toString().toLowerCase()`.
    pub fn as_str(self) -> &'static str {
        match self {
            MsptKind::FullTick => "full_tick",
            MsptKind::TickServerMethod => "tick_server_method",
            MsptKind::ScheduledTasks => "scheduled_tasks",
            MsptKind::Idle => "idle",
        }
    }

    /// Parses a wire `type` name (the server only writes the four lowercase names).
    pub fn parse(name: &str) -> Option<MsptKind> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

/// The fields of a C2S `hi` packet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformInfo {
    pub platform_name: String,
    pub platform_version: String,
}

/// Decodes one `tiscm:network/v1` payload: the packet id string, then the network-NBT
/// compound.
pub fn decode_payload(bytes: &[u8]) -> Result<(String, Tag), String> {
    let mut cursor = Cursor::new(bytes);
    let packet_id = cursor.string(MAX_PACKET_ID_CHARS)?;
    let nbt = decode_nbt(cursor.rest())?;
    Ok((packet_id, nbt))
}

/// Decodes a network-NBT compound from the channel: root tag byte then the unnamed payload.
/// On a failed modern parse, a pre-1.20.2 old-style root (`0x0A`, the `u16` root-name length
/// 0, then the payload) is also accepted, as `NetworkUtils.readNbt` does. A root that is not
/// a compound is an error.
pub fn decode_nbt(data: &[u8]) -> Result<Tag, String> {
    let tag = match parse_network_exact(data) {
        Ok(tag) => tag,
        Err(network_error) => {
            if data.len() > 2 && data[0] == TAG_COMPOUND && data[1] == 0 && data[2] == 0 {
                // Old-style named root with the empty root name: skip the two length bytes
                // and parse the remaining compound payload as an unnamed network NBT root.
                let mut shifted = Vec::with_capacity(data.len() - 2);
                shifted.push(TAG_COMPOUND);
                shifted.extend_from_slice(&data[3..]);
                parse_network_exact(&shifted)?
            } else {
                return Err(network_error);
            }
        }
    };
    if matches!(tag, Tag::Compound(_)) {
        Ok(tag)
    } else {
        Err("TISCM protocol NBT root is not a compound".to_owned())
    }
}

/// Encodes a `tiscm:network/v1` payload: the packet id string followed by `nbt_bytes`, the
/// network-NBT body. An empty body is written as the single End byte `0`, like vanilla's
/// `writeNbt(null)`.
pub fn encode_payload(packet_id: &str, nbt_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(packet_id.len() + nbt_bytes.len() + 6);
    write_string(&mut out, packet_id);
    write_nbt_body(&mut out, nbt_bytes);
    out
}

/// Builds TIS's string list (`NbtUtils.stringList2Nbt`): a compound of `length` (Int) and the
/// strings under keys `"0"`..`"length-1"`.
fn string_list_tag(ids: &[&str]) -> Tag {
    let mut entries: Vec<(String, Tag)> = Vec::with_capacity(ids.len() + 1);
    let length = i32::try_from(ids.len()).expect("TISCM string list longer than i32::MAX");
    entries.push(("length".to_owned(), Tag::int(length)));
    for (index, id) in ids.iter().enumerate() {
        entries.push((index.to_string(), Tag::str(*id)));
    }
    Tag::Compound(entries)
}

/// The S2C `hello` body: the server's platform name and version.
pub fn hello_nbt() -> Vec<u8> {
    write_network(&compound([
        ("platform_name", Tag::str(PLATFORM_NAME)),
        ("platform_version", Tag::str(PLATFORM_VERSION)),
    ]))
}

/// The S2C `supported_c2s_packets` body: `{supported_c2s_packets: stringList}`.
pub fn supported_c2s_nbt() -> Vec<u8> {
    write_network(&compound([(
        "supported_c2s_packets",
        string_list_tag(&SUPPORTED_C2S_IDS),
    )]))
}

/// The canonical C2S `supported_s2c_packets` body a TIS client sends after `hello`:
/// `{supported_s2c_packets: stringList}`. The server never sends this; kept for protocol
/// fixtures and tests.
pub fn supported_s2c_nbt() -> Vec<u8> {
    write_network(&compound([(
        "supported_s2c_packets",
        string_list_tag(&SUPPORTED_S2C_IDS),
    )]))
}

/// The S2C `mspt_metrics_sample` body: `version` Int 2, `millisecond` Long (nanosecond /
/// 1,000,000, integer division as TIS computes it), `nanosecond` Long and `type` String.
pub fn mspt_metrics_sample_nbt(nanosecond: i64, kind: MsptKind) -> Vec<u8> {
    write_network(&compound([
        ("version", Tag::int(MSPT_SAMPLE_VERSION)),
        ("millisecond", Tag::long(nanosecond / NANOS_PER_MILLI)),
        ("nanosecond", Tag::long(nanosecond)),
        ("type", Tag::str(kind.as_str())),
    ]))
}

// ---------------------------------------------------------------------------------------------
// Speed test (`/speedtest`, TISCM `speed_test_*` packets)
// ---------------------------------------------------------------------------------------------

/// The `buf` ByteArray length of TIS's speed-test payload: 16 KiB minus the 60 bytes of the
/// custom payload's packet id and NBT header (`SpeedTestPayload.BUF_SIZE`).
pub const SPEED_TEST_PAYLOAD_BUF_LEN: usize = 16 * 1024 - 60;
/// One speed-test payload packet counts as 16 KiB on the wire (1 MiB = 64 packets).
pub const SPEED_TEST_PACKET_BYTES: u64 = 16 * 1024;
/// Payload packets TIS sends before the first pong round trip (the initial burst).
pub const SPEED_TEST_INITIAL_BURST: u32 = 3;
/// TIS sends a ping after every 16 payloads and after the final payload.
pub const SPEED_TEST_PING_INTERVAL_PACKETS: u32 = 16;
/// The `type` field of a speed-test ping (server to client).
pub const SPEED_TEST_PING_TYPE: &str = "ping";
/// The `type` field of a speed-test pong (client to server, or the server's answer to a C2S
/// ping).
pub const SPEED_TEST_PONG_TYPE: &str = "pong";

/// TIS's speed-test validation texts (`en_us`).
pub const SPEED_TEST_PROTOCOL_DISABLED_TEXT: &str =
    "Rule tiscmNetworkProtocol is disabled. You need to enable it to start a speed test";
pub const SPEED_TEST_UNSUPPORTED_CLIENT_TEXT: &str = "Client does not support TISCM speed test. Please install or update the Carpet TIS Addition mod";
pub const SPEED_TEST_ONGOING_TEXT: &str =
    "You have ongoing speed test, please wait until existing test finishes";

/// The deterministic `buf` content of a speed-test payload packet. TIS's client only checks the
/// buffer length/count, and upload counts each packet as 16 KiB whatever `buf` holds, so a
/// simple arithmetic pattern gives reproducible tests without an RNG dependency.
pub fn speed_test_payload_buffer() -> Vec<u8> {
    (0..SPEED_TEST_PAYLOAD_BUF_LEN)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(17))
        .collect()
}

/// The S2C `speed_test_download_payload` / C2S `speed_test_upload_payload` body:
/// `{buf: ByteArray}` of [`SPEED_TEST_PAYLOAD_BUF_LEN`] deterministic bytes.
pub fn speed_test_payload_nbt() -> Vec<u8> {
    write_network(&compound([(
        "buf",
        Tag::byte_array(speed_test_payload_buffer()),
    )]))
}

/// The S2C `speed_test_upload_request` body: `{size_mb: Int}`.
pub fn speed_test_upload_request_nbt(size_mb: i32) -> Vec<u8> {
    write_network(&compound([("size_mb", Tag::int(size_mb))]))
}

/// The S2C/C2S `speed_test_ping` body: `{type: String, magic: Long, timestamp: Long}`.
pub fn speed_test_ping_nbt(kind: &str, magic: i64, timestamp: i64) -> Vec<u8> {
    write_network(&compound([
        ("type", Tag::str(kind)),
        ("magic", Tag::long(magic)),
        ("timestamp", Tag::long(timestamp)),
    ]))
}

/// The pong body: the ping's `magic` and `timestamp` copied, `type` set to `"pong"`.
pub fn speed_test_pong_nbt(magic: i64, timestamp: i64) -> Vec<u8> {
    speed_test_ping_nbt(SPEED_TEST_PONG_TYPE, magic, timestamp)
}

/// The S2C `speed_test_abort` body: an empty compound, the two bytes `0x0A 0x00`.
pub fn speed_test_abort_nbt() -> Vec<u8> {
    write_network(&Tag::Compound(Vec::new()))
}

/// A decoded C2S/S2C `speed_test_ping` compound (`type`, `magic`, `timestamp`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpeedTestPing {
    pub kind: String,
    pub magic: i64,
    pub timestamp: i64,
}

/// A number tag as an `i64`, as vanilla's `CompoundTag.getLong` accepts any numeric tag.
fn as_i64(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Byte(value) => Some(i64::from(*value)),
        Tag::Short(value) => Some(i64::from(*value)),
        Tag::Int(value) => Some(i64::from(*value)),
        Tag::Long(value) => Some(*value),
        _ => None,
    }
}

/// Reads a `speed_test_upload_request` compound: `size_mb` is an Int; a missing or non-Int
/// `size_mb` reads as 0.
pub fn parse_speed_test_upload_request(nbt: &Tag) -> i32 {
    match nbt.get("size_mb") {
        Some(Tag::Int(size)) => *size,
        _ => 0,
    }
}

/// Reads a `speed_test_ping` / pong compound: `type` is a String (missing or non-string reads
/// empty, as `NbtUtils.getStringOrEmpty`), `magic` and `timestamp` are Longs (missing or
/// non-numeric reads 0).
pub fn parse_speed_test_ping(nbt: &Tag) -> SpeedTestPing {
    SpeedTestPing {
        kind: nbt
            .get("type")
            .and_then(Tag::as_str)
            .unwrap_or_default()
            .to_owned(),
        magic: nbt.get("magic").and_then(as_i64).unwrap_or(0),
        timestamp: nbt.get("timestamp").and_then(as_i64).unwrap_or(0),
    }
}

/// The `buf` bytes of a speed-test payload compound, or an empty slice when `buf` is missing or
/// not a ByteArray. Receivers count packets, not buffer content.
pub fn parse_speed_test_payload_buf(nbt: &Tag) -> &[u8] {
    match nbt.get("buf") {
        Some(Tag::ByteArray(buf)) => buf.as_slice(),
        _ => &[],
    }
}

/// Packets in a `size_mb` MiB speed test: `(size_mb << 20) / 16384`, i.e. 64 per MiB
/// (1 MiB = 64, 10 MiB = 640). `None` for a non-positive size or an overflowing count.
pub fn speed_test_packet_count(size_mb: i32) -> Option<u32> {
    if size_mb <= 0 {
        return None;
    }
    let bytes = i64::from(size_mb).checked_mul(1_i64 << 20)?;
    let count = bytes / SPEED_TEST_PACKET_BYTES as i64;
    u32::try_from(count).ok()
}

/// The total payload bytes of a `size_mb` MiB test (`packet_count * 16384`), or `None` as for
/// [`speed_test_packet_count`].
pub fn speed_test_total_bytes(size_mb: i32) -> Option<u64> {
    speed_test_packet_count(size_mb).map(|count| u64::from(count) * SPEED_TEST_PACKET_BYTES)
}

/// One step of the download sender's cadence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadStep {
    /// Send the next `speed_test_download_payload` packet.
    Payload,
    /// Send a `speed_test_ping` and wait for its pong before continuing.
    Ping,
    /// A ping is in flight; nothing more can be sent until its pong arrives.
    Wait,
    /// Every payload packet was sent and its final ping answered.
    Done,
}

/// TIS's download payload sender cadence as a pure state machine.
///
/// The test starts with a burst of up to [`SPEED_TEST_INITIAL_BURST`] payloads (the caller
/// sends that many from [`Self::burst_remaining`]); after each payload is processed the next is
/// sent by [`Self::next_step`], except that after every [`SPEED_TEST_PING_INTERVAL_PACKETS`]th
/// payload and after the final payload a ping is sent and the sender waits for its pong
/// ([`DownloadStep::Ping`], then [`DownloadStep::Wait`] until [`Self::on_pong`]). Once the
/// final pong has arrived the sender reports [`DownloadStep::Done`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadSender {
    packet_count: u32,
    sent: u32,
    burst_remaining: u32,
    awaiting_pong: bool,
    last_pinged_at: u32,
}

impl DownloadSender {
    pub fn new(packet_count: u32) -> Self {
        DownloadSender {
            packet_count,
            sent: 0,
            burst_remaining: packet_count.min(SPEED_TEST_INITIAL_BURST),
            awaiting_pong: false,
            last_pinged_at: 0,
        }
    }

    pub fn packet_count(&self) -> u32 {
        self.packet_count
    }

    /// How many payloads have been sent so far.
    pub fn sent(&self) -> u32 {
        self.sent
    }

    /// Payload packets still in the initial burst (up to 3, none once sent).
    pub fn burst_remaining(&self) -> u32 {
        self.burst_remaining
    }

    /// Whether a ping was sent and its pong is still awaited.
    pub fn awaiting_pong(&self) -> bool {
        self.awaiting_pong
    }

    /// Whether every payload was sent and its final ping was answered.
    pub fn is_done(&self) -> bool {
        self.sent == self.packet_count
            && !self.awaiting_pong
            && (self.packet_count == 0 || self.last_pinged_at == self.sent)
    }

    /// Whether a ping is due now: after every 16th payload and after the final
    /// payload, once per sent count, unless a pong is already awaited.
    pub fn ping_due(&self) -> bool {
        !self.awaiting_pong
            && self.sent > 0
            && self.last_pinged_at != self.sent
            && (self.sent.is_multiple_of(SPEED_TEST_PING_INTERVAL_PACKETS)
                || self.sent == self.packet_count)
    }

    /// The next action the download sender takes. `Payload` advances the sent count; `Ping`
    /// sets `awaiting_pong` (the caller sends a ping with a fresh magic/timestamp and waits for
    /// its pong before calling [`Self::on_pong`]).
    pub fn next_step(&mut self) -> DownloadStep {
        if self.awaiting_pong {
            return DownloadStep::Wait;
        }
        if self.ping_due() {
            self.last_pinged_at = self.sent;
            self.awaiting_pong = true;
            return DownloadStep::Ping;
        }
        if self.sent == self.packet_count {
            return DownloadStep::Done;
        }
        self.sent += 1;
        if self.burst_remaining > 0 {
            self.burst_remaining -= 1;
        }
        DownloadStep::Payload
    }

    /// The pong of the ping sent by `next_step` arrived. Returns whether a pong was awaited.
    pub fn on_pong(&mut self) -> bool {
        let was_waiting = self.awaiting_pong;
        self.awaiting_pong = false;
        was_waiting
    }
}

/// The `/speedtest` text for a test size above the rule's maximum.
pub fn speed_test_size_too_large_text(size_mb: i32, max_mb: i32) -> String {
    format!("Test size {size_mb}MiB too large. Should not be greater than {max_mb}MiB")
}

/// `Test start, size: <size>MiB`.
pub fn speed_test_start_text(size_mb: i32) -> String {
    format!("Test start, size: {size_mb}MiB")
}

/// The ~1/s progress line: a 40-character bar, the percentage and the current speed.
pub fn speed_test_progress_text(
    processed_bytes: u64,
    total_bytes: u64,
    speed_mib_per_sec: f64,
) -> String {
    let percent = if total_bytes == 0 {
        100
    } else {
        ((u128::from(processed_bytes) * 100) / u128::from(total_bytes)).min(100) as u32
    };
    let filled = if total_bytes == 0 {
        40
    } else {
        ((u128::from(processed_bytes) * 40) / u128::from(total_bytes)).min(40) as usize
    };
    let mut bar = String::with_capacity(42);
    bar.push('[');
    bar.push_str(&"#".repeat(filled));
    bar.push_str(&".".repeat(40 - filled));
    bar.push(']');
    format!("{bar} {percent}% {speed_mib_per_sec:.2}MiB/s")
}

/// `Test completed, processed <processed>MiB, cost: <cost>s, speed: <speed>MiB/s`.
pub fn speed_test_done_text(processed_mib: i32, cost_secs: f64, speed_mib_per_sec: f64) -> String {
    format!(
        "Test completed, processed {processed_mib}MiB, cost: {cost_secs:.2}s, speed: {speed_mib_per_sec:.2}MiB/s"
    )
}

/// `#<round> Pinging client ... <millis>ms`.
pub fn speed_test_ping_text(round: u32, millis: u64) -> String {
    format!("#{round} Pinging client ... {millis}ms")
}

/// `Test completed, count: <count>, average ping: <average>ms`.
pub fn speed_test_ping_done_text(count: u32, average_ms: f64) -> String {
    format!("Test completed, count: {count}, average ping: {average_ms:.2}ms")
}

/// The last completed server tick timings the dedicated server loop measured, for the
/// `mspt_metrics_sample` packets: all four `ServerTickType` kinds (`tick_server_method`,
/// `scheduled_tasks`, `idle`, `full_tick`). Unmeasured types fall back to the caller's value
/// or are derived from the others (see [`MsptTimings::samples`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MsptTimings {
    /// Wall time around the server tick method invocation, excluding the wait for the next tick.
    pub tick_server_method: Option<i64>,
    /// Wall time of post-tick / scheduled work between the tick method and the wait for the next tick.
    pub scheduled_tasks: Option<i64>,
    /// Wall time waiting for the next server tick.
    pub idle: Option<i64>,
    /// Wall time of the whole server loop iteration, including the wait for the next tick.
    pub full_tick: Option<i64>,
}

impl MsptTimings {
    /// The nanoseconds to send for `kind`: the measured value when present, else `fallback`
    /// (the clock's rolling average on paths that do not record exact timings). Clamped to 0.
    pub fn nanos_for(&self, kind: MsptKind, fallback: i64) -> i64 {
        let measured = match kind {
            MsptKind::TickServerMethod => self.tick_server_method,
            MsptKind::ScheduledTasks => self.scheduled_tasks,
            MsptKind::Idle => self.idle,
            MsptKind::FullTick => self.full_tick,
        };
        measured.unwrap_or(fallback).max(0)
    }

    /// The four samples sent each tick, in the order the server sends them:
    /// `tick_server_method`, `scheduled_tasks`, `idle`, then `full_tick`. Unmeasured
    /// `tick_server_method` and `full_tick` use `fallback`, an unmeasured `idle` is 0, and an
    /// unmeasured `scheduled_tasks` is the remainder `full_tick - tick_server_method - idle`
    /// (at least 0).
    pub fn samples(&self, fallback: i64) -> [(MsptKind, i64); 4] {
        let method = self.nanos_for(MsptKind::TickServerMethod, fallback);
        let full = self.nanos_for(MsptKind::FullTick, fallback);
        let idle = self.nanos_for(MsptKind::Idle, 0);
        let scheduled = self.nanos_for(MsptKind::ScheduledTasks, (full - method - idle).max(0));
        [
            (MsptKind::TickServerMethod, method),
            (MsptKind::ScheduledTasks, scheduled),
            (MsptKind::Idle, idle),
            (MsptKind::FullTick, full),
        ]
    }
}

/// The two S2C payloads the server sends in reply to a C2S `hi`, in order: `hello`, then
/// `supported_c2s_packets`.
pub fn hello_replies() -> Vec<Vec<u8>> {
    vec![
        encode_payload(S2C_HELLO, &hello_nbt()),
        encode_payload(S2C_SUPPORTED_C2S_PACKETS, &supported_c2s_nbt()),
    ]
}

/// Reads the platform fields of a C2S `hi` compound (`NbtUtils.getStringOrEmpty`: a missing
/// or non-string field reads as an empty string).
pub fn parse_platform_info(nbt: &Tag) -> PlatformInfo {
    PlatformInfo {
        platform_name: nbt
            .get("platform_name")
            .and_then(Tag::as_str)
            .unwrap_or_default()
            .to_owned(),
        platform_version: nbt
            .get("platform_version")
            .and_then(Tag::as_str)
            .unwrap_or_default()
            .to_owned(),
    }
}

/// Whether a canonical decimal list index key (`"0"`, `"1"`, ...) names `index`.
fn list_index(key: &str) -> Option<i32> {
    if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let index: i32 = key.parse().ok()?;
    if index < 0 || index.to_string().as_str() != key {
        return None;
    }
    Some(index)
}

/// Parses a C2S `supported_s2c_packets` compound (`{supported_s2c_packets: {length: Int,
/// "0": String, ...}}`) into its known S2C packet ids, in list order and without duplicates.
///
/// `NbtUtils.nbt2StringList` reads `length` (a missing or non-Int `length` reads as 0) and
/// then `String.valueOf(i)` for `0..length`, so a missing or non-compound list reads as
/// empty; unknown or non-string entries are ignored. A root tag that is not a compound is an
/// error.
pub fn parse_supported_s2c(nbt: &Tag) -> Result<Vec<String>, String> {
    if !matches!(nbt, Tag::Compound(_)) {
        return Err("TISCM protocol NBT root is not a compound".to_owned());
    }
    let Some(list) = nbt.get("supported_s2c_packets") else {
        return Ok(Vec::new());
    };
    let Tag::Compound(entries) = list else {
        return Ok(Vec::new());
    };
    let length = match list.get("length") {
        Some(Tag::Int(length)) => *length,
        _ => 0,
    };
    if length <= 0 {
        return Ok(Vec::new());
    }
    // Collect the indexed entries instead of looping to `length`, so a huge forged length
    // stays cheap. Keys must be canonical decimal ("01" is not the "1" Java looks up).
    let mut indexed: Vec<(i32, &str)> = Vec::new();
    for (key, value) in entries {
        let Some(index) = list_index(key) else {
            continue;
        };
        if index >= length {
            continue;
        }
        if let Some(id) = value.as_str() {
            indexed.push((index, id));
        }
    }
    indexed.sort_by_key(|(index, _)| *index);
    // A key written twice reads as its first entry (the reader's `Tag::get` keeps the first).
    indexed.dedup_by_key(|(index, _)| *index);
    let mut out: Vec<String> = Vec::new();
    for (_, id) in indexed {
        if S2c::parse(id).is_some() && !out.iter().any(|seen| seen == id) {
            out.push(id.to_owned());
        }
    }
    Ok(out)
}

/// Whether a parsed `supported_s2c_packets` list contains `mspt_metrics_sample`.
pub fn supports_mspt(ids: &[String]) -> bool {
    ids.iter().any(|id| id == S2C_MSPT_METRICS_SAMPLE)
}

/// The per-player TISCM state the server keeps (`TISCMServerPacketHandler`'s
/// `clientSupportedPacketsMap`), keyed by the player's UUID.
///
/// The glue calls [`TiscmClients::handle_supported_s2c`] when a C2S `supported_s2c_packets`
/// payload arrives (with `tiscmNetworkProtocol` on), [`TiscmClients::remove_player`] when a
/// player leaves the world, and [`TiscmClients::supports_mspt`] /
/// [`TiscmClients::subscribers_mspt`] before sending samples. As in TIS, a stored set stays
/// until logout even if the rule is turned off later.
#[derive(Clone, Debug, Default)]
pub struct TiscmClients {
    supported: HashMap<u128, HashSet<S2c>>,
}

impl TiscmClients {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops `uuid`'s entry (`onPlayerDisconnected`). Returns whether it had one.
    pub fn remove_player(&mut self, uuid: u128) -> bool {
        self.supported.remove(&uuid).is_some()
    }

    /// Drops every player's entry (world closed or module stopped).
    pub fn clear(&mut self) {
        self.supported.clear();
    }

    /// Stores the S2C packets `uuid` advertised in a `supported_s2c_packets` compound.
    /// Unknown ids are ignored, and a missing or invalid list stores an empty set (as
    /// `handleSupportPackets` does through `NbtUtils.nbt2StringList`). An NBT root that is
    /// not a compound returns `Err` and leaves any previous set untouched.
    pub fn handle_supported_s2c(&mut self, uuid: u128, nbt: &Tag) -> Result<(), String> {
        let ids = parse_supported_s2c(nbt)?;
        let set: HashSet<S2c> = ids
            .iter()
            .filter_map(|id| S2c::parse(id.as_str()))
            .collect();
        self.supported.insert(uuid, set);
        Ok(())
    }

    /// [`Self::handle_supported_s2c`] for a raw network-NBT body (old-style root tolerated).
    pub fn handle_supported_s2c_bytes(&mut self, uuid: u128, nbt: &[u8]) -> Result<(), String> {
        let tag = decode_nbt(nbt)?;
        self.handle_supported_s2c(uuid, &tag)
    }

    /// `doesClientSupport`: handshake S2C packets (`hello`, `supported_c2s_packets`) are
    /// always supported; any other packet is supported only when `uuid`'s stored set
    /// contains it.
    pub fn supports(&self, uuid: u128, packet: S2c) -> bool {
        if packet.is_handshake() {
            return true;
        }
        self.supported
            .get(&uuid)
            .is_some_and(|set| set.contains(&packet))
    }

    /// Whether `uuid` advertised `mspt_metrics_sample` (a `syncServerMsptMetricsData`
    /// subscriber).
    pub fn supports_mspt(&self, uuid: u128) -> bool {
        self.supports(uuid, S2c::MsptMetricsSample)
    }

    /// Every player that advertised `mspt_metrics_sample`, in ascending UUID order.
    pub fn subscribers_mspt(&self) -> Vec<u128> {
        let mut uuids: Vec<u128> = self
            .supported
            .iter()
            .filter(|(_, set)| set.contains(&S2c::MsptMetricsSample))
            .map(|(uuid, _)| *uuid)
            .collect();
        uuids.sort_unstable();
        uuids
    }

    /// How many players advertised `mspt_metrics_sample`.
    pub fn subscribed_mspt_count(&self) -> usize {
        self.supported
            .values()
            .filter(|set| set.contains(&S2c::MsptMetricsSample))
            .count()
    }

    /// How many players have a stored supported-packet set.
    pub fn len(&self) -> usize {
        self.supported.len()
    }

    /// Whether no player has a stored supported-packet set.
    pub fn is_empty(&self) -> bool {
        self.supported.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::servux::nbt::{TAG_BYTE_ARRAY, TAG_INT, TAG_LONG, TAG_STRING};

    fn payload_nbt(payload: &[u8]) -> (String, Tag) {
        decode_payload(payload).expect("valid TISCM payload")
    }

    fn fields(tag: &Tag) -> &[(String, Tag)] {
        match tag {
            Tag::Compound(entries) => entries,
            other => panic!("expected a compound, got {other:?}"),
        }
    }

    /// Wraps `entries` (after an optional `length` Int) as a `supported_s2c_packets` root.
    fn supported_tag(entries: Vec<(&str, Tag)>, length: Option<Tag>) -> Tag {
        let mut list = Vec::new();
        if let Some(length) = length {
            list.push(("length".to_owned(), length));
        }
        list.extend(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        );
        compound([("supported_s2c_packets", Tag::Compound(list))])
    }

    fn s2c_strings() -> Vec<String> {
        SUPPORTED_S2C_IDS
            .iter()
            .map(|id| (*id).to_owned())
            .collect()
    }

    #[test]
    fn constants_and_packet_ids_match_tiscm_171() {
        assert_eq!(CHANNEL, "tiscm:network/v1");
        assert_eq!(PLATFORM_NAME, "Carpet TIS Addition");
        assert_eq!(PLATFORM_VERSION, "1.71.1");
        assert_eq!(MSPT_SAMPLE_VERSION, 2);
        assert_eq!(
            SUPPORTED_C2S_IDS,
            [
                "hi",
                "supported_s2c_packets",
                "speed_test_upload_payload",
                "speed_test_ping",
            ]
        );
        assert_eq!(
            SUPPORTED_S2C_IDS,
            [
                "hello",
                "supported_c2s_packets",
                "mspt_metrics_sample",
                "speed_test_download_payload",
                "speed_test_upload_request",
                "speed_test_ping",
                "speed_test_abort",
            ]
        );
        let c2s: Vec<&str> = C2s::ALL.iter().map(|packet| packet.as_str()).collect();
        assert_eq!(c2s, SUPPORTED_C2S_IDS.to_vec());
        let s2c: Vec<&str> = S2c::ALL.iter().map(|packet| packet.as_str()).collect();
        assert_eq!(s2c, SUPPORTED_S2C_IDS.to_vec());
        for packet in C2s::ALL {
            assert_eq!(C2s::parse(packet.as_str()), Some(packet));
        }
        for packet in S2c::ALL {
            assert_eq!(S2c::parse(packet.as_str()), Some(packet));
        }
        assert_eq!(C2s::parse("HI"), None);
        assert_eq!(S2c::parse("unknown"), None);
        assert!(C2s::Hi.is_handshake() && C2s::SupportedS2cPackets.is_handshake());
        assert!(!C2s::SpeedTestUploadPayload.is_handshake() && !C2s::SpeedTestPing.is_handshake());
        assert!(S2c::Hello.is_handshake() && S2c::SupportedC2sPackets.is_handshake());
        for packet in [
            S2c::MsptMetricsSample,
            S2c::SpeedTestDownloadPayload,
            S2c::SpeedTestUploadRequest,
            S2c::SpeedTestPing,
            S2c::SpeedTestAbort,
        ] {
            assert!(!packet.is_handshake(), "{packet:?}");
        }
    }

    #[test]
    fn encode_and_decode_payload_round_trips() {
        let nbt = supported_s2c_nbt();
        let payload = encode_payload(C2S_SUPPORTED_S2C_PACKETS, &nbt);
        // VarInt string byte length (one byte for these short ids), the id, then root 0x0A.
        let id_len = C2S_SUPPORTED_S2C_PACKETS.len();
        assert!(id_len < 0x80);
        let mut prefix = vec![id_len as u8];
        prefix.extend_from_slice(C2S_SUPPORTED_S2C_PACKETS.as_bytes());
        assert_eq!(&payload[..prefix.len()], prefix.as_slice());
        assert_eq!(payload[prefix.len()], 0x0A);
        assert_eq!(&payload[prefix.len() + 1..], &nbt[1..]);

        let (id, tag) = payload_nbt(&payload);
        assert_eq!(id, C2S_SUPPORTED_S2C_PACKETS);
        assert_eq!(tag, decode_nbt(&nbt).unwrap());
        assert_eq!(parse_supported_s2c(&tag).unwrap(), s2c_strings());

        // A long packet id gets a multi-byte VarInt length.
        let long_id = "x".repeat(300);
        let long_payload = encode_payload(&long_id, &hello_nbt());
        assert_eq!(&long_payload[..2], &[0xAC, 0x02]);
        let (decoded_id, decoded) = payload_nbt(&long_payload);
        assert_eq!(decoded_id, long_id);
        assert_eq!(decode_nbt(&hello_nbt()).unwrap(), decoded);
    }

    #[test]
    fn hello_and_supported_c2s_nbt_match_the_protocol() {
        let hello = decode_nbt(&hello_nbt()).unwrap();
        let entries = fields(&hello);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "platform_name");
        assert_eq!(entries[0].1, Tag::str("Carpet TIS Addition"));
        assert_eq!(entries[1].0, "platform_version");
        assert_eq!(entries[1].1, Tag::str("1.71.1"));
        assert_eq!(
            parse_platform_info(&hello),
            PlatformInfo {
                platform_name: "Carpet TIS Addition".to_owned(),
                platform_version: "1.71.1".to_owned(),
            }
        );
        // `getStringOrEmpty`: missing or non-string fields read as empty strings.
        assert_eq!(
            parse_platform_info(&compound([("platform_name", Tag::int(1))])),
            PlatformInfo::default()
        );
        assert_eq!(parse_platform_info(&Tag::Int(1)), PlatformInfo::default());

        let supported = decode_nbt(&supported_c2s_nbt()).unwrap();
        let list = supported.get("supported_c2s_packets").unwrap();
        let entries = fields(list);
        assert_eq!(entries.len(), SUPPORTED_C2S_IDS.len() + 1);
        assert_eq!(entries[0].0, "length");
        assert_eq!(entries[0].1, Tag::int(4));
        for (index, id) in SUPPORTED_C2S_IDS.iter().enumerate() {
            assert_eq!(entries[index + 1].0, index.to_string());
            assert_eq!(entries[index + 1].1, Tag::str(*id));
        }
    }

    #[test]
    fn hello_replies_are_hello_then_supported_c2s_packets() {
        let replies = hello_replies();
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0], encode_payload(S2C_HELLO, &hello_nbt()));
        assert_eq!(
            replies[1],
            encode_payload(S2C_SUPPORTED_C2S_PACKETS, &supported_c2s_nbt())
        );

        let (id, hello) = payload_nbt(&replies[0]);
        assert_eq!(id, S2C_HELLO);
        assert_eq!(parse_platform_info(&hello).platform_name, PLATFORM_NAME);
        let (id, supported) = payload_nbt(&replies[1]);
        assert_eq!(id, S2C_SUPPORTED_C2S_PACKETS);
        let list = supported.get("supported_c2s_packets").unwrap();
        assert_eq!(list.get("length"), Some(&Tag::int(4)));
        for (index, expected) in SUPPORTED_C2S_IDS.iter().enumerate() {
            assert_eq!(list.get(&index.to_string()), Some(&Tag::str(*expected)));
        }
    }

    #[test]
    fn supported_s2c_list_encoding_is_the_nested_string_list() {
        let tag = decode_nbt(&supported_s2c_nbt()).unwrap();
        let list = tag.get("supported_s2c_packets").unwrap();
        assert_eq!(list.get("length"), Some(&Tag::int(7)));
        for (index, id) in SUPPORTED_S2C_IDS.iter().enumerate() {
            assert_eq!(list.get(&index.to_string()), Some(&Tag::str(*id)));
        }
        assert_eq!(list.get("7"), None);
        let ids = parse_supported_s2c(&tag).unwrap();
        assert_eq!(ids, s2c_strings());
        assert!(supports_mspt(&ids));
        assert!(!supports_mspt(
            &ids.into_iter()
                .filter(|id| id != S2C_MSPT_METRICS_SAMPLE)
                .collect::<Vec<_>>()
        ));
    }

    #[test]
    fn supported_s2c_parsing_ignores_unknown_ids_and_bad_shapes() {
        // Missing field, non-compound field, missing length and bad lengths read empty.
        assert_eq!(
            parse_supported_s2c(&Tag::Compound(vec![])).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            parse_supported_s2c(&compound([("supported_s2c_packets", Tag::str("nope"))])).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            parse_supported_s2c(&supported_tag(vec![("0", Tag::str("hello"))], None)).unwrap(),
            Vec::<String>::new()
        );
        for bad_length in [
            Tag::int(-1),
            Tag::int(0),
            Tag::long(1),
            Tag::str("1"),
            Tag::byte(1),
        ] {
            assert_eq!(
                parse_supported_s2c(&supported_tag(
                    vec![("0", Tag::str("hello"))],
                    Some(bad_length.clone()),
                ))
                .unwrap(),
                Vec::<String>::new(),
                "length {bad_length:?}"
            );
        }

        // Unknown ids, non-string values, non-index keys and out-of-range indices are dropped.
        let tag = supported_tag(
            vec![
                ("0", Tag::str("mspt_metrics_sample")),
                ("1", Tag::str("not_a_packet")),
                ("2", Tag::int(1)),
                ("01", Tag::str("hello")),
                ("3", Tag::str("hello")),
                ("extra", Tag::str("hello")),
            ],
            Some(Tag::int(3)),
        );
        let ids = parse_supported_s2c(&tag).unwrap();
        assert_eq!(ids, vec!["mspt_metrics_sample".to_owned()]);
        assert!(supports_mspt(&ids));

        // Order is by index, duplicate ids collapse, and duplicate keys keep the first value.
        let tag = supported_tag(
            vec![
                ("1", Tag::str("hello")),
                ("0", Tag::str("mspt_metrics_sample")),
                ("2", Tag::str("hello")),
            ],
            Some(Tag::int(3)),
        );
        assert_eq!(
            parse_supported_s2c(&tag).unwrap(),
            vec!["mspt_metrics_sample".to_owned(), "hello".to_owned()]
        );
        let tag = compound([(
            "supported_s2c_packets",
            Tag::Compound(vec![
                ("length".to_owned(), Tag::int(1)),
                ("0".to_owned(), Tag::str("mspt_metrics_sample")),
                ("0".to_owned(), Tag::str("hello")),
            ]),
        )]);
        assert_eq!(
            parse_supported_s2c(&tag).unwrap(),
            vec!["mspt_metrics_sample".to_owned()]
        );

        // A non-compound NBT root is an error, unlike a missing list inside a compound.
        assert!(parse_supported_s2c(&Tag::int(1)).is_err());
    }

    #[test]
    fn mspt_metrics_sample_has_version_millisecond_nanosecond_and_type() {
        let cases = [
            (12_345_678i64, 12i64, MsptKind::FullTick, "full_tick"),
            (
                1_000_000,
                1,
                MsptKind::TickServerMethod,
                "tick_server_method",
            ),
            (999_999, 0, MsptKind::ScheduledTasks, "scheduled_tasks"),
            (0, 0, MsptKind::Idle, "idle"),
        ];
        for (nanosecond, millisecond, kind, type_name) in cases {
            let tag = decode_nbt(&mspt_metrics_sample_nbt(nanosecond, kind)).unwrap();
            let entries = fields(&tag);
            assert_eq!(entries.len(), 4);
            assert_eq!(entries[0].0, "version");
            assert_eq!(entries[0].1, Tag::int(2));
            assert_eq!(entries[1].0, "millisecond");
            assert_eq!(entries[1].1, Tag::long(millisecond));
            assert_eq!(entries[2].0, "nanosecond");
            assert_eq!(entries[2].1, Tag::long(nanosecond));
            assert_eq!(entries[3].0, "type");
            assert_eq!(entries[3].1, Tag::str(type_name));
            // The wire types TIS writes: Int, Long, Long, String.
            assert_eq!(
                entries
                    .iter()
                    .map(|(_, tag)| tag.type_id())
                    .collect::<Vec<_>>(),
                [TAG_INT, TAG_LONG, TAG_LONG, TAG_STRING]
            );
        }
    }

    #[test]
    fn mspt_kind_names_match_server_tick_types() {
        let cases = [
            (MsptKind::FullTick, "full_tick"),
            (MsptKind::TickServerMethod, "tick_server_method"),
            (MsptKind::ScheduledTasks, "scheduled_tasks"),
            (MsptKind::Idle, "idle"),
        ];
        assert_eq!(MsptKind::ALL.len(), cases.len());
        for (kind, name) in cases {
            assert!(MsptKind::ALL.contains(&kind));
            assert_eq!(kind.as_str(), name);
            assert_eq!(MsptKind::parse(name), Some(kind));
        }
        assert_eq!(MsptKind::parse("FULL_TICK"), None);
        assert_eq!(MsptKind::parse(""), None);
    }

    #[test]
    fn decode_tolerates_old_style_named_root_nbt() {
        let network = hello_nbt();
        assert_eq!(network[0], 0x0A);
        let mut old_style = vec![0x0A, 0x00, 0x00];
        old_style.extend_from_slice(&network[1..]);
        assert_eq!(
            decode_nbt(&old_style).unwrap(),
            decode_nbt(&network).unwrap()
        );
        // Old-style NBT inside a full payload (`hi`).
        let payload = encode_payload(C2S_HI, &old_style);
        let (id, tag) = payload_nbt(&payload);
        assert_eq!(id, C2S_HI);
        assert_eq!(parse_platform_info(&tag).platform_name, PLATFORM_NAME);

        // Old-style empty compound: 0x0A, root-name length 0, End.
        assert_eq!(
            decode_nbt(&[0x0A, 0x00, 0x00, 0x00]).unwrap(),
            Tag::Compound(vec![])
        );
        // Modern empty compound stays `0x0A 0x00`.
        assert_eq!(decode_nbt(&[0x0A, 0x00]).unwrap(), Tag::Compound(vec![]));

        // Truncated old style and trailing bytes that do not look like old style are errors.
        assert!(decode_nbt(&[0x0A, 0x00, 0x00]).is_err());
        assert!(decode_nbt(&[0x0A, 0x00, 0xFF, 0x00]).is_err());
    }

    #[test]
    fn decode_payload_rejects_invalid_strings_and_nbt_roots() {
        assert!(decode_payload(&[]).is_err());
        // Continuation bit set with no next byte.
        assert!(decode_payload(&[0x80]).is_err());
        // Packet id with no NBT bytes at all.
        assert!(decode_payload(&[0x02, b'h', b'i']).is_err());
        // Invalid UTF-8 in the packet id.
        assert!(decode_payload(&[0x01, 0xFF, 0x0A, 0x00]).is_err());
        // A network NBT root that is not a compound (Int 1).
        assert!(decode_payload(&[0x02, b'h', b'i', 0x03, 0x00, 0x00, 0x00, 0x01]).is_err());
        // An End root (what `writeNbt(null)` writes) is not a compound.
        assert_eq!(encode_payload("hi", &[]), [0x02, b'h', b'i', 0x00]);
        assert!(decode_payload(&encode_payload("hi", &[])).is_err());
        // Trailing bytes after a compound root are rejected.
        assert!(decode_payload(&encode_payload("hi", &[0x0A, 0x00, 0x12])).is_err());
        // Truncated compound.
        assert!(decode_payload(&encode_payload("hi", &[0x0A, 0x03, 0x00, 0x01, b'a'])).is_err());
        // A bad NBT tag type id.
        assert!(decode_payload(&encode_payload("hi", &[0x0D, 0x00])).is_err());
    }

    #[test]
    fn clients_store_supported_s2c_packets_per_player_until_logout() {
        let mut clients = TiscmClients::new();
        assert!(clients.is_empty());
        assert_eq!(clients.len(), 0);
        assert!(!clients.supports_mspt(1));
        assert!(!clients.supports(1, S2c::MsptMetricsSample));
        // Handshake S2C packets are always supported, like `doesClientSupport`.
        assert!(clients.supports(1, S2c::Hello));
        assert!(clients.supports(1, S2c::SupportedC2sPackets));
        assert!(clients.subscribers_mspt().is_empty());
        assert_eq!(clients.subscribed_mspt_count(), 0);

        let full = decode_nbt(&supported_s2c_nbt()).unwrap();
        clients.handle_supported_s2c(2, &full).unwrap();
        clients.handle_supported_s2c(1, &full).unwrap();
        assert_eq!(clients.len(), 2);
        assert!(!clients.is_empty());
        assert!(clients.supports(1, S2c::MsptMetricsSample));
        assert!(clients.supports_mspt(1) && clients.supports_mspt(2));
        assert!(!clients.supports_mspt(3));
        assert!(clients.supports(1, S2c::SpeedTestPing));
        assert_eq!(clients.subscribers_mspt(), vec![1u128, 2]);
        assert_eq!(clients.subscribed_mspt_count(), 2);

        // A client that only advertises handshake packets is stored but gets no samples.
        let hello_only = supported_tag(vec![("0", Tag::str("hello"))], Some(Tag::int(1)));
        clients.handle_supported_s2c(3, &hello_only).unwrap();
        assert_eq!(clients.len(), 3);
        assert!(!clients.supports_mspt(3));
        assert!(!clients.supports(3, S2c::MsptMetricsSample));
        assert!(clients.supports(3, S2c::Hello));
        assert_eq!(clients.subscribers_mspt(), vec![1u128, 2]);
        assert_eq!(clients.subscribed_mspt_count(), 2);

        assert!(clients.remove_player(2));
        assert!(!clients.remove_player(2));
        assert!(!clients.supports_mspt(2));
        assert_eq!(clients.subscribers_mspt(), vec![1u128]);
        assert_eq!(clients.subscribed_mspt_count(), 1);

        clients.clear();
        assert!(clients.is_empty());
        assert!(!clients.supports_mspt(1));
        assert!(clients.subscribers_mspt().is_empty());
    }

    #[test]
    fn clients_replace_sets_and_ignore_malformed_nbt_roots() {
        let mut clients = TiscmClients::new();
        let full = decode_nbt(&supported_s2c_nbt()).unwrap();
        clients.handle_supported_s2c(7, &full).unwrap();
        assert!(clients.supports_mspt(7));

        // A missing `supported_s2c_packets` list stores the empty set (as `nbt2StringList`
        // of an empty compound does), replacing the old set.
        clients
            .handle_supported_s2c(7, &Tag::Compound(vec![]))
            .unwrap();
        assert!(!clients.supports_mspt(7));
        assert!(clients.supports(7, S2c::Hello));

        // A non-compound root is rejected and leaves the stored set alone.
        clients.handle_supported_s2c(7, &full).unwrap();
        assert!(clients.handle_supported_s2c(7, &Tag::Int(1)).is_err());
        assert!(clients.supports_mspt(7));

        // Raw network-NBT bytes (old-style root tolerated) work through the bytes handler.
        let mut old_style = vec![0x0A, 0x00, 0x00];
        old_style.extend_from_slice(&supported_s2c_nbt()[1..]);
        clients.handle_supported_s2c_bytes(8, &old_style).unwrap();
        assert!(clients.supports_mspt(8));
        assert!(clients.handle_supported_s2c_bytes(9, &[0x0D]).is_err());
        assert!(!clients.supports_mspt(9));

        // An unknown id list still stores an entry: handshake packets remain supported and
        // no non-handshake packet is.
        let unknown = supported_tag(vec![("0", Tag::str("future_packet"))], Some(Tag::int(1)));
        clients.handle_supported_s2c(10, &unknown).unwrap();
        assert_eq!(clients.len(), 3);
        assert!(!clients.supports_mspt(10));
        assert!(clients.supports(10, S2c::Hello));
        assert!(!clients.supports(10, S2c::SpeedTestAbort));
    }

    // ---- speed test ---------------------------------------------------------------------

    #[test]
    fn speed_test_payload_has_a_16324_byte_buf_array() {
        assert_eq!(SPEED_TEST_PAYLOAD_BUF_LEN, 16324);
        assert_eq!(SPEED_TEST_PACKET_BYTES, 16384);
        let nbt = speed_test_payload_nbt();
        let tag = decode_nbt(&nbt).unwrap();
        let entries = fields(&tag);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "buf");
        assert_eq!(entries[0].1.type_id(), TAG_BYTE_ARRAY);
        let Tag::ByteArray(buf) = &entries[0].1 else {
            panic!("buf is a ByteArray");
        };
        assert_eq!(buf.len(), 16324);
        assert_eq!(buf, &speed_test_payload_buffer());
        assert_eq!(parse_speed_test_payload_buf(&tag), buf.as_slice());
        assert!(buf.iter().any(|byte| *byte != 0));
        // Deterministic bytes.
        assert_eq!(speed_test_payload_nbt(), nbt);

        // Both directions carry the same body under their packet ids.
        for id in [
            S2C_SPEED_TEST_DOWNLOAD_PAYLOAD,
            C2S_SPEED_TEST_UPLOAD_PAYLOAD,
        ] {
            let payload = encode_payload(id, &nbt);
            let (decoded_id, decoded) = payload_nbt(&payload);
            assert_eq!(decoded_id, id);
            assert_eq!(parse_speed_test_payload_buf(&decoded).len(), 16324);
        }
        // A missing or non-array buf is empty; receivers do not validate content.
        assert!(parse_speed_test_payload_buf(&Tag::Compound(vec![])).is_empty());
        assert!(parse_speed_test_payload_buf(&compound([("buf", Tag::int(1))])).is_empty());
    }

    #[test]
    fn speed_test_upload_request_is_size_mb_int() {
        let nbt = speed_test_upload_request_nbt(10);
        let tag = decode_nbt(&nbt).unwrap();
        let entries = fields(&tag);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "size_mb");
        assert_eq!(entries[0].1, Tag::int(10));
        assert_eq!(entries[0].1.type_id(), TAG_INT);
        assert_eq!(parse_speed_test_upload_request(&tag), 10);
        assert_eq!(
            parse_speed_test_upload_request(
                &decode_nbt(&speed_test_upload_request_nbt(10240)).unwrap()
            ),
            10240
        );
        assert_eq!(
            parse_speed_test_upload_request(
                &decode_nbt(&speed_test_upload_request_nbt(-1)).unwrap()
            ),
            -1
        );

        // Missing or non-Int size_mb reads 0 (as CompoundTag.getInt).
        assert_eq!(parse_speed_test_upload_request(&Tag::Compound(vec![])), 0);
        for bad in [
            Tag::str("10"),
            Tag::long(10),
            Tag::byte(10),
            Tag::short(10),
            Tag::int_array(vec![10]),
        ] {
            assert_eq!(
                parse_speed_test_upload_request(&compound([("size_mb", bad.clone())])),
                0,
                "size_mb {bad:?}"
            );
        }
        assert_eq!(parse_speed_test_upload_request(&Tag::int(10)), 0);

        let payload = encode_payload(S2C_SPEED_TEST_UPLOAD_REQUEST, &nbt);
        let (id, tag) = payload_nbt(&payload);
        assert_eq!(id, S2C_SPEED_TEST_UPLOAD_REQUEST);
        assert_eq!(parse_speed_test_upload_request(&tag), 10);
    }

    #[test]
    fn speed_test_ping_and_pong_carry_type_magic_and_timestamp() {
        let (magic, timestamp) = (0x0123_4567_89AB_CDEF_i64, 1_798_115_405_123_i64);
        let ping = speed_test_ping_nbt(SPEED_TEST_PING_TYPE, magic, timestamp);
        let tag = decode_nbt(&ping).unwrap();
        let entries = fields(&tag);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, "type");
        assert_eq!(entries[0].1, Tag::str("ping"));
        assert_eq!(entries[1].0, "magic");
        assert_eq!(entries[1].1, Tag::long(magic));
        assert_eq!(entries[2].0, "timestamp");
        assert_eq!(entries[2].1, Tag::long(timestamp));
        assert_eq!(
            entries
                .iter()
                .map(|(_, tag)| tag.type_id())
                .collect::<Vec<_>>(),
            [TAG_STRING, TAG_LONG, TAG_LONG]
        );
        let parsed = parse_speed_test_ping(&tag);
        assert_eq!(
            parsed,
            SpeedTestPing {
                kind: "ping".to_owned(),
                magic,
                timestamp,
            }
        );

        // The pong copies magic/timestamp and only changes `type`.
        let pong = speed_test_pong_nbt(magic, timestamp);
        let pong_tag = decode_nbt(&pong).unwrap();
        let pong_fields = fields(&pong_tag);
        assert_eq!(pong_fields[0].0, "type");
        assert_eq!(pong_fields[0].1, Tag::str("pong"));
        assert_eq!(pong_fields[1], ("magic".to_owned(), Tag::long(magic)));
        assert_eq!(
            pong_fields[2],
            ("timestamp".to_owned(), Tag::long(timestamp))
        );
        let parsed_pong = parse_speed_test_ping(&pong_tag);
        assert_eq!(parsed_pong.kind, "pong");
        assert_eq!(parsed_pong.magic, magic);
        assert_eq!(parsed_pong.timestamp, timestamp);

        // Negative and extreme longs survive.
        let extreme = speed_test_ping_nbt("other", i64::MIN, i64::MAX);
        let parsed = parse_speed_test_ping(&decode_nbt(&extreme).unwrap());
        assert_eq!(parsed.kind, "other");
        assert_eq!(parsed.magic, i64::MIN);
        assert_eq!(parsed.timestamp, i64::MAX);

        // Missing or wrong-typed fields read empty / 0.
        assert_eq!(
            parse_speed_test_ping(&Tag::Compound(vec![])),
            SpeedTestPing::default()
        );
        assert_eq!(
            parse_speed_test_ping(&compound([
                ("type", Tag::int(1)),
                ("magic", Tag::str("x")),
                ("timestamp", Tag::double(1.0)),
            ])),
            SpeedTestPing::default()
        );
        // Java's getLong accepts any numeric tag.
        assert_eq!(
            parse_speed_test_ping(&compound([
                ("magic", Tag::int(7)),
                ("timestamp", Tag::short(9)),
            ])),
            SpeedTestPing {
                kind: String::new(),
                magic: 7,
                timestamp: 9,
            }
        );
        assert_eq!(
            parse_speed_test_ping(&Tag::Int(1)),
            SpeedTestPing::default()
        );
    }

    #[test]
    fn speed_test_abort_is_an_empty_compound() {
        let nbt = speed_test_abort_nbt();
        assert_eq!(nbt, [0x0A, 0x00]);
        assert_eq!(decode_nbt(&nbt).unwrap(), Tag::Compound(vec![]));
        let payload = encode_payload(S2C_SPEED_TEST_ABORT, &nbt);
        let (id, tag) = payload_nbt(&payload);
        assert_eq!(id, S2C_SPEED_TEST_ABORT);
        assert_eq!(tag, Tag::Compound(vec![]));
        assert_eq!(fields(&tag).len(), 0);
    }

    #[test]
    fn speed_test_packet_count_and_total_bytes() {
        assert_eq!(speed_test_packet_count(1), Some(64));
        assert_eq!(speed_test_packet_count(10), Some(640));
        assert_eq!(speed_test_packet_count(10240), Some(655_360));
        assert_eq!(speed_test_total_bytes(1), Some(1_048_576));
        assert_eq!(speed_test_total_bytes(10), Some(10_485_760));
        assert_eq!(
            speed_test_total_bytes(10),
            Some(640 * SPEED_TEST_PACKET_BYTES)
        );

        // Non-positive sizes and counts that do not fit a u32 are rejected.
        for bad in [0, -1, -10, i32::MIN] {
            assert_eq!(speed_test_packet_count(bad), None, "size {bad}");
            assert_eq!(speed_test_total_bytes(bad), None, "size {bad}");
        }
        assert_eq!(speed_test_packet_count(i32::MAX), None);
        assert_eq!(speed_test_total_bytes(i32::MAX), None);
    }

    /// Runs a whole download through `DownloadSender`, collecting the payload count and the
    /// `sent` counts at which pings were due.
    fn run_download(packet_count: u32) -> (DownloadSender, Vec<u32>) {
        let mut sender = DownloadSender::new(packet_count);
        let mut ping_at = Vec::new();
        let mut steps = 0;
        loop {
            match sender.next_step() {
                DownloadStep::Payload => {
                    steps += 1;
                    assert!(steps <= packet_count + 2, "sender did not finish");
                }
                DownloadStep::Ping => {
                    ping_at.push(sender.sent());
                    assert!(sender.awaiting_pong());
                    assert!(!sender.is_done());
                    assert_eq!(sender.next_step(), DownloadStep::Wait);
                    assert!(sender.on_pong(), "the ping was awaited");
                    assert!(!sender.awaiting_pong());
                }
                DownloadStep::Wait => panic!("no ping should be awaited here"),
                DownloadStep::Done => break,
            }
        }
        assert!(sender.is_done());
        assert_eq!(sender.sent(), packet_count);
        assert_eq!(sender.next_step(), DownloadStep::Done);
        assert!(!sender.on_pong());
        (sender, ping_at)
    }

    #[test]
    fn download_sender_bursts_three_and_pings_every_16_and_at_the_end() {
        let mut sender = DownloadSender::new(20);
        assert_eq!(sender.burst_remaining(), 3);
        let burst: Vec<DownloadStep> = (0..sender.burst_remaining())
            .map(|_| sender.next_step())
            .collect();
        assert_eq!(
            burst,
            [
                DownloadStep::Payload,
                DownloadStep::Payload,
                DownloadStep::Payload
            ]
        );
        assert_eq!(sender.burst_remaining(), 0);
        assert_eq!(sender.sent(), 3);

        let (sender, ping_at) = run_download(20);
        assert_eq!(ping_at, [16, 20]);
        assert_eq!(sender.sent(), 20);
        assert_eq!(sender.packet_count(), 20);
    }

    #[test]
    fn download_sender_ping_boundaries_for_small_and_exact_sizes() {
        // A test shorter than the burst pings after its final packet and is done after the pong.
        assert_eq!(run_download(0).1, Vec::<u32>::new());
        assert_eq!(run_download(1).1, [1]);
        assert_eq!(run_download(2).1, [2]);
        assert_eq!(run_download(3).1, [3]);
        assert_eq!(run_download(15).1, [15]);
        assert_eq!(run_download(16).1, [16]);
        assert_eq!(run_download(17).1, [16, 17]);
        assert_eq!(run_download(32).1, [16, 32]);
        assert_eq!(run_download(33).1, [16, 32, 33]);

        // The final payload's ping leaves the sender waiting, not done, until its pong.
        let mut sender = DownloadSender::new(1);
        assert_eq!(sender.next_step(), DownloadStep::Payload);
        assert_eq!(sender.next_step(), DownloadStep::Ping);
        assert!(sender.awaiting_pong());
        assert!(!sender.is_done());
        assert_eq!(sender.next_step(), DownloadStep::Wait);
        assert!(sender.on_pong());
        assert!(sender.is_done());
        assert_eq!(sender.next_step(), DownloadStep::Done);

        let zero = DownloadSender::new(0);
        assert!(zero.is_done());
        assert_eq!(zero.burst_remaining(), 0);
        assert_eq!(DownloadSender::new(10).burst_remaining(), 3);
        assert_eq!(DownloadSender::new(2).burst_remaining(), 2);
    }

    #[test]
    fn speed_test_texts_match_tis_wording() {
        assert_eq!(
            SPEED_TEST_PROTOCOL_DISABLED_TEXT,
            "Rule tiscmNetworkProtocol is disabled. You need to enable it to start a speed test"
        );
        assert_eq!(
            SPEED_TEST_UNSUPPORTED_CLIENT_TEXT,
            "Client does not support TISCM speed test. Please install or update the Carpet TIS Addition mod"
        );
        assert_eq!(
            SPEED_TEST_ONGOING_TEXT,
            "You have ongoing speed test, please wait until existing test finishes"
        );
        assert_eq!(
            speed_test_size_too_large_text(20, 10),
            "Test size 20MiB too large. Should not be greater than 10MiB"
        );
        assert_eq!(speed_test_start_text(10), "Test start, size: 10MiB");
        assert_eq!(
            speed_test_done_text(10, 0.5, 20.0),
            "Test completed, processed 10MiB, cost: 0.50s, speed: 20.00MiB/s"
        );
        assert_eq!(speed_test_ping_text(2, 42), "#2 Pinging client ... 42ms");
        assert_eq!(
            speed_test_ping_done_text(3, 40.5),
            "Test completed, count: 3, average ping: 40.50ms"
        );

        let total = 10 * 1024 * 1024_u64;
        let half = speed_test_progress_text(5 * 1024 * 1024, total, 12.5);
        assert_eq!(
            half,
            "[####################....................] 50% 12.50MiB/s"
        );
        let bar = &half[1..41];
        assert_eq!(bar.len(), 40);
        assert_eq!(bar.chars().filter(|c| *c == '#').count(), 20);
        assert_eq!(bar.chars().filter(|c| *c == '.').count(), 20);
        assert_eq!(
            speed_test_progress_text(0, total, 0.0),
            "[........................................] 0% 0.00MiB/s"
        );
        assert_eq!(
            speed_test_progress_text(total, total, 10.0),
            "[########################################] 100% 10.00MiB/s"
        );
        assert_eq!(
            speed_test_progress_text(0, 0, 0.0),
            "[########################################] 100% 0.00MiB/s"
        );
    }

    #[test]
    fn mspt_timings_use_measured_values_and_fall_back_to_the_clock() {
        let none = MsptTimings::default();
        assert_eq!(none.nanos_for(MsptKind::TickServerMethod, 1_234), 1_234);
        assert_eq!(none.nanos_for(MsptKind::ScheduledTasks, 1_234), 1_234);
        assert_eq!(none.nanos_for(MsptKind::Idle, 1_234), 1_234);
        assert_eq!(none.nanos_for(MsptKind::FullTick, 1_234), 1_234);
        // Without measurements, `scheduled_tasks` and `idle` default to 0 in the samples.
        assert_eq!(
            none.samples(1_234),
            [
                (MsptKind::TickServerMethod, 1_234),
                (MsptKind::ScheduledTasks, 0),
                (MsptKind::Idle, 0),
                (MsptKind::FullTick, 1_234)
            ]
        );

        let measured = MsptTimings {
            tick_server_method: Some(4_000_000),
            scheduled_tasks: Some(500_000),
            idle: Some(45_500_000),
            full_tick: Some(50_000_000),
        };
        assert_eq!(measured.nanos_for(MsptKind::TickServerMethod, 0), 4_000_000);
        assert_eq!(measured.nanos_for(MsptKind::ScheduledTasks, 0), 500_000);
        assert_eq!(measured.nanos_for(MsptKind::Idle, 0), 45_500_000);
        assert_eq!(measured.nanos_for(MsptKind::FullTick, 0), 50_000_000);
        assert_eq!(
            measured.samples(9),
            [
                (MsptKind::TickServerMethod, 4_000_000),
                (MsptKind::ScheduledTasks, 500_000),
                (MsptKind::Idle, 45_500_000),
                (MsptKind::FullTick, 50_000_000)
            ]
        );

        // Each measured type is independent; a missing `scheduled_tasks` is the remainder of
        // `full_tick` after the method and idle times.
        let only_full = MsptTimings {
            tick_server_method: None,
            scheduled_tasks: None,
            idle: None,
            full_tick: Some(2),
        };
        assert_eq!(only_full.nanos_for(MsptKind::TickServerMethod, 5), 5);
        assert_eq!(only_full.nanos_for(MsptKind::ScheduledTasks, 5), 5);
        assert_eq!(only_full.nanos_for(MsptKind::Idle, 5), 5);
        assert_eq!(only_full.nanos_for(MsptKind::FullTick, 5), 2);
        assert_eq!(
            only_full.samples(5),
            [
                (MsptKind::TickServerMethod, 5),
                (MsptKind::ScheduledTasks, 0),
                (MsptKind::Idle, 0),
                (MsptKind::FullTick, 2)
            ]
        );
        let derived = MsptTimings {
            tick_server_method: Some(4_000_000),
            scheduled_tasks: None,
            idle: Some(1_000_000),
            full_tick: Some(7_000_000),
        };
        assert_eq!(derived.nanos_for(MsptKind::ScheduledTasks, 9), 9);
        assert_eq!(
            derived.samples(9),
            [
                (MsptKind::TickServerMethod, 4_000_000),
                (MsptKind::ScheduledTasks, 2_000_000),
                (MsptKind::Idle, 1_000_000),
                (MsptKind::FullTick, 7_000_000)
            ]
        );
        // A measured `scheduled_tasks` is used even when it exceeds the remainder.
        let explicit = MsptTimings {
            tick_server_method: Some(4_000_000),
            scheduled_tasks: Some(3_000_000),
            idle: Some(1_000_000),
            full_tick: Some(7_000_000),
        };
        assert_eq!(explicit.nanos_for(MsptKind::ScheduledTasks, 0), 3_000_000);
        assert_eq!(
            explicit.samples(0)[1],
            (MsptKind::ScheduledTasks, 3_000_000)
        );

        // Negative values clamp to zero.
        assert_eq!(none.nanos_for(MsptKind::FullTick, -5), 0);
        let negative = MsptTimings {
            tick_server_method: Some(-1),
            scheduled_tasks: Some(-4),
            idle: Some(-3),
            full_tick: Some(-2),
        };
        assert_eq!(negative.nanos_for(MsptKind::TickServerMethod, 3), 0);
        assert_eq!(negative.nanos_for(MsptKind::ScheduledTasks, 3), 0);
        assert_eq!(negative.nanos_for(MsptKind::Idle, 3), 0);
        assert_eq!(negative.nanos_for(MsptKind::FullTick, 3), 0);
        assert_eq!(
            negative.samples(3),
            [
                (MsptKind::TickServerMethod, 0),
                (MsptKind::ScheduledTasks, 0),
                (MsptKind::Idle, 0),
                (MsptKind::FullTick, 0)
            ]
        );
    }
}
