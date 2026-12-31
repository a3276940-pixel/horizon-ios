//! Servux 0.6.1's Litematica file-transfer tasks on `servux:litematics`: the
//! `Litematic-Transmit*` task compounds and the per-player slice buffer that reassembles a
//! file from `Litematic-TransmitStart` / `Litematic-TransmitData` /
//! `Litematic-TransmitEnd` / `Litematic-TransmitCancel`.
//!
//! A task compound's `Task` string selects an operation (other tasks, absent or
//! `"LitematicaPaste"`, belong to the paste parser):
//!
//! - `Litematic-TransmitStart`: `SliceKey` (`Long`, default -1 is invalid), `FileName`
//!   (string, default `"default_file"`), `FileType` (string, default `"litematic"`; one of
//!   `litematic`, `schematic`, `sponge`, `vanilla_nbt`, `JSON`) and an optional
//!   `PlacementData` compound (a `SchematicPlacement`, passed on to the paste).
//! - `Litematic-TransmitData`: `SliceKey`, `Slice` (`Int` >= 0), `Size` (`Int` >= 0) and
//!   `Data` (a non-empty `ByteArray`). The slice is stored truncated to `Size` bytes under
//!   its slice index; any slice size is accepted (Litematica usually sends 16384-byte
//!   slices). Invalid slice data is rejected and leaves the buffer unchanged.
//! - `Litematic-TransmitEnd`: `SliceKey`, `TotalSize` (`Int` > 0) and `TotalSlices`
//!   (`Int` > 0); removes the session and returns the file's bytes and optional placement
//!   data. Slices `0..total_slices` are concatenated in order when all are present, else the
//!   slices that arrived are concatenated in slice-index order; the result is truncated to
//!   `TotalSize` and an empty buffer is an error.
//! - `Litematic-TransmitCancel`: drops the session, with no error when there is none.
//!
//! Each player has at most one active session. A `Start` with the same `SliceKey` as the
//! active session is ignored, as Java's `createBuffer` logs and ignores a duplicate key; a
//! `Start` with another key replaces the player's session.

use super::nbt::Tag;
use std::collections::{BTreeMap, HashMap};

pub const TASK_START: &str = "Litematic-TransmitStart";
pub const TASK_DATA: &str = "Litematic-TransmitData";
pub const TASK_END: &str = "Litematic-TransmitEnd";
pub const TASK_CANCEL: &str = "Litematic-TransmitCancel";
/// `SchematicBuffer.BUFFER_SIZE`: the slice size Litematica normally uses. Any size is
/// accepted by [`parse_file_transmit`] and [`TransmitSessions`].
pub const DEFAULT_SLICE_SIZE: usize = 16384;
const DEFAULT_FILE_NAME: &str = "default_file";
const DEFAULT_FILE_TYPE: &str = "litematic";

/// One `Litematic-Transmit*` task compound.
#[derive(Clone, Debug, PartialEq)]
pub enum FileTransmitPacket {
    Start {
        slice_key: i64,
        file_name: String,
        file_type: String,
        placement_data: Option<Tag>,
    },
    Data {
        slice_key: i64,
        slice: i32,
        size: i32,
        data: Vec<u8>,
    },
    End {
        slice_key: i64,
        total_size: i32,
        total_slices: i32,
    },
    Cancel {
        slice_key: i64,
    },
}

/// Whether `task` names one of the four file-transfer tasks.
pub fn is_transmit_task(task: &str) -> bool {
    task == TASK_START || task == TASK_DATA || task == TASK_END || task == TASK_CANCEL
}

