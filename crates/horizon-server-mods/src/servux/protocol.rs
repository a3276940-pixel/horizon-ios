//! Servux 0.6.1's plugin-channel wire format shared by every Servux module: the channel
//! names, the VarInt / string / position codecs, Minecraft network-NBT packet bodies, and
//! `PacketSplitter` (the splitter that carries replies too large for one custom payload).
//!
//! All multi-byte integers are big-endian; VarInts are Minecraft's LEB128 (at most 5
//! bytes). A packet payload is a VarInt packet type followed by its body. Strings are a
//! VarInt byte length followed by UTF-8 bytes. Block positions are one big-endian `i64`
//! packed as `x` (26 bits) at bit 38, `z` (26 bits) at bit 12, `y` (12 bits) at bit 0; chunk
//! positions are one big-endian `i64` with `x` in the low 32 bits and `z` in the high 32.

/// The plugin channels Servux 0.6.1 registers with the server.
pub const CHANNEL_SET: [&str; 6] = [
    "servux:structures",
    "servux:hud_metadata",
    "servux:entity_data",
    "servux:litematics",
    "servux:tweaks",
    "servux:debug_service",
];
/// `servux:debug_service`: the debug-service channel (`debug.rs`).
pub const DEBUG_CHANNEL: &str = "servux:debug_service";
/// The vanilla channel whose payload is a NUL-separated list of channel names to register.
pub const REGISTER_CHANNEL: &str = "minecraft:register";
/// The vanilla channel whose payload is a NUL-separated list of channel names to unregister.
pub const UNREGISTER_CHANNEL: &str = "minecraft:unregister";
/// Vanilla's maximum C2S custom payload size (`FriendlyByteBuf`'s serverbound limit).
pub const MAX_PAYLOAD: usize = 32767;
/// Servux `PacketSplitter.MAX_PACKET_SIZE_S2C`: the largest reassembled reply.
pub const MAX_PACKET_S2C: usize = 1_048_576;
/// Servux `PacketSplitter.MAX_PAYLOAD_PER_PACKET_S2C`: the bytes of the reply buffer in one
/// payload (the packet type VarInt and the length prefix come on top).
pub const MAX_PAYLOAD_PER_PACKET_S2C: usize = MAX_PACKET_S2C - 5;
/// Servux's `ServuxMod.MOD_STRING`, sent as the `servux` field of every metadata compound.
pub const SERVUX_MOD_STRING: &str = "servux-fabric-1.21.5-0.6.1";

/// Decodes the payload of a `minecraft:register` or `minecraft:unregister` packet: channel
/// names separated by NUL bytes. Empty pieces are skipped, as are names that do not look
/// like a channel (a name on both sides of a `:`); duplicates are dropped, keeping the first
/// occurrence's position.
///
/// Channel names are accepted as any printable ASCII `<namespace>:<path>` with both sides
/// non-empty, because older mods register names that are not strict vanilla resource
/// locations (upper-case letters, for example); [`validate_channel_name`] is the stricter
/// check for vanilla resource locations.
pub fn decode_channels(data: &[u8]) -> Vec<String> {
    let mut channels: Vec<String> = Vec::new();
    for piece in data.split(|&byte| byte == 0) {
        let Ok(text) = std::str::from_utf8(piece) else {
            continue;
        };
        if !is_channel_like(text) {
            continue;
        }
        if !channels.iter().any(|known| known == text) {
            channels.push(text.to_owned());
        }
    }
    channels
}

/// Encodes channel names as a `minecraft:register` / `minecraft:unregister` payload: the
/// names joined by NUL bytes, the inverse of [`decode_channels`] for valid names.
pub fn encode_channels(channels: &[String]) -> Vec<u8> {
    channels.join("\0").into_bytes()
}

/// Whether `s` is a vanilla resource location usable as a plugin channel name: a non-empty
/// namespace of `[a-z0-9_.-]`, a `:`, and a non-empty path of `[a-z0-9_./-]`.
pub fn validate_channel_name(s: &str) -> bool {
    let Some((namespace, path)) = s.split_once(':') else {
        return false;
    };
    if namespace.is_empty() || path.is_empty() {
        return false;
    }
    let namespace_ok = namespace
        .bytes()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'));
    let path_ok = path
        .bytes()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'/' | b'-'));
    namespace_ok && path_ok
}

