//! Minimal NBT writer and reader for the metadata, structure and paste compounds Servux
//! sends and receives.
//!
//! [`Tag`] models the thirteen vanilla tag types, [`write_network`] writes Minecraft's
//! "network NBT" (the root tag's type byte followed by its payload, with no root name, so an
//! empty compound is `0A 00` and no NBT at all is the single byte `00`, the End tag, as
//! vanilla's `writeNbt(null)` writes), and [`parse_network`] / [`parse_network_exact`] read
//! it back for the pure paste and litematic parsers. Multi-byte integers are big-endian,
//! strings and arrays carry vanilla's big-endian `u16` byte count / `i32` element count.
//!
//! The game's full NBT codec lives in `horizon-world`; this module is the dependency-free
//! subset the server-mods crate needs on its own.

/// NBT tag type ids, as vanilla's `Tag.TAG_*` constants.
pub const TAG_END: u8 = 0;
pub const TAG_BYTE: u8 = 1;
pub const TAG_SHORT: u8 = 2;
pub const TAG_INT: u8 = 3;
pub const TAG_LONG: u8 = 4;
pub const TAG_FLOAT: u8 = 5;
pub const TAG_DOUBLE: u8 = 6;
pub const TAG_BYTE_ARRAY: u8 = 7;
pub const TAG_STRING: u8 = 8;
pub const TAG_LIST: u8 = 9;
pub const TAG_COMPOUND: u8 = 10;
pub const TAG_INT_ARRAY: u8 = 11;
pub const TAG_LONG_ARRAY: u8 = 12;