/// Parses a litematic upload compound into a file-transfer packet. Returns `Ok(None)` when
/// the compound is not a file-transfer task (no `Task`, a non-string `Task`, or a task such
/// as `LitematicaPaste` that the paste parser handles); malformed fields of a transfer task
/// are errors.
pub fn parse_file_transmit(tag: &Tag) -> Result<Option<FileTransmitPacket>, String> {
    if !matches!(tag, Tag::Compound(_)) {
        return Err("file transmit root is not a compound".to_owned());
    }
    let Some(task) = tag.get("Task") else {
        return Ok(None);
    };
    let Some(task) = task.as_str() else {
        return Ok(None);
    };
    if !is_transmit_task(task) {
        return Ok(None);
    }
    let slice_key = match tag.get("SliceKey") {
        None => -1,
        Some(value) => int64_value(value)
            .ok_or_else(|| "file transmit SliceKey is not an integer".to_owned())?,
    };
    if slice_key == -1 {
        return Err("file transmit has an invalid SliceKey (-1)".to_owned());
    }
    if task == TASK_START {
        let file_name = match tag.get("FileName") {
            None => DEFAULT_FILE_NAME.to_owned(),
            Some(value) => value
                .as_str()
                .ok_or_else(|| "file transmit FileName is not a string".to_owned())?
                .to_owned(),
        };
        let file_type = match tag.get("FileType") {
            None => DEFAULT_FILE_TYPE.to_owned(),
            Some(value) => {
                let raw = value
                    .as_str()
                    .ok_or_else(|| "file transmit FileType is not a string".to_owned())?;
                normalize_file_type(raw)
                    .ok_or_else(|| format!("invalid file transmit FileType {raw:?}"))?
                    .to_owned()
            }
        };
        let placement_data = match tag.get("PlacementData") {
            None => None,
            Some(value) if matches!(value, Tag::Compound(_)) => Some(value.clone()),
            Some(_) => {
                return Err("file transmit PlacementData is not a compound".to_owned());
            }
        };
        return Ok(Some(FileTransmitPacket::Start {
            slice_key,
            file_name,
            file_type,
            placement_data,
        }));
    }
    if task == TASK_DATA {
        let slice = required_int(tag, "Slice")?;
        let size = required_int(tag, "Size")?;
        let data = match tag.get("Data") {
            Some(Tag::ByteArray(bytes)) if !bytes.is_empty() => bytes.clone(),
            Some(Tag::ByteArray(_)) | None => {
                return Err("file transmit Data is empty".to_owned());
            }
            Some(_) => {
                return Err("file transmit Data is not a byte array".to_owned());
            }
        };
        if slice < 0 || size < 0 {
            return Err(format!(
                "file transmit has invalid Slice {slice} or Size {size}"
            ));
        }
        return Ok(Some(FileTransmitPacket::Data {
            slice_key,
            slice,
            size,
            data,
        }));
    }
    if task == TASK_END {
        let total_size = required_int(tag, "TotalSize")?;
        let total_slices = required_int(tag, "TotalSlices")?;
        if total_size <= 0 || total_slices <= 0 {
            return Err(format!(
                "file transmit has invalid TotalSize {total_size} or TotalSlices {total_slices}"
            ));
        }
        return Ok(Some(FileTransmitPacket::End {
            slice_key,
            total_size,
            total_slices,
        }));
    }
    if task == TASK_CANCEL {
        return Ok(Some(FileTransmitPacket::Cancel { slice_key }));
    }
    Ok(None)
}

fn normalize_file_type(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "litematic" => Some("litematic"),
        "schematic" => Some("schematic"),
        "sponge" => Some("sponge"),
        "vanilla_nbt" => Some("vanilla_nbt"),
        "json" => Some("JSON"),
        _ => None,
    }
}

fn int64_value(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Byte(value) => Some(i64::from(*value)),
        Tag::Short(value) => Some(i64::from(*value)),
        Tag::Int(value) => Some(i64::from(*value)),
        Tag::Long(value) => Some(*value),
        _ => None,
    }
}

fn required_int(tag: &Tag, key: &str) -> Result<i32, String> {
    match tag.get(key) {
        Some(value) => value
            .as_i32()
            .ok_or_else(|| format!("file transmit {key} is not an integer")),
        None => Err(format!("file transmit is missing {key}")),
    }
}

/// A completed file transfer: the file's name and type, its reassembled bytes, and the
/// optional `PlacementData` from its start packet.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishedFile {
    pub name: String,
    pub file_type: String,
    pub bytes: Vec<u8>,
    pub placement_data: Option<Tag>,
}