/// Whether `s` could be a channel name at all: printable ASCII, no NUL, and non-empty on
/// both sides of a `:`.
fn is_channel_like(s: &str) -> bool {
    if !s.bytes().all(|byte| byte.is_ascii_graphic()) {
        return false;
    }
    matches!(
        s.split_once(':'),
        Some((namespace, path)) if !namespace.is_empty() && !path.is_empty()
    )
}

/// Writes `v` as a Minecraft VarInt: 7 bits per byte, low group first, the high bit of every
/// byte but the last set. Negative values always take 5 bytes.
pub fn write_varint(out: &mut Vec<u8>, v: i32) {
    let mut value = v as u32;
    while value & !0x7F != 0 {
        out.push(((value & 0x7F) | 0x80) as u8);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Reads a Minecraft VarInt from `data` at `*pos`, advancing `*pos`. Rejects a VarInt that
/// runs past the end of `data` or claims more than 5 bytes.
pub fn read_varint(data: &[u8], pos: &mut usize) -> Result<i32, String> {
    let mut result: i32 = 0;
    for index in 0..5 {
        let byte = *data
            .get(*pos)
            .ok_or_else(|| "unexpected end of varint".to_owned())?;
        *pos += 1;
        if index == 4 && byte & 0x80 != 0 {
            return Err("varint is longer than 5 bytes".to_owned());
        }
        result |= i32::from(byte & 0x7F) << (7 * index);
        if byte & 0x80 == 0 {
            return Ok(result);
        }
    }
    Err("varint is longer than 5 bytes".to_owned())
}

/// Writes a string as a VarInt byte length followed by its UTF-8 bytes.
pub fn write_string(out: &mut Vec<u8>, s: &str) {
    let len = i32::try_from(s.len()).expect("string longer than i32::MAX bytes");
    write_varint(out, len);
    out.extend_from_slice(s.as_bytes());
}

/// Reads a string written by [`write_string`] from `data` at `*pos`, advancing `*pos`.
/// Rejects a negative or truncated length, invalid UTF-8, a byte length above
/// `max_chars * 3` (vanilla's `FriendlyByteBuf.readUtf` bound) and more than `max_chars`
/// characters.
pub fn read_string(data: &[u8], pos: &mut usize, max_chars: usize) -> Result<String, String> {
    let len = read_varint(data, pos)?;
    if len < 0 {
        return Err(format!("negative string length {len}"));
    }
    let len = len as usize;
    if len > max_chars.saturating_mul(3) {
        return Err(format!(
            "string of {len} bytes exceeds the {max_chars} character limit"
        ));
    }
    let end = (*pos)
        .checked_add(len)
        .ok_or_else(|| "string length overflow".to_owned())?;
    let bytes = data
        .get(*pos..end)
        .ok_or_else(|| format!("string of {len} bytes runs past the end of the packet"))?;
    *pos = end;
    let text =
        String::from_utf8(bytes.to_vec()).map_err(|_| "invalid UTF-8 in string".to_owned())?;
    let chars = text.chars().count();
    if chars > max_chars {
        return Err(format!(
            "string of {chars} characters exceeds the {max_chars} character limit"
        ));
    }
    Ok(text)
}

/// Packs a block position as `BlockPos.asLong`: `x` (26 bits) at bit 38, `z` (26 bits) at
/// bit 12, `y` (12 bits) at bit 0.
pub fn pack_block_pos(pos: [i32; 3]) -> i64 {
    ((i64::from(pos[0]) & 0x3FF_FFFF) << 38)
        | ((i64::from(pos[2]) & 0x3FF_FFFF) << 12)
        | (i64::from(pos[1]) & 0xFFF)
}

/// Unpacks a block position packed by [`pack_block_pos`], sign-extending each coordinate.
pub fn unpack_block_pos(packed: i64) -> [i32; 3] {
    [
        (packed >> 38) as i32,
        (packed << 52 >> 52) as i32,
        (packed << 26 >> 38) as i32,
    ]
}

/// Packs a chunk position as `ChunkPos.toLong`: `x` in the low 32 bits, `z` in the high 32.
pub fn pack_chunk_pos(pos: [i32; 2]) -> i64 {
    let x = u64::from(pos[0] as u32);
    let z = u64::from(pos[1] as u32);
    (x | (z << 32)) as i64
}

/// Unpacks a chunk position packed by [`pack_chunk_pos`].
pub fn unpack_chunk_pos(packed: i64) -> [i32; 2] {
    [packed as i32, (packed >> 32) as i32]
}

/// Writes a block position as one big-endian `i64`.
pub fn write_block_pos(out: &mut Vec<u8>, pos: [i32; 3]) {
    out.extend_from_slice(&pack_block_pos(pos).to_be_bytes());
}

/// Reads a block position written by [`write_block_pos`] from `data` at `*pos`.
pub fn read_block_pos(data: &[u8], pos: &mut usize) -> Result<[i32; 3], String> {
    Ok(unpack_block_pos(read_i64(data, pos)?))
}

/// Writes a chunk position as one big-endian `i64`.
pub fn write_chunk_pos(out: &mut Vec<u8>, pos: [i32; 2]) {
    out.extend_from_slice(&pack_chunk_pos(pos).to_be_bytes());
}

/// Reads a chunk position written by [`write_chunk_pos`] from `data` at `*pos`.
pub fn read_chunk_pos(data: &[u8], pos: &mut usize) -> Result<[i32; 2], String> {
    Ok(unpack_chunk_pos(read_i64(data, pos)?))
}

fn read_i64(data: &[u8], pos: &mut usize) -> Result<i64, String> {
    let end = (*pos)
        .checked_add(8)
        .ok_or_else(|| "i64 offset overflow".to_owned())?;
    let bytes = data
        .get(*pos..end)
        .ok_or_else(|| "unexpected end of i64".to_owned())?;
    let mut array = [0u8; 8];
    array.copy_from_slice(bytes);
    *pos = end;
    Ok(i64::from_be_bytes(array))
}

/// Appends an NBT packet body: `nbt` unchanged when non-empty, else the single byte `0` (an
/// End tag), which is what vanilla's `writeNbt(null)` produces for a missing tag.
pub fn write_nbt_body(out: &mut Vec<u8>, nbt: &[u8]) {
    if nbt.is_empty() {
        out.push(0);
    } else {
        out.extend_from_slice(nbt);
    }
}

/// A read position over one packet payload: the cursor flavours of the functions above, plus
/// [`Cursor::take_nbt_rest`] for bodies that are a single trailing NBT tag.
#[derive(Clone, Debug)]
pub struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// How many bytes have been read.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// How many bytes are left.
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    /// The bytes not yet read.
    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.pos.min(self.data.len())..]
    }

    pub fn varint(&mut self) -> Result<i32, String> {
        read_varint(self.data, &mut self.pos)
    }

    pub fn i64(&mut self) -> Result<i64, String> {
        read_i64(self.data, &mut self.pos)
    }

    pub fn block_pos(&mut self) -> Result<[i32; 3], String> {
        read_block_pos(self.data, &mut self.pos)
    }

    pub fn chunk_pos(&mut self) -> Result<[i32; 2], String> {
        read_chunk_pos(self.data, &mut self.pos)
    }

    pub fn string(&mut self, max_chars: usize) -> Result<String, String> {
        read_string(self.data, &mut self.pos, max_chars)
    }

    /// Consumes the rest of the payload as an opaque network-NBT body. An empty remainder
    /// becomes `[0]`, the End tag vanilla writes for a missing NBT (as does a remainder that
    /// is already `[0]`). Rejects a first byte that is not an NBT tag type id (`0..=12`).
    pub fn take_nbt_rest(&mut self) -> Result<Vec<u8>, String> {
        let rest = self.rest();
        if rest.is_empty() {
            self.pos = self.data.len();
            return Ok(vec![0]);
        }
        if rest[0] > 12 {
            let tag_type = rest[0];
            return Err(format!("invalid NBT root tag type {tag_type}"));
        }
        self.pos = self.data.len();
        Ok(rest.to_vec())
    }
}