/// One NBT tag. A compound keeps its entries in the order given (Java's `CompoundTag` is a
/// map, so any order decodes the same; writers here are deterministic).
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    /// The tag's wire type id (`TAG_*`).
    pub fn type_id(&self) -> u8 {
        match self {
            Tag::End => TAG_END,
            Tag::Byte(_) => TAG_BYTE,
            Tag::Short(_) => TAG_SHORT,
            Tag::Int(_) => TAG_INT,
            Tag::Long(_) => TAG_LONG,
            Tag::Float(_) => TAG_FLOAT,
            Tag::Double(_) => TAG_DOUBLE,
            Tag::ByteArray(_) => TAG_BYTE_ARRAY,
            Tag::String(_) => TAG_STRING,
            Tag::List(_) => TAG_LIST,
            Tag::Compound(_) => TAG_COMPOUND,
            Tag::IntArray(_) => TAG_INT_ARRAY,
            Tag::LongArray(_) => TAG_LONG_ARRAY,
        }
    }

    pub fn byte(v: i8) -> Tag {
        Tag::Byte(v)
    }

    pub fn short(v: i16) -> Tag {
        Tag::Short(v)
    }

    pub fn int(v: i32) -> Tag {
        Tag::Int(v)
    }

    pub fn long(v: i64) -> Tag {
        Tag::Long(v)
    }

    pub fn float(v: f32) -> Tag {
        Tag::Float(v)
    }

    pub fn double(v: f64) -> Tag {
        Tag::Double(v)
    }

    pub fn byte_array(v: impl Into<Vec<u8>>) -> Tag {
        Tag::ByteArray(v.into())
    }

    pub fn string(s: impl Into<String>) -> Tag {
        Tag::String(s.into())
    }

    /// Short alias of [`Tag::string`].
    pub fn str(s: impl Into<String>) -> Tag {
        Tag::string(s)
    }

    pub fn list(items: Vec<Tag>) -> Tag {
        Tag::List(items)
    }

    pub fn int_array(v: impl Into<Vec<i32>>) -> Tag {
        Tag::IntArray(v.into())
    }

    pub fn long_array(v: impl Into<Vec<i64>>) -> Tag {
        Tag::LongArray(v.into())
    }

    /// Looks up `key` in a compound tag. Returns `None` for a missing key or a non-compound
    /// tag; the first entry with the name wins.
    pub fn get(&self, key: &str) -> Option<&Tag> {
        let Tag::Compound(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find(|(name, _)| name.as_str() == key)
            .map(|(_, value)| value)
    }

    /// The string of a `Tag::String`, or `None` for any other tag.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::String(value) => Some(value.as_str()),
            _ => None,
        }
    }

    /// This tag as an `i32`: an `Int`, or a `Byte`, `Short` or in-range `Long`.
    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Tag::Byte(value) => Some(i32::from(*value)),
            Tag::Short(value) => Some(i32::from(*value)),
            Tag::Int(value) => Some(*value),
            Tag::Long(value) => i32::try_from(*value).ok(),
            _ => None,
        }
    }

    /// This tag as an `f64`: any numeric tag, widened.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Tag::Byte(value) => Some(f64::from(*value)),
            Tag::Short(value) => Some(f64::from(*value)),
            Tag::Int(value) => Some(f64::from(*value)),
            Tag::Long(value) => Some(*value as f64),
            Tag::Float(value) => Some(f64::from(*value)),
            Tag::Double(value) => Some(*value),
            _ => None,
        }
    }

    /// This tag as a boolean: `true` for a non-zero integer tag (`Byte`, `Short`, `Int` or
    /// `Long`), `false` for zero, and `None` for any other tag type.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Tag::Byte(value) => Some(*value != 0),
            Tag::Short(value) => Some(*value != 0),
            Tag::Int(value) => Some(*value != 0),
            Tag::Long(value) => Some(*value != 0),
            _ => None,
        }
    }

    /// The elements of a `Tag::List`, or `None` for any other tag.
    pub fn as_list(&self) -> Option<&[Tag]> {
        match self {
            Tag::List(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    /// A compound of `entries`, in the order given.
    pub fn compound<I, K>(entries: I) -> Tag
    where
        I: IntoIterator<Item = (K, Tag)>,
        K: Into<String>,
    {
        compound(entries)
    }

    /// Writes this tag's payload (everything after its type byte and, inside a compound, its
    /// name).
    fn write_payload(&self, out: &mut Vec<u8>) {
        match self {
            Tag::End => {}
            Tag::Byte(v) => out.push(*v as u8),
            Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::ByteArray(v) => {
                write_len(out, v.len());
                out.extend_from_slice(v);
            }
            Tag::String(s) => write_utf(out, s),
            Tag::List(items) => {
                // An empty list has element type End; a non-empty list takes the first
                // element's type and every element must match it.
                let element = items.first().map_or(TAG_END, Tag::type_id);
                debug_assert!(
                    items.iter().all(|item| item.type_id() == element),
                    "NBT list mixes tag types"
                );
                out.push(element);
                write_len(out, items.len());
                for item in items {
                    item.write_payload(out);
                }
            }
            Tag::Compound(entries) => {
                for (name, tag) in entries {
                    debug_assert!(!matches!(tag, Tag::End), "End tag inside compound: {name}");
                    if matches!(tag, Tag::End) {
                        continue;
                    }
                    out.push(tag.type_id());
                    write_utf(out, name);
                    tag.write_payload(out);
                }
                out.push(TAG_END);
            }
            Tag::IntArray(v) => {
                write_len(out, v.len());
                for n in v {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
            Tag::LongArray(v) => {
                write_len(out, v.len());
                for n in v {
                    out.extend_from_slice(&n.to_be_bytes());
                }
            }
        }
    }
}

/// A compound of `entries`, in the order given.
pub fn compound<I, K>(entries: I) -> Tag
where
    I: IntoIterator<Item = (K, Tag)>,
    K: Into<String>,
{
    Tag::Compound(
        entries
            .into_iter()
            .map(|(name, tag)| (name.into(), tag))
            .collect(),
    )
}

/// Encodes `tag` as Minecraft network NBT: the root type byte, then the payload with no root
/// name. `Tag::End` encodes to `[0]`; an empty compound to `[0x0A, 0x00]`.
pub fn write_network(tag: &Tag) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(tag.type_id());
    tag.write_payload(&mut out);
    out
}

/// Writes a big-endian `i32` element count.
fn write_len(out: &mut Vec<u8>, len: usize) {
    let len = i32::try_from(len).expect("NBT array or list longer than i32::MAX elements");
    out.extend_from_slice(&len.to_be_bytes());
}

/// Writes a big-endian `u16` byte count followed by the UTF-8 bytes.
fn write_utf(out: &mut Vec<u8>, s: &str) {
    let len = u16::try_from(s.len()).expect("NBT string longer than 65535 bytes");
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// Parses one network-NBT root tag (type byte + payload, no root name) at the start of
/// `data`, returning the tag and how many bytes it used.
pub fn parse_network(data: &[u8]) -> Result<(Tag, usize), String> {
    let mut pos = 0;
    let tag_type = read_u8(data, &mut pos)?;
    let tag = parse_payload(tag_type, data, &mut pos)?;
    Ok((tag, pos))
}

/// Parses `data` as exactly one network-NBT root tag, rejecting trailing bytes.
pub fn parse_network_exact(data: &[u8]) -> Result<Tag, String> {
    let (tag, used) = parse_network(data)?;
    let total = data.len();
    if used != total {
        return Err(format!(
            "trailing bytes after NBT: {used} of {total} bytes used"
        ));
    }
    Ok(tag)
}

fn parse_payload(tag_type: u8, data: &[u8], pos: &mut usize) -> Result<Tag, String> {
    Ok(match tag_type {
        TAG_END => Tag::End,
        TAG_BYTE => Tag::Byte(read_u8(data, pos)? as i8),
        TAG_SHORT => Tag::Short(i16::from_be_bytes(read_array::<2>(data, pos)?)),
        TAG_INT => Tag::Int(i32::from_be_bytes(read_array::<4>(data, pos)?)),
        TAG_LONG => Tag::Long(i64::from_be_bytes(read_array::<8>(data, pos)?)),
        TAG_FLOAT => Tag::Float(f32::from_be_bytes(read_array::<4>(data, pos)?)),
        TAG_DOUBLE => Tag::Double(f64::from_be_bytes(read_array::<8>(data, pos)?)),
        TAG_BYTE_ARRAY => {
            let len = read_len(data, pos)?;
            Tag::ByteArray(read_bytes(data, pos, len)?.to_vec())
        }
        TAG_STRING => Tag::String(read_utf(data, pos)?),
        TAG_LIST => {
            let element = read_u8(data, pos)?;
            let len = read_len(data, pos)?;
            let mut items = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                items.push(parse_payload(element, data, pos)?);
            }
            Tag::List(items)
        }
        TAG_COMPOUND => {
            let mut entries = Vec::new();
            loop {
                let entry_type = read_u8(data, pos)?;
                if entry_type == TAG_END {
                    break;
                }
                let name = read_utf(data, pos)?;
                let value = parse_payload(entry_type, data, pos)?;
                entries.push((name, value));
            }
            Tag::Compound(entries)
        }
        TAG_INT_ARRAY => {
            let len = read_len(data, pos)?;
            let mut values = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                values.push(i32::from_be_bytes(read_array::<4>(data, pos)?));
            }
            Tag::IntArray(values)
        }
        TAG_LONG_ARRAY => {
            let len = read_len(data, pos)?;
            let mut values = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                values.push(i64::from_be_bytes(read_array::<8>(data, pos)?));
            }
            Tag::LongArray(values)
        }
        other => return Err(format!("unknown NBT tag type {other}")),
    })
}

fn read_u8(data: &[u8], pos: &mut usize) -> Result<u8, String> {
    let byte = *data
        .get(*pos)
        .ok_or_else(|| "unexpected end of NBT".to_owned())?;
    *pos += 1;
    Ok(byte)
}

fn read_bytes<'a>(data: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8], String> {
    let end = (*pos)
        .checked_add(len)
        .ok_or_else(|| "NBT length overflow".to_owned())?;
    let bytes = data
        .get(*pos..end)
        .ok_or_else(|| "unexpected end of NBT".to_owned())?;
    *pos = end;
    Ok(bytes)
}

