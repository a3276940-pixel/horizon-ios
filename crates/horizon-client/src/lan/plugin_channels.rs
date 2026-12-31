//! Plugin-channel capabilities of the server and its players (Fabric's
//! `c:version` / `c:register` configuration handshake and vanilla's
//! `minecraft:register` / `minecraft:unregister` channel lists).
//!
//! The server's channels live here as process-global state (one server per
//! process, like Carpet's rules), written when the server mods start or stop.
//! A player's channels are kept by UUID, read and changed by the connection
//! (configuration) and by the play-state hub (when a guest sends
//! `minecraft:register` / `minecraft:unregister`).
//!
//! This module lives in the client library (`lan`): it only depends on the
//! protocol crate, never on gameplay.

use horizon_protocol::buf::{Reader, Writer};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};

static SERVER_CHANNELS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static CLIENT_CHANNELS: LazyLock<Mutex<HashMap<u128, Vec<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn server_lock() -> MutexGuard<'static, Vec<String>> {
    SERVER_CHANNELS.lock().unwrap_or_else(|e| e.into_inner())
}

fn client_lock() -> MutexGuard<'static, HashMap<u128, Vec<String>>> {
    CLIENT_CHANNELS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The channels duplicated, keeping the first occurrence of each in order.
fn dedup(channels: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(channels.len());
    for channel in channels {
        if !out.iter().any(|known| known == &channel) {
            out.push(channel);
        }
    }
    out
}

/// The channels the server accepts from clients and advertises. Duplicates
/// are dropped, keeping the first occurrence's place.
pub fn set_server_channels(channels: Vec<String>) {
    *server_lock() = dedup(channels);
}

/// The channels the server accepts and advertises, in order.
pub fn server_channels() -> Vec<String> {
    server_lock().clone()
}

/// Replaces a player's registered channels (deduplicated, in order).
pub fn set_client_channels(uuid: u128, channels: Vec<String>) {
    let channels = dedup(channels);
    let mut map = client_lock();
    if channels.is_empty() {
        map.remove(&uuid);
    } else {
        map.insert(uuid, channels);
    }
}

/// A player's registered channels, in order.
pub fn client_channels(uuid: u128) -> Vec<String> {
    client_lock().get(&uuid).cloned().unwrap_or_default()
}

/// Adds channels to a player's list, returning only the ones that were not
/// there before (in the order given).
pub fn add_client_channels(uuid: u128, channels: &[String]) -> Vec<String> {
    if channels.is_empty() {
        return Vec::new();
    }
    let mut map = client_lock();
    let entry = map.entry(uuid).or_default();
    let mut added = Vec::new();
    for channel in channels {
        if !entry.iter().any(|known| known == channel) {
            entry.push(channel.clone());
            added.push(channel.clone());
        }
    }
    added
}

/// Removes channels from a player's list; the entry goes away when empty.
pub fn remove_client_channels(uuid: u128, channels: &[String]) {
    if channels.is_empty() {
        return;
    }
    let mut map = client_lock();
    let mut empty = false;
    if let Some(list) = map.get_mut(&uuid) {
        list.retain(|channel| !channels.iter().any(|removed| removed == channel));
        empty = list.is_empty();
    }
    if empty {
        map.remove(&uuid);
    }
}

/// Forgets a player's channels (they left).
pub fn clear_client_channels(uuid: u128) {
    client_lock().remove(&uuid);
}

/// Whether a player registered `channel`.
pub fn client_has_channel(uuid: u128, channel: &str) -> bool {
    client_lock()
        .get(&uuid)
        .is_some_and(|channels| channels.iter().any(|known| known == channel))
}

/// Fabric's `c:version` payload: `writeIntArray([1])`, a VarInt count then one
/// big-endian `i32` version.
pub fn common_version_payload() -> Vec<u8> {
    let mut writer = Writer::new();
    writer.varint(1);
    writer.i32(1);
    writer.data
}

/// Fabric's `c:register` payload: the protocol version, the phase
/// (`"play"`/`"configuration"`), then the registered channel names.
pub fn common_register_payload(version: i32, phase: &str, channels: &[String]) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.varint(version);
    writer.string(phase);
    writer.varint(channels.len() as i32);
    for channel in channels {
        writer.string(channel);
    }
    writer.data
}

/// Reads a `c:version` payload into its list of protocol versions.
pub fn parse_common_version(data: &[u8]) -> Result<Vec<i32>, String> {
    let mut reader = Reader::new(data);
    let count = reader.varint().map_err(|e| e.to_string())?;
    let count = usize::try_from(count).map_err(|_| format!("negative version count {count}"))?;
    if count > reader.remaining() / 4 {
        return Err(format!(
            "version count {count} exceeds the {} remaining bytes",
            reader.remaining()
        ));
    }
    let mut versions = Vec::with_capacity(count);
    for _ in 0..count {
        versions.push(reader.i32().map_err(|e| e.to_string())?);
    }
    if reader.remaining() != 0 {
        return Err(format!("{} trailing bytes", reader.remaining()));
    }
    Ok(versions)
}