/// Splits `buffer` for sending to a client, as Servux's S2C `PacketSplitter` does, using the
/// default payload size [`MAX_PAYLOAD_PER_PACKET_S2C`]. See [`split_s2c_with_limit`].
pub fn split_s2c(buffer: &[u8], response_packet_type: i32) -> Vec<Vec<u8>> {
    split_s2c_with_limit(buffer, response_packet_type, MAX_PAYLOAD_PER_PACKET_S2C)
}

/// Splits `buffer` into the payloads of the S2C packets that carry it: `buffer` is cut into
/// slices of at most `limit` bytes; the first slice is prefixed with the VarInt total length
/// of `buffer` so the receiver knows when every byte has arrived. Each payload is the VarInt
/// `response_packet_type` followed by its slice. An empty buffer sends nothing.
///
/// # Panics
///
/// Panics when `limit` is zero, which could never make progress.
pub fn split_s2c_with_limit(
    buffer: &[u8],
    response_packet_type: i32,
    limit: usize,
) -> Vec<Vec<u8>> {
    assert!(limit > 0, "splitter limit must be non-zero");
    if buffer.is_empty() {
        return Vec::new();
    }
    let total = i32::try_from(buffer.len()).expect("splitter buffer longer than i32::MAX bytes");
    let mut packets = Vec::with_capacity(buffer.len().div_ceil(limit));
    for (index, slice) in buffer.chunks(limit).enumerate() {
        let mut payload = Vec::with_capacity(slice.len() + 6);
        write_varint(&mut payload, response_packet_type);
        if index == 0 {
            write_varint(&mut payload, total);
        }
        payload.extend_from_slice(slice);
        packets.push(payload);
    }
    packets
}