/// What a received file-transfer packet did to the player's session.
#[derive(Clone, Debug, PartialEq)]
pub enum TransmitEvent {
    Started { slice_key: i64 },
    Stored { slice_key: i64, slice: i32 },
    Finished(FinishedFile),
    Cancelled { slice_key: i64 },
    /// A duplicate `Start` for the active session's `SliceKey` was ignored.
    Ignored,
}

/// The active file transfer of one player.
#[derive(Clone, Debug, PartialEq)]
pub struct TransmitSession {
    pub slice_key: i64,
    pub name: String,
    pub file_type: String,
    pub placement_data: Option<Tag>,
    /// Received slices by slice index, each already truncated to its `Size`.
    pub slices: BTreeMap<i32, Vec<u8>>,
}

/// The per-player file-transfer sessions of `servux:litematics`.
#[derive(Clone, Debug, Default)]
pub struct TransmitSessions {
    active: HashMap<u128, TransmitSession>,
}

impl TransmitSessions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }

    pub fn session(&self, player: u128) -> Option<&TransmitSession> {
        self.active.get(&player)
    }

    /// Feeds one parsed file-transfer packet for `player`.
    pub fn receive(
        &mut self,
        player: u128,
        packet: FileTransmitPacket,
    ) -> Result<TransmitEvent, String> {
        match packet {
            FileTransmitPacket::Start {
                slice_key,
                file_name,
                file_type,
                placement_data,
            } => {
                if self
                    .active
                    .values()
                    .any(|session| session.slice_key == slice_key)
                {
                    return Ok(TransmitEvent::Ignored);
                }
                self.active.insert(
                    player,
                    TransmitSession {
                        slice_key,
                        name: file_name,
                        file_type,
                        placement_data,
                        slices: BTreeMap::new(),
                    },
                );
                Ok(TransmitEvent::Started { slice_key })
            }
            FileTransmitPacket::Data {
                slice_key,
                slice,
                size,
                data,
            } => {
                let Some(session) = self.active.get_mut(&player) else {
                    return Err("no file transmit session for player".to_owned());
                };
                if session.slice_key != slice_key {
                    return Err(format!(
                        "file transmit SliceKey {slice_key} does not match the active session {}",
                        session.slice_key
                    ));
                }
                if slice < 0 || size < 0 || data.is_empty() {
                    return Err(format!(
                        "invalid file transmit slice {slice} (size {size}, {} bytes)",
                        data.len()
                    ));
                }
                let take = (size as usize).min(data.len());
                session.slices.insert(slice, data[..take].to_vec());
                Ok(TransmitEvent::Stored { slice_key, slice })
            }
            FileTransmitPacket::End {
                slice_key,
                total_size,
                total_slices,
            } => {
                let file = self.finish(player, slice_key, total_size, total_slices)?;
                Ok(TransmitEvent::Finished(file))
            }
            FileTransmitPacket::Cancel { slice_key } => {
                self.cancel(player, slice_key);
                Ok(TransmitEvent::Cancelled { slice_key })
            }
        }
    }

    /// Finishes the player's session for `slice_key`: gathers its slices in slice order,
    /// removes the session, and returns the file. A missing session, a mismatched key, a
    /// negative total or an empty buffer is an error.
    pub fn finish(
        &mut self,
        player: u128,
        slice_key: i64,
        total_size: i32,
        total_slices: i32,
    ) -> Result<FinishedFile, String> {
        let Some(active) = self.active.get(&player) else {
            return Err("no file transmit session for player".to_owned());
        };
        if active.slice_key != slice_key {
            return Err(format!(
                "file transmit SliceKey {slice_key} does not match the active session {}",
                active.slice_key
            ));
        }
        let session = self.active.remove(&player).expect("checked active session");
        if total_size < 0 || total_slices < 0 {
            return Err(format!(
                "file transmit has invalid TotalSize {total_size} or TotalSlices {total_slices}"
            ));
        }
        let mut bytes = Vec::new();
        let contiguous = total_slices > 0
            && (0..total_slices).all(|index| session.slices.contains_key(&index));
        if contiguous {
            for index in 0..total_slices {
                if let Some(slice) = session.slices.get(&index) {
                    bytes.extend_from_slice(slice);
                }
            }
        } else {
            for slice in session.slices.values() {
                bytes.extend_from_slice(slice);
            }
        }
        let cap = total_size as usize;
        if bytes.len() > cap {
            bytes.truncate(cap);
        }
        if bytes.is_empty() {
            return Err("file transmit buffer is empty".to_owned());
        }
        Ok(FinishedFile {
            name: session.name,
            file_type: session.file_type,
            bytes,
            placement_data: session.placement_data,
        })
    }

    /// Drops the player's session when its `SliceKey` matches; with no matching session it
    /// does nothing.
    pub fn cancel(&mut self, player: u128, slice_key: i64) {
        if self
            .active
            .get(&player)
            .is_some_and(|session| session.slice_key == slice_key)
        {
            self.active.remove(&player);
        }
    }

    /// Drops the player's session when they leave.
    pub fn remove_player(&mut self, player: u128) {
        self.active.remove(&player);
    }

    pub fn clear(&mut self) {
        self.active.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start_tag(key: i64, name: Option<&str>, file_type: Option<&str>) -> Tag {
        let mut entries: Vec<(&str, Tag)> = vec![
            ("Task", Tag::string(TASK_START)),
            ("SliceKey", Tag::long(key)),
        ];
        if let Some(name) = name {
            entries.push(("FileName", Tag::string(name)));
        }
        if let Some(file_type) = file_type {
            entries.push(("FileType", Tag::string(file_type)));
        }
        Tag::compound(entries)
    }

    fn data_tag(key: i64, slice: i32, size: i32, data: &[u8]) -> Tag {
        Tag::compound([
            ("Task", Tag::string(TASK_DATA)),
            ("SliceKey", Tag::long(key)),
            ("Slice", Tag::int(slice)),
            ("Size", Tag::int(size)),
            ("Data", Tag::byte_array(data.to_vec())),
        ])
    }

    fn end_tag(key: i64, total_size: i32, total_slices: i32) -> Tag {
        Tag::compound([
            ("Task", Tag::string(TASK_END)),
            ("SliceKey", Tag::long(key)),
            ("TotalSize", Tag::int(total_size)),
            ("TotalSlices", Tag::int(total_slices)),
        ])
    }

    fn parse(tag: &Tag) -> Result<Option<FileTransmitPacket>, String> {
        parse_file_transmit(tag)
    }

    fn receive_tag(
        sessions: &mut TransmitSessions,
        player: u128,
        tag: &Tag,
    ) -> Result<TransmitEvent, String> {
        let packet = parse(tag)?.expect("a transfer task");
        sessions.receive(player, packet)
    }

    #[test]
    fn parse_file_transmit_reads_the_four_tasks_and_leaves_paste_tasks_alone() {
        let start = parse(&start_tag(7, Some("house"), Some("LITEMATIC")))
            .unwrap()
            .unwrap();
        assert_eq!(
            start,
            FileTransmitPacket::Start {
                slice_key: 7,
                file_name: "house".to_owned(),
                file_type: "litematic".to_owned(),
                placement_data: None,
            }
        );
        let defaults = parse(&Tag::compound([
            ("Task", Tag::string(TASK_START)),
            ("SliceKey", Tag::long(0)),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            defaults,
            FileTransmitPacket::Start {
                slice_key: 0,
                file_name: "default_file".to_owned(),
                file_type: "litematic".to_owned(),
                placement_data: None,
            }
        );
        let placement = Tag::compound([("Name", Tag::string("P"))]);
        let with_placement = parse(&Tag::compound([
            ("Task", Tag::string(TASK_START)),
            ("SliceKey", Tag::long(-9)),
            ("FileType", Tag::string("JSON")),
            ("PlacementData", placement.clone()),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            with_placement,
            FileTransmitPacket::Start {
                slice_key: -9,
                file_name: "default_file".to_owned(),
                file_type: "JSON".to_owned(),
                placement_data: Some(placement),
            }
        );

        let data = parse(&data_tag(7, 2, 4, b"abcdef")).unwrap().unwrap();
        assert_eq!(
            data,
            FileTransmitPacket::Data {
                slice_key: 7,
                slice: 2,
                size: 4,
                data: b"abcdef".to_vec(),
            }
        );
        let end = parse(&end_tag(7, 10, 3)).unwrap().unwrap();
        assert_eq!(
            end,
            FileTransmitPacket::End {
                slice_key: 7,
                total_size: 10,
                total_slices: 3,
            }
        );
        let cancel = parse(&Tag::compound([
            ("Task", Tag::string(TASK_CANCEL)),
            ("SliceKey", Tag::long(7)),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(cancel, FileTransmitPacket::Cancel { slice_key: 7 });

        // Other tasks and non-transfer compounds belong to the paste parser.
        for tag in [
            Tag::compound([("Schematic", Tag::int(1))]),
            Tag::compound([("Task", Tag::string("LitematicaPaste"))]),
            Tag::compound([("Task", Tag::string("litematicapaste"))]),
            Tag::compound([("Task", Tag::string("OtherTask"))]),
            Tag::compound([("Task", Tag::int(1))]),
        ] {
            assert_eq!(parse(&tag).unwrap(), None, "{tag:?}");
        }
        assert!(parse(&Tag::int(1)).is_err());
        assert!(is_transmit_task(TASK_START));
        assert!(is_transmit_task(TASK_CANCEL));
        assert!(!is_transmit_task("LitematicaPaste"));
    }

    #[test]
    fn parse_file_transmit_rejects_malformed_transfer_fields() {
        // Invalid SliceKey (missing or -1) for every task.
        for task in [TASK_START, TASK_DATA, TASK_END, TASK_CANCEL] {
            let missing = Tag::compound([("Task", Tag::string(task))]);
            assert!(parse(&missing).is_err(), "{task} missing SliceKey");
            let invalid = Tag::compound([
                ("Task", Tag::string(task)),
                ("SliceKey", Tag::long(-1)),
            ]);
            assert!(parse(&invalid).is_err(), "{task} SliceKey -1");
        }
        // Start: bad FileName, FileType and PlacementData.
        assert!(
            parse(&Tag::compound([
                ("Task", Tag::string(TASK_START)),
                ("SliceKey", Tag::long(1)),
                ("FileName", Tag::int(1)),
            ]))
            .is_err()
        );
        assert!(
            parse(&start_tag(1, None, Some("bogus"))).is_err()
        );
        assert!(
            parse(&Tag::compound([
                ("Task", Tag::string(TASK_START)),
                ("SliceKey", Tag::long(1)),
                ("PlacementData", Tag::int(1)),
            ]))
            .is_err()
        );
        for valid in ["schematic", "sponge", "vanilla_nbt", "json"] {
            assert!(
                parse(&start_tag(1, None, Some(valid))).unwrap().is_some(),
                "file type {valid}"
            );
        }
        // Data: negative slice or size, empty or non-array data, missing fields.
        for bad in [
            data_tag(1, -1, 4, b"abcd"),
            data_tag(1, 0, -1, b"abcd"),
            data_tag(1, 0, 4, b""),
            Tag::compound([
                ("Task", Tag::string(TASK_DATA)),
                ("SliceKey", Tag::long(1)),
                ("Slice", Tag::int(0)),
                ("Size", Tag::int(4)),
                ("Data", Tag::int_array([1, 2])),
            ]),
            Tag::compound([
                ("Task", Tag::string(TASK_DATA)),
                ("SliceKey", Tag::long(1)),
                ("Slice", Tag::int(0)),
                ("Size", Tag::int(4)),
            ]),
            Tag::compound([
                ("Task", Tag::string(TASK_DATA)),
                ("SliceKey", Tag::long(1)),
                ("Slice", Tag::string("0")),
                ("Size", Tag::int(4)),
                ("Data", Tag::byte_array(vec![1])),
            ]),
        ] {
            assert!(parse(&bad).is_err(), "{bad:?}");
        }
        // End: negative or missing totals.
        assert!(parse(&end_tag(1, -1, 1)).is_err());
        assert!(parse(&end_tag(1, 4, -1)).is_err());
        assert!(
            parse(&Tag::compound([
                ("Task", Tag::string(TASK_END)),
                ("SliceKey", Tag::long(1)),
                ("TotalSize", Tag::int(4)),
            ]))
            .is_err()
        );
    }

    #[test]
    fn sessions_reassemble_out_of_order_slices_in_index_order() {
        let mut sessions = TransmitSessions::new();
        let player = 0xAB;
        assert_eq!(
            receive_tag(&mut sessions, player, &start_tag(42, Some("house"), None)).unwrap(),
            TransmitEvent::Started { slice_key: 42 }
        );
        // Slice 2 arrives first, then 0 and 1; sizes differ from data lengths to check truncation.
        receive_tag(&mut sessions, player, &data_tag(42, 2, 3, b"ghixx")).unwrap();
        receive_tag(&mut sessions, player, &data_tag(42, 0, 5, b"abcde")).unwrap();
        receive_tag(&mut sessions, player, &data_tag(42, 1, 4, b"fghi")).unwrap();
        let session = sessions.session(player).unwrap();
        assert_eq!(session.slices.len(), 3);
        assert_eq!(session.slices[&2], b"ghi".to_vec());
        assert_eq!(session.name, "house");
        // TotalSize is 9 while the slices hold 12 bytes (slice 2's truncated "ghi"
        // follows slice 1's "fghi"), so the trailing slice bytes are cut at TotalSize.
        let finished = receive_tag(&mut sessions, player, &end_tag(42, 9, 3)).unwrap();
        let TransmitEvent::Finished(file) = finished else {
            panic!("expected finished, got {finished:?}");
        };
        assert_eq!(file.name, "house");
        assert_eq!(file.file_type, "litematic");
        assert_eq!(file.bytes, b"abcdefghi".to_vec());
        assert_eq!(file.placement_data, None);
        assert!(sessions.session(player).is_none());
    }

    #[test]
    fn sessions_keep_placement_data_and_handle_incomplete_slices_and_totals() {
        let mut sessions = TransmitSessions::new();
        let player = 1;
        let placement = Tag::compound([("Origin", Tag::int_array([1, 2, 3]))]);
        let start = Tag::compound([
            ("Task", Tag::string(TASK_START)),
            ("SliceKey", Tag::long(5)),
            ("FileName", Tag::string("f")),
            ("FileType", Tag::string("schematic")),
            ("PlacementData", placement.clone()),
        ]);
        receive_tag(&mut sessions, player, &start).unwrap();
        // Slice 1 arrived but slice 0 did not: the available slices are concatenated sorted.
        receive_tag(&mut sessions, player, &data_tag(5, 1, 2, b"cd")).unwrap();
        let finished = sessions
            .finish(player, 5, 10, 2)
            .expect("available slices gather");
        assert_eq!(finished.bytes, b"cd".to_vec());
        assert_eq!(finished.file_type, "schematic");
        assert_eq!(finished.placement_data, Some(placement));

        // TotalSize truncates a larger buffer; slice sizes truncate each slice.
        receive_tag(&mut sessions, player, &start_tag(6, None, None)).unwrap();
        receive_tag(&mut sessions, player, &data_tag(6, 0, 2, b"abcdef")).unwrap();
        receive_tag(&mut sessions, player, &data_tag(6, 1, 10, b"ghij")).unwrap();
        let finished = sessions.finish(player, 6, 3, 2).unwrap();
        assert_eq!(finished.bytes, b"abg".to_vec());

        // Empty or missing buffer, negative totals and mismatched keys are errors.
        assert!(
            sessions.finish(player, 6, 3, 2).is_err(),
            "session removed on finish"
        );
        receive_tag(&mut sessions, player, &start_tag(7, None, None)).unwrap();
        assert!(sessions.finish(player, 7, -1, 1).is_err(), "negative total");
        assert!(sessions.session(player).is_none());
        receive_tag(&mut sessions, player, &start_tag(8, None, None)).unwrap();
        assert!(sessions.finish(player, 9, 1, 1).is_err(), "wrong key");
        assert!(sessions.finish(player, 8, 1, 1).is_err(), "empty buffer");
        assert!(sessions.session(player).is_none());
    }

    #[test]
    fn sessions_ignore_duplicate_start_and_replace_another_key() {
        let mut sessions = TransmitSessions::new();
        let player = 9;
        assert_eq!(
            receive_tag(&mut sessions, player, &start_tag(10, Some("a"), None)).unwrap(),
            TransmitEvent::Started { slice_key: 10 }
        );
        receive_tag(&mut sessions, player, &data_tag(10, 0, 2, b"ab")).unwrap();
        // Duplicate SliceKey: ignored, existing slices stay.
        assert_eq!(
            receive_tag(&mut sessions, player, &start_tag(10, Some("other"), None)).unwrap(),
            TransmitEvent::Ignored
        );
        assert_eq!(sessions.session(player).unwrap().name, "a");
        assert_eq!(sessions.session(player).unwrap().slices[&0], b"ab".to_vec());
        // A different key replaces the player's session.
        assert_eq!(
            receive_tag(&mut sessions, player, &start_tag(11, Some("b"), None)).unwrap(),
            TransmitEvent::Started { slice_key: 11 }
        );
        let session = sessions.session(player).unwrap();
        assert_eq!(session.name, "b");
        assert!(session.slices.is_empty());
        // Data for the old key is rejected and leaves the new session alone.
        assert!(
            receive_tag(&mut sessions, player, &data_tag(10, 0, 2, b"zz")).is_err()
        );
        assert!(sessions.session(player).unwrap().slices.is_empty());
        // A second player has their own session; a SliceKey already active for
        // another player is a duplicate and ignored like Java's createBuffer.
        receive_tag(&mut sessions, 10, &start_tag(12, None, None)).unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(
            receive_tag(&mut sessions, 11, &start_tag(12, None, None)).unwrap(),
            TransmitEvent::Ignored
        );
        assert!(sessions.session(11).is_none());
        sessions.remove_player(player);
        assert!(sessions.session(player).is_none());
        assert!(sessions.session(10).is_some());
    }

    #[test]
    fn sessions_cancel_drops_matching_session_without_error() {
        let mut sessions = TransmitSessions::new();
        let player = 3;
        let cancel = |key| {
            Tag::compound([
                ("Task", Tag::string(TASK_CANCEL)),
                ("SliceKey", Tag::long(key)),
            ])
        };
        receive_tag(&mut sessions, player, &start_tag(20, None, None)).unwrap();
        // A cancel with another key leaves it; its own key drops it.
        assert_eq!(
            receive_tag(&mut sessions, player, &cancel(21)).unwrap(),
            TransmitEvent::Cancelled { slice_key: 21 }
        );
        assert!(sessions.session(player).is_some());
        assert_eq!(
            receive_tag(&mut sessions, player, &cancel(20)).unwrap(),
            TransmitEvent::Cancelled { slice_key: 20 }
        );
        assert!(sessions.session(player).is_none());
        // Cancelling with no session is still fine.
        assert_eq!(
            receive_tag(&mut sessions, player, &cancel(20)).unwrap(),
            TransmitEvent::Cancelled { slice_key: 20 }
        );
        // Data with no session is an error.
        assert!(receive_tag(&mut sessions, player, &data_tag(20, 0, 1, b"x")).is_err());
        // Invalid slice data leaves the session unchanged.
        receive_tag(&mut sessions, player, &start_tag(22, None, None)).unwrap();
        assert!(
            sessions
                .receive(
                    player,
                    FileTransmitPacket::Data {
                        slice_key: 22,
                        slice: -1,
                        size: 1,
                        data: vec![1],
                    },
                )
                .is_err()
        );
        assert!(sessions.session(player).unwrap().slices.is_empty());
        sessions.clear();
        assert!(sessions.is_empty());
    }
}