/// Reads a `c:register` payload: `(version, phase, channels)`.
pub fn parse_common_register(data: &[u8]) -> Result<(i32, String, Vec<String>), String> {
    let mut reader = Reader::new(data);
    let version = reader.varint().map_err(|e| e.to_string())?;
    let phase = reader.string(32767).map_err(|e| e.to_string())?;
    let count = reader.varint().map_err(|e| e.to_string())?;
    let count = usize::try_from(count).map_err(|_| format!("negative channel count {count}"))?;
    if count > reader.remaining() {
        return Err(format!(
            "channel count {count} exceeds the {} remaining bytes",
            reader.remaining()
        ));
    }
    let mut channels = Vec::with_capacity(count);
    for _ in 0..count {
        channels.push(reader.string(32767).map_err(|e| e.to_string())?);
    }
    if reader.remaining() != 0 {
        return Err(format!("{} trailing bytes", reader.remaining()));
    }
    Ok((version, phase, channels))
}

/// Vanilla's play-state `minecraft:register` payload: the channel names as
/// ASCII, NUL-separated.
pub fn play_register_payload(channels: &[String]) -> Vec<u8> {
    channels.join("\0").into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_channel_registry_adds_removes_and_clears() {
        let uuid = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10u128;
        clear_client_channels(uuid);
        assert!(client_channels(uuid).is_empty());
        assert!(!client_has_channel(uuid, "servux:structures"));

        set_client_channels(
            uuid,
            vec![
                "servux:structures".into(),
                "servux:hud_metadata".into(),
                "servux:structures".into(),
            ],
        );
        assert_eq!(
            client_channels(uuid),
            vec![
                "servux:structures".to_owned(),
                "servux:hud_metadata".to_owned()
            ]
        );
        assert!(client_has_channel(uuid, "servux:structures"));

        let added = add_client_channels(
            uuid,
            &[
                "servux:hud_metadata".into(),
                "servux:entity_data".into(),
                "servux:entity_data".into(),
                "servux:tweaks".into(),
            ],
        );
        assert_eq!(
            added,
            vec!["servux:entity_data".to_owned(), "servux:tweaks".to_owned()]
        );
        assert_eq!(
            client_channels(uuid),
            vec![
                "servux:structures".to_owned(),
                "servux:hud_metadata".to_owned(),
                "servux:entity_data".to_owned(),
                "servux:tweaks".to_owned(),
            ]
        );

        remove_client_channels(uuid, &["servux:structures".into(), "servux:tweaks".into()]);
        assert_eq!(
            client_channels(uuid),
            vec![
                "servux:hud_metadata".to_owned(),
                "servux:entity_data".to_owned()
            ]
        );
        assert!(!client_has_channel(uuid, "servux:structures"));

        clear_client_channels(uuid);
        assert!(client_channels(uuid).is_empty());
        // Adding after a clear starts a fresh list.
        assert_eq!(
            add_client_channels(uuid, &["servux:litematics".into()]),
            vec!["servux:litematics".to_owned()]
        );
        clear_client_channels(uuid);
    }

    #[test]
    fn server_channels_deduplicate_keep_order_and_restore() {
        let before = server_channels();
        set_server_channels(vec![
            "servux:structures".into(),
            "servux:hud_metadata".into(),
            "servux:structures".into(),
            "servux:entity_data".into(),
        ]);
        assert_eq!(
            server_channels(),
            vec![
                "servux:structures".to_owned(),
                "servux:hud_metadata".to_owned(),
                "servux:entity_data".to_owned(),
            ]
        );
        set_server_channels(Vec::new());
        assert!(server_channels().is_empty());
        set_server_channels(before);
    }

    #[test]
    fn common_version_payload_is_a_varint_count_and_big_endian_ints() {
        assert_eq!(common_version_payload(), [0x01, 0, 0, 0, 0x01]);
        assert_eq!(
            parse_common_version(&common_version_payload()).unwrap(),
            vec![1]
        );

        let mut writer = Writer::new();
        writer.varint(3);
        writer.i32(1);
        writer.i32(2);
        writer.i32(-3);
        let data = writer.data;
        assert_eq!(parse_common_version(&data).unwrap(), vec![1, 2, -3]);

        assert!(parse_common_version(&[]).is_err());
        assert!(parse_common_version(&[0x02, 0, 0, 0, 1]).is_err());
        assert!(parse_common_version(&[0x01, 0, 0, 0, 1, 9]).is_err());
    }

    #[test]
    fn common_register_payload_round_trips_with_and_without_channels() {
        let channels = vec![
            "servux:structures".to_owned(),
            "servux:hud_metadata".to_owned(),
        ];
        let payload = common_register_payload(1, "play", &channels);
        assert_eq!(
            parse_common_register(&payload).unwrap(),
            (1, "play".to_owned(), channels)
        );

        let empty = common_register_payload(2, "configuration", &[]);
        assert_eq!(
            parse_common_register(&empty).unwrap(),
            (2, "configuration".to_owned(), Vec::new())
        );
        assert!(parse_common_register(&[]).is_err());
        // Truncated channel list and trailing bytes are rejected.
        assert!(parse_common_register(&[1, 4, b'p', b'l', b'a', b'y', 2, 1]).is_err());
        let mut trailing = payload.clone();
        trailing.push(0);
        assert!(parse_common_register(&trailing).is_err());
    }

    #[test]
    fn play_register_payload_is_nul_separated_ascii() {
        let channels = vec!["servux:structures".to_owned(), "servux:tweaks".to_owned()];
        assert_eq!(
            play_register_payload(&channels),
            b"servux:structures\0servux:tweaks".to_vec()
        );
        assert!(play_register_payload(&[]).is_empty());
    }
}