/// Reassembles a reply split by [`split_s2c`] from the bodies of the received packets (the
/// payload bytes after the packet type VarInt). The first chunk starts with the VarInt total
/// length; every chunk's remaining bytes are appended to the buffer, and the buffer is handed
/// back as soon as it holds at least the announced length (as Java's `PacketSplitter` does,
/// a chunk may overshoot the announced length by its own tail rather than being an error).
#[derive(Clone, Debug, Default)]
pub struct SplitterSession {
    expected: Option<usize>,
    buf: Vec<u8>,
}

impl SplitterSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the first chunk of a split payload has been received and the rest is awaited.
    pub fn in_progress(&self) -> bool {
        self.expected.is_some()
    }

    /// Drops a half-received payload (a player left, or the next reply starts over).
    pub fn reset(&mut self) {
        self.expected = None;
        self.buf.clear();
    }

    /// Feeds the next chunk. Returns `Ok(None)` while more chunks are needed and
    /// `Ok(Some(buffer))` once every announced byte has arrived, resetting the session for
    /// the next payload. Rejects a first chunk without a readable VarInt length, a negative
    /// length, or a length above `max_size`; on error the session is reset too.
    pub fn receive(&mut self, chunk: &[u8], max_size: usize) -> Result<Option<Vec<u8>>, String> {
        match self.expected {
            None => {
                let mut pos = 0;
                let expected = match read_varint(chunk, &mut pos) {
                    Ok(len) if len >= 0 => len as usize,
                    Ok(len) => {
                        self.reset();
                        return Err(format!("negative splitter length {len}"));
                    }
                    Err(err) => {
                        self.reset();
                        return Err(err);
                    }
                };
                if expected > max_size {
                    self.reset();
                    return Err(format!(
                        "splitter length {expected} exceeds the maximum {max_size}"
                    ));
                }
                self.expected = Some(expected);
                self.buf.extend_from_slice(&chunk[pos..]);
            }
            Some(_) => self.buf.extend_from_slice(chunk),
        }
        if let Some(expected) = self.expected
            && self.buf.len() >= expected
        {
            self.expected = None;
            return Ok(Some(std::mem::take(&mut self.buf)));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_servux_061() {
        assert_eq!(CHANNEL_SET.len(), 6);
        assert_eq!(CHANNEL_SET[0], "servux:structures");
        assert_eq!(CHANNEL_SET[1], "servux:hud_metadata");
        assert_eq!(CHANNEL_SET[2], "servux:entity_data");
        assert_eq!(CHANNEL_SET[3], "servux:litematics");
        assert_eq!(CHANNEL_SET[4], "servux:tweaks");
        assert_eq!(CHANNEL_SET[5], "servux:debug_service");
        assert_eq!(DEBUG_CHANNEL, "servux:debug_service");
        assert_eq!(REGISTER_CHANNEL, "minecraft:register");
        assert_eq!(UNREGISTER_CHANNEL, "minecraft:unregister");
        assert_eq!(MAX_PAYLOAD, 32767);
        assert_eq!(MAX_PACKET_S2C, 1_048_576);
        assert_eq!(MAX_PAYLOAD_PER_PACKET_S2C, 1_048_571);
        assert_eq!(SERVUX_MOD_STRING, "servux-fabric-1.21.5-0.6.1");
    }

    #[test]
    fn varint_boundaries_match_the_java_encoding() {
        let cases: &[(i32, &[u8])] = &[
            (0, &[0x00]),
            (1, &[0x01]),
            (127, &[0x7F]),
            (128, &[0x80, 0x01]),
            (255, &[0xFF, 0x01]),
            (300, &[0xAC, 0x02]),
            (32767, &[0xFF, 0xFF, 0x01]),
            (2_147_483_647, &[0xFF, 0xFF, 0xFF, 0xFF, 0x07]),
            (-1, &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
            (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
        ];
        for &(value, expected) in cases {
            let mut bytes = Vec::new();
            write_varint(&mut bytes, value);
            assert_eq!(bytes, expected, "encoding {value}");
            let mut pos = 0;
            assert_eq!(read_varint(&bytes, &mut pos).unwrap(), value);
            assert_eq!(pos, bytes.len());
        }
    }

    #[test]
    fn read_varint_rejects_truncated_and_overlong_varints() {
        let mut pos = 0;
        assert!(read_varint(&[], &mut pos).is_err());
        // Continuation bit set, no next byte.
        let mut pos = 0;
        assert!(read_varint(&[0x80], &mut pos).is_err());
        // Five bytes with the continuation bit still set.
        let mut pos = 0;
        assert!(read_varint(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00], &mut pos).is_err());
        // A 5-byte varint is fine, and only those 5 bytes are consumed.
        let mut pos = 0;
        assert_eq!(
            read_varint(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x00], &mut pos).unwrap(),
            -1
        );
        assert_eq!(pos, 5);
    }

    #[test]
    fn strings_are_varint_length_utf8() {
        let mut out = Vec::new();
        write_string(&mut out, "hi");
        assert_eq!(out, [0x02, b'h', b'i']);
        let mut pos = 0;
        assert_eq!(read_string(&out, &mut pos, 32767).unwrap(), "hi");
        assert_eq!(pos, out.len());

        let mut empty = Vec::new();
        write_string(&mut empty, "");
        assert_eq!(empty, [0x00]);
        let mut pos = 0;
        assert_eq!(read_string(&empty, &mut pos, 0).unwrap(), "");

        // A string over 127 bytes gets a two-byte length VarInt.
        let long = "x".repeat(300);
        let mut encoded = Vec::new();
        write_string(&mut encoded, &long);
        assert_eq!(&encoded[..2], &[0xACu8, 0x02][..]);
        assert_eq!(encoded.len(), 302);
        let mut pos = 0;
        assert_eq!(read_string(&encoded, &mut pos, 300).unwrap(), long);
    }

    #[test]
    fn read_string_enforces_limits_and_bounds() {
        // More characters than allowed.
        let mut pos = 0;
        assert!(read_string(&[0x06, b'a', b'b', b'c', b'd', b'e', b'f'], &mut pos, 5).is_err());
        // A byte length over max_chars * 3 is rejected before looking at the bytes.
        let mut pos = 0;
        let mut bytes = Vec::new();
        write_varint(&mut bytes, 16);
        bytes.extend_from_slice(&[b'a'; 16]);
        assert!(read_string(&bytes, &mut pos, 5).is_err());
        // Truncated payload.
        let mut pos = 0;
        assert!(read_string(&[0x05, b'a', b'b'], &mut pos, 10).is_err());
        // Negative length.
        let mut pos = 0;
        assert!(read_string(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], &mut pos, 10).is_err());
        // Invalid UTF-8.
        let mut pos = 0;
        assert!(read_string(&[0x02, 0xC3, 0x28], &mut pos, 10).is_err());
        // Characters, not bytes, count against max_chars: "ééé" is 6 bytes, 3 chars.
        let mut pos = 0;
        let bytes = [0x06, 0xC3, 0xA9, 0xC3, 0xA9, 0xC3, 0xA9];
        assert_eq!(read_string(&bytes, &mut pos, 3).unwrap(), "ééé");
        let mut pos = 0;
        assert!(read_string(&bytes, &mut pos, 2).is_err());
    }

    #[test]
    fn block_positions_pack_x_z_y_and_sign_extend() {
        assert_eq!(pack_block_pos([1, 2, 3]), (1 << 38) | (3 << 12) | 2);
        let mut out = Vec::new();
        write_block_pos(&mut out, [1, 2, 3]);
        assert_eq!(out, [0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x30, 0x02]);
        let mut pos = 0;
        assert_eq!(read_block_pos(&out, &mut pos).unwrap(), [1, 2, 3]);
        assert_eq!(pos, 8);

        for p in [
            [0, 0, 0],
            [-1, -64, -1],
            [1000, 300, -2000],
            [30_000_000, -2048, -30_000_000],
            [-33_554_432, 2047, 33_554_431],
        ] {
            assert_eq!(unpack_block_pos(pack_block_pos(p)), p, "position {p:?}");
        }
        // Not enough bytes for a position.
        let mut pos = 0;
        assert!(read_block_pos(&[0, 0, 0], &mut pos).is_err());
    }

    #[test]
    fn chunk_positions_pack_x_low_z_high() {
        let mut out = Vec::new();
        write_chunk_pos(&mut out, [1, 2]);
        assert_eq!(out, [0, 0, 0, 2, 0, 0, 0, 1]);
        let mut pos = 0;
        assert_eq!(read_chunk_pos(&out, &mut pos).unwrap(), [1, 2]);
        assert_eq!(pos, 8);

        let mut out = Vec::new();
        write_chunk_pos(&mut out, [-1, -2]);
        assert_eq!(out, [0xFF, 0xFF, 0xFF, 0xFE, 0xFF, 0xFF, 0xFF, 0xFF]);
        let mut pos = 0;
        assert_eq!(read_chunk_pos(&out, &mut pos).unwrap(), [-1, -2]);

        for p in [[0, 0], [123_456, -654_321], [i32::MAX, i32::MIN]] {
            assert_eq!(unpack_chunk_pos(pack_chunk_pos(p)), p, "chunk {p:?}");
        }
        let mut pos = 0;
        assert!(read_chunk_pos(&[0; 7], &mut pos).is_err());
    }

    #[test]
    fn register_payloads_split_on_nul_and_drop_invalid_and_duplicate_names() {
        let data = b"servux:structures\0carpet:hello\0\0bad\0:empty\0no-colon\0foo:\0\
                     servux:structures\0servux:entity_data\0";
        assert_eq!(
            decode_channels(data),
            vec![
                "servux:structures".to_owned(),
                "carpet:hello".to_owned(),
                "servux:entity_data".to_owned(),
            ]
        );
        // Non-ASCII and non-UTF-8 pieces are skipped; trailing NULs are fine.
        assert_eq!(
            decode_channels(b"servux:tweaks\0\xFF\xFE:s\0"),
            vec!["servux:tweaks".to_owned()]
        );
        assert!(decode_channels(b"").is_empty());
        assert!(decode_channels(b"\0\0").is_empty());
        // Older mods' names that are not strict resource locations still count.
        assert_eq!(
            decode_channels(b"Carpet:Hello\0"),
            vec!["Carpet:Hello".to_owned()]
        );
    }

    #[test]
    fn encode_channels_is_the_inverse_of_decode_channels() {
        let channels = vec![
            "servux:structures".to_owned(),
            "servux:entity_data".to_owned(),
            "carpet:hello".to_owned(),
        ];
        let encoded = encode_channels(&channels);
        assert_eq!(
            encoded,
            b"servux:structures\0servux:entity_data\0carpet:hello"
        );
        assert_eq!(decode_channels(&encoded), channels);
        assert!(encode_channels(&[]).is_empty());
    }

    #[test]
    fn validate_channel_name_accepts_resource_locations_only() {
        for valid in [
            "servux:structures",
            "minecraft:register",
            "a:b",
            "my.mod:x_y/z-1.2",
        ] {
            assert!(validate_channel_name(valid), "{valid}");
        }
        for invalid in [
            "",
            "servux",
            ":path",
            "namespace:",
            "Servux:structures",
            "servux:Struct",
            "ns:path with space",
            "ns:path!",
            "ns:path:more",
            "servux:too\u{0}",
        ] {
            assert!(!validate_channel_name(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn cursor_reads_a_mixed_payload_in_order() {
        let nbt = [0x0A, 0x00];
        let mut data = Vec::new();
        write_varint(&mut data, 300);
        data.extend_from_slice(&(-42i64).to_be_bytes());
        write_block_pos(&mut data, [-3, 70, 5]);
        write_chunk_pos(&mut data, [7, -8]);
        write_string(&mut data, "servux:structures");
        data.extend_from_slice(&nbt);

        let mut cursor = Cursor::new(&data);
        assert_eq!(cursor.varint().unwrap(), 300);
        assert_eq!(cursor.i64().unwrap(), -42);
        assert_eq!(cursor.block_pos().unwrap(), [-3, 70, 5]);
        assert_eq!(cursor.chunk_pos().unwrap(), [7, -8]);
        assert_eq!(cursor.string(64).unwrap(), "servux:structures");
        assert_eq!(cursor.remaining(), 2);
        assert_eq!(cursor.rest(), nbt.as_slice());
        assert_eq!(cursor.take_nbt_rest().unwrap(), nbt);
        assert_eq!(cursor.remaining(), 0);
        assert_eq!(cursor.pos(), data.len());
    }

    #[test]
    fn cursor_take_nbt_rest_maps_missing_nbt_to_end_and_rejects_bad_tags() {
        let mut cursor = Cursor::new(&[1]);
        assert_eq!(cursor.varint().unwrap(), 1);
        assert!(cursor.rest().is_empty());
        assert_eq!(cursor.take_nbt_rest().unwrap(), [0]);
        // Still no bytes left: another call also reports a missing NBT as End.
        assert_eq!(cursor.take_nbt_rest().unwrap(), [0]);

        let mut cursor = Cursor::new(&[0x00]);
        assert_eq!(cursor.take_nbt_rest().unwrap(), [0]);

        let mut cursor = Cursor::new(&[0x0A, 0x00]);
        assert_eq!(cursor.take_nbt_rest().unwrap(), [0x0A, 0x00]);

        let mut cursor = Cursor::new(&[13]);
        assert!(cursor.take_nbt_rest().is_err());
    }

    #[test]
    fn split_s2c_sends_nothing_for_an_empty_buffer() {
        assert!(split_s2c(&[], 11).is_empty());
        assert!(split_s2c_with_limit(&[], 2, 1).is_empty());
    }

    #[test]
    fn split_s2c_prefixes_the_first_slice_with_the_total_length() {
        let payloads = split_s2c(&[0xAA, 0xBB, 0xCC], 11);
        assert_eq!(payloads, vec![vec![11, 3, 0xAA, 0xBB, 0xCC]]);
        // Type 2 (a one-byte packet type) followed by the VarInt total length 3.
        assert_eq!(split_s2c(&[1, 2, 3], 2), vec![vec![2, 3, 1, 2, 3]]);
    }

    #[test]
    fn split_s2c_with_a_small_limit_round_trips_through_splitter_session() {
        let buffer: Vec<u8> = (0..10).collect();
        let payloads = split_s2c_with_limit(&buffer, 11, 4);
        assert_eq!(payloads.len(), 3);
        // First chunk: type 11, total length 10, bytes 0..4.
        assert_eq!(payloads[0], [11, 10, 0, 1, 2, 3]);
        // Later chunks: type 11 and their slice.
        assert_eq!(payloads[1], [11, 4, 5, 6, 7]);
        assert_eq!(payloads[2], [11, 8, 9]);
        for payload in &payloads {
            let mut pos = 0;
            assert_eq!(read_varint(payload, &mut pos).unwrap(), 11);
        }

        let mut session = SplitterSession::new();
        assert!(!session.in_progress());
        let first = session.receive(&payloads[0][1..], MAX_PACKET_S2C).unwrap();
        assert_eq!(first, None);
        assert!(session.in_progress());
        let second = session.receive(&payloads[1][1..], MAX_PACKET_S2C).unwrap();
        assert_eq!(second, None);
        assert!(session.in_progress());
        let third = session.receive(&payloads[2][1..], MAX_PACKET_S2C).unwrap();
        assert_eq!(third, Some(buffer));
        assert!(!session.in_progress());

        // The session is ready for another payload.
        let again = session.receive(&[2, 9, 8], 100).unwrap();
        assert_eq!(again, Some(vec![9, 8]));
    }

    #[test]
    fn splitter_handles_exact_multiples_and_a_zero_length_payload() {
        // A 4-byte buffer with limit 2: both chunks are full slices.
        let payloads = split_s2c_with_limit(&[1, 2, 3, 4], 5, 2);
        assert_eq!(payloads, vec![vec![5, 4, 1, 2], vec![5, 3, 4]]);
        let mut session = SplitterSession::new();
        assert_eq!(session.receive(&payloads[0][1..], 16).unwrap(), None);
        assert_eq!(
            session.receive(&payloads[1][1..], 16).unwrap(),
            Some(vec![1, 2, 3, 4])
        );

        // Announced length 0 with no data: completes immediately with an empty buffer.
        let mut session = SplitterSession::new();
        assert_eq!(
            session.receive(&[0x00], 16).unwrap(),
            Some(Vec::<u8>::new())
        );
        assert!(!session.in_progress());
    }

    #[test]
    fn splitter_session_rejects_oversized_lengths_and_bad_first_chunks() {
        let mut session = SplitterSession::new();
        // Announced 101 bytes with a maximum of 100.
        assert!(session.receive(&[101], 100).is_err());
        assert!(!session.in_progress());
        // Rejected lengths do not poison the session.
        assert_eq!(
            session.receive(&[2, b'o', b'k'], 100).unwrap(),
            Some(b"ok".to_vec())
        );
        // A first chunk with no readable varint length.
        let mut session = SplitterSession::new();
        assert!(session.receive(&[], 100).is_err());
        assert!(!session.in_progress());
        let mut session = SplitterSession::new();
        assert!(session.receive(&[0x80], 100).is_err());
        // A negative length.
        let mut session = SplitterSession::new();
        assert!(
            session
                .receive(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], 100)
                .is_err()
        );
        // The maximum itself is accepted.
        let mut session = SplitterSession::new();
        assert_eq!(session.receive(&[100], 100).unwrap(), None);
        assert!(session.in_progress());
        let data = vec![7u8; 100];
        assert_eq!(session.receive(&data, 100).unwrap(), Some(data));
    }

    #[test]
    fn default_splitter_limit_splits_by_max_payload_per_packet() {
        let buffer = vec![0x5Au8; MAX_PAYLOAD_PER_PACKET_S2C + 1];
        let payloads = split_s2c(&buffer, 11);
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0].len(), 1 + 3 + MAX_PAYLOAD_PER_PACKET_S2C);
        assert_eq!(payloads[1].len(), 1 + 1);
        let mut session = SplitterSession::new();
        assert_eq!(
            session.receive(&payloads[0][1..], MAX_PACKET_S2C).unwrap(),
            None
        );
        assert_eq!(
            session.receive(&payloads[1][1..], MAX_PACKET_S2C).unwrap(),
            Some(buffer)
        );
    }
}