fn read_array<const N: usize>(data: &[u8], pos: &mut usize) -> Result<[u8; N], String> {
    let bytes = read_bytes(data, pos, N)?;
    let mut out = [0u8; N];
    out.copy_from_slice(bytes);
    Ok(out)
}

fn read_len(data: &[u8], pos: &mut usize) -> Result<usize, String> {
    let len = i32::from_be_bytes(read_array::<4>(data, pos)?);
    usize::try_from(len).map_err(|_| format!("negative NBT length {len}"))
}

fn read_utf(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let len = usize::from(u16::from_be_bytes(read_array::<2>(data, pos)?));
    let bytes = read_bytes(data, pos, len)?;
    String::from_utf8(bytes.to_vec()).map_err(|_| "invalid UTF-8 in NBT string".to_owned())
}

/// Test-only shims over the network-NBT reader, kept under the module path the existing
/// servux tests import (`compound_get`, panicking `parse_network_exact`, and the
/// `(tag, used)` form of `parse_network`).
#[cfg(test)]
pub(crate) mod test_support {
    use super::Tag;

    /// Parses one network-NBT root tag (type byte + payload, no root name) at the start of
    /// `data`, returning the tag and how many bytes it used.
    pub(crate) fn parse_network(data: &[u8]) -> Result<(Tag, usize), String> {
        super::parse_network(data)
    }

    /// Parses `bytes` as exactly one network-NBT tag, panicking if bytes are left over.
    pub(crate) fn parse_network_exact(bytes: &[u8]) -> Tag {
        super::parse_network_exact(bytes).expect("valid network NBT")
    }

    /// Looks up a key of a compound tag, panicking when the tag is not a compound or the key
    /// is missing.
    pub(crate) fn compound_get<'a>(tag: &'a Tag, key: &str) -> &'a Tag {
        let Tag::Compound(entries) = tag else {
            panic!("expected a compound, got {tag:?}");
        };
        entries
            .iter()
            .find(|(name, _)| name.as_str() == key)
            .map_or_else(
                || panic!("missing compound key {key:?} in {entries:?}"),
                |(_, v)| v,
            )
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::parse_network;
    use super::*;

    fn parsed(bytes: &[u8]) -> Tag {
        let (tag, used) = parse_network(bytes).unwrap();
        assert_eq!(used, bytes.len());
        tag
    }

    #[test]
    fn empty_compound_is_root_type_then_end() {
        let empty = Tag::Compound(Vec::new());
        assert_eq!(write_network(&empty), [0x0A, 0x00]);
        assert_eq!(parsed(&[0x0A, 0x00]), empty);
        let no_entries: Vec<(String, Tag)> = Vec::new();
        assert_eq!(compound(no_entries), empty);
    }

    #[test]
    fn compound_with_one_int_matches_the_wire_bytes() {
        let tag = compound([("a", Tag::int(1))]);
        // Root compound, entry type Int (3), name length 1, "a", big-endian 1, End.
        assert_eq!(
            write_network(&tag),
            [0x0A, 0x03, 0x00, 0x01, 0x61, 0x00, 0x00, 0x00, 0x01, 0x00]
        );
        assert_eq!(parsed(&write_network(&tag)), tag);
    }

    #[test]
    fn list_of_ints_writes_the_element_type_and_count() {
        let tag = Tag::List(vec![Tag::Int(1), Tag::Int(2)]);
        assert_eq!(
            write_network(&tag),
            [
                0x09, 0x03, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02
            ]
        );
        assert_eq!(parsed(&write_network(&tag)), tag);
        // An empty list has element type End.
        assert_eq!(
            write_network(&Tag::List(vec![])),
            [0x09, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn strings_are_u16_length_prefixed_utf8() {
        let tag = Tag::string("hi");
        assert_eq!(write_network(&tag), [0x08, 0x00, 0x02, b'h', b'i']);
        assert_eq!(parsed(&write_network(&tag)), tag);
        let empty = Tag::string("");
        assert_eq!(write_network(&empty), [0x08, 0x00, 0x00]);
        let text = "héllo ✓";
        let bytes = write_network(&Tag::string(text));
        assert_eq!(&bytes[1..3], (text.len() as u16).to_be_bytes().as_slice());
        assert_eq!(parsed(&bytes), Tag::string(text));
    }

    #[test]
    fn arrays_write_lengths_and_big_endian_elements() {
        let ints = Tag::IntArray(vec![1, -2, 0x0102_0304]);
        let mut expected = vec![0x0B, 0x00, 0x00, 0x00, 0x03];
        expected.extend(1i32.to_be_bytes());
        expected.extend((-2i32).to_be_bytes());
        expected.extend(0x0102_0304i32.to_be_bytes());
        assert_eq!(write_network(&ints), expected);
        assert_eq!(parsed(&expected), ints);

        let bytes = Tag::ByteArray(vec![0xDE, 0xAD]);
        assert_eq!(
            write_network(&bytes),
            [0x07, 0x00, 0x00, 0x00, 0x02, 0xDE, 0xAD]
        );
        assert_eq!(parsed(&write_network(&bytes)), bytes);

        let longs = Tag::LongArray(vec![-1, i64::MAX]);
        let mut expected = vec![0x0C, 0x00, 0x00, 0x00, 0x02];
        expected.extend((-1i64).to_be_bytes());
        expected.extend(i64::MAX.to_be_bytes());
        assert_eq!(write_network(&longs), expected);
        assert_eq!(parsed(&expected), longs);
    }

    #[test]
    fn every_scalar_tag_round_trips() {
        let tag = compound([
            ("byte", Tag::Byte(-5)),
            ("short", Tag::Short(-300)),
            ("int", Tag::Int(-70_000)),
            ("long", Tag::Long(-5_000_000_000)),
            ("float", Tag::Float(1.5)),
            ("double", Tag::Double(-2.25)),
        ]);
        assert_eq!(parsed(&write_network(&tag)), tag);
        assert_eq!(write_network(&Tag::Byte(-1)), [0x01, 0xFF]);
        assert_eq!(write_network(&Tag::Short(-2)), [0x02, 0xFF, 0xFE]);
        assert_eq!(
            write_network(&Tag::Float(1.5)),
            [0x05, 0x3F, 0xC0, 0x00, 0x00]
        );
        assert_eq!(
            write_network(&Tag::Double(-2.25)),
            [0x06, 0xC0, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn nested_compounds_lists_and_insertion_order_round_trip() {
        let tag = Tag::compound([
            ("id", Tag::str("minecraft:village")),
            (
                "Children",
                Tag::list(vec![
                    Tag::compound([("BB", Tag::int_array([1, 2, 3, 4, 5, 6]))]),
                    Tag::compound([("BB", Tag::int_array([-1, -2, -3, 0, 0, 0]))]),
                ]),
            ),
            ("ExpandBox", Tag::byte(1)),
        ]);
        let bytes = write_network(&tag);
        assert_eq!(parsed(&bytes), tag);
        // Keys are written in the order given.
        let Tag::Compound(entries) = &tag else {
            panic!("compound helper returned the wrong variant");
        };
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, vec!["id", "Children", "ExpandBox"]);
    }

    #[test]
    fn type_ids_match_the_nbt_spec() {
        assert_eq!(Tag::End.type_id(), 0);
        assert_eq!(Tag::byte(0).type_id(), 1);
        assert_eq!(Tag::short(0).type_id(), 2);
        assert_eq!(Tag::int(0).type_id(), 3);
        assert_eq!(Tag::long(0).type_id(), 4);
        assert_eq!(Tag::float(0.0).type_id(), 5);
        assert_eq!(Tag::double(0.0).type_id(), 6);
        assert_eq!(Tag::byte_array(Vec::new()).type_id(), 7);
        assert_eq!(Tag::string("").type_id(), 8);
        assert_eq!(Tag::list(Vec::new()).type_id(), 9);
        assert_eq!(Tag::compound(Vec::<(String, Tag)>::new()).type_id(), 10);
        assert_eq!(Tag::int_array(Vec::new()).type_id(), 11);
        assert_eq!(Tag::long_array(Vec::new()).type_id(), 12);
    }

    #[test]
    fn end_tag_encodes_as_the_single_zero_byte() {
        assert_eq!(write_network(&Tag::End), [0x00]);
        assert_eq!(parsed(&[0x00]), Tag::End);
    }

    #[test]
    fn parse_network_exact_rejects_trailing_truncated_and_unknown_bytes() {
        assert!(parse_network_exact(&[]).is_err());
        assert!(parse_network_exact(&[0x0A]).is_err());
        assert!(parse_network_exact(&[0x0A, 0x00, 0x00]).is_err());
        assert!(parse_network_exact(&[0x0D]).is_err());
        assert_eq!(
            parse_network_exact(&[0x0A, 0x00]).unwrap(),
            Tag::Compound(vec![])
        );
        // parse_network itself reports how many bytes the tag used.
        let (tag, used) = parse_network(&[0x0A, 0x00, 0xFF]).unwrap();
        assert_eq!(used, 2);
        assert_eq!(tag, Tag::Compound(vec![]));
    }

    #[test]
    fn tag_accessors_read_compounds_scalars_booleans_and_lists() {
        let tag = compound([
            ("name", Tag::string("x")),
            ("count", Tag::int(-5)),
            ("byte", Tag::byte(1)),
            ("short", Tag::short(300)),
            ("long", Tag::long(7)),
            ("long_big", Tag::long(i64::from(i32::MAX) + 1)),
            ("double", Tag::double(1.5)),
            ("float", Tag::float(-2.5)),
            ("flag", Tag::byte(0)),
            ("items", Tag::list(vec![Tag::int(1), Tag::int(2)])),
        ]);
        assert_eq!(tag.get("name").and_then(Tag::as_str), Some("x"));
        assert_eq!(tag.get("missing"), None);
        assert_eq!(tag.get("count").and_then(Tag::as_i32), Some(-5));
        assert_eq!(tag.get("byte").and_then(Tag::as_i32), Some(1));
        assert_eq!(tag.get("short").and_then(Tag::as_i32), Some(300));
        assert_eq!(tag.get("long").and_then(Tag::as_i32), Some(7));
        assert_eq!(tag.get("long_big").and_then(Tag::as_i32), None);
        assert_eq!(tag.get("count").and_then(Tag::as_f64), Some(-5.0));
        assert_eq!(tag.get("double").and_then(Tag::as_f64), Some(1.5));
        assert_eq!(tag.get("float").and_then(Tag::as_f64), Some(-2.5));
        assert_eq!(tag.get("byte").and_then(Tag::as_bool), Some(true));
        assert_eq!(tag.get("flag").and_then(Tag::as_bool), Some(false));
        assert_eq!(tag.get("name").and_then(Tag::as_bool), None);
        assert_eq!(
            tag.get("items").and_then(Tag::as_list).map(|items| items.len()),
            Some(2)
        );
        assert_eq!(tag.get("name").and_then(Tag::as_list), None);
        // Non-compounds have no keys, and scalar accessors reject other types.
        assert_eq!(Tag::int(1).get("x"), None);
        assert_eq!(Tag::int(1).as_str(), None);
        assert_eq!(Tag::string("1").as_i32(), None);
        assert_eq!(Tag::string("1").as_f64(), None);
        assert_eq!(Tag::list(vec![]).as_list().map(|items| items.len()), Some(0));
    }
}
