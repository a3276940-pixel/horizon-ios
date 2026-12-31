//! Carpet TIS Addition 1.71.1's `tiscm:network/v1` channel: the game glue.
//!
//! The packet codecs, handshake payloads, per-player supported-S2C sets and the
//! speed-test cadence live in `horizon_server_mods::tiscm`; this module gates the
//! channel on rule `tiscmNetworkProtocol`, sends the `hello`/`supported_c2s_packets`
//! replies, publishes an `mspt_metrics_sample` each server tick while
//! `syncServerMsptMetricsData` is on, and runs `/speedtest` (download, upload,
//! ping and abort) over the same channel.
//!
//! The MSPT samples use the dedicated server loop's measured `tick_server_method`,
//! `scheduled_tasks`, `idle` and `full_tick` wall times (recorded by
//! `game::dedicated`, one tick behind because the TISCM hook runs inside the
//! server tick): `tick_server_method` is the wall time around the server tick
//! method call, `scheduled_tasks` is the post-tick work up to the wait,
//! `idle` is the wait for the next tick, and `full_tick` is the whole loop
//! period including that wait. Paths that do not record these timings fall
//! back to the clock's rolling average (and the decomposition in
//! `MsptTimings::samples`).

use super::commands::{Line, answer};
use crate::game::Game;
use crate::game::lan::LanHost;
use horizon_client::lan::data::component_nbt;
use horizon_client::text::Text;
use horizon_protocol::packets::configuration::CustomPayload;
use horizon_protocol::packets::play::{self, Clientbound as C};
use horizon_server_mods::tiscm::{
    self, C2s, DownloadSender, DownloadStep, MsptTimings, S2c, TiscmClients,
};
use std::collections::HashMap;
use std::sync::{
    LazyLock, Mutex, MutexGuard,
    atomic::{AtomicI64, Ordering},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Per-player supported TISCM S2C packet sets, kept until logout.
static CLIENTS: LazyLock<Mutex<TiscmClients>> = LazyLock::new(|| Mutex::new(TiscmClients::new()));

fn lock() -> MutexGuard<'static, TiscmClients> {
    CLIENTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Active `/speedtest` sessions, keyed by the player's UUID. The state is taken
/// out of this lock before any packet or chat is sent, so a send never runs
/// under the lock (the hub's writers are separate and must not be nested under
/// a server-mod static).
static SPEED_TESTS: LazyLock<Mutex<HashMap<u128, SpeedTestSession>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock_speed_tests() -> MutexGuard<'static, HashMap<u128, SpeedTestSession>> {
    SPEED_TESTS.lock().unwrap_or_else(|e| e.into_inner())
}

fn take_speed_test(uuid: u128) -> Option<SpeedTestSession> {
    let mut tests = lock_speed_tests();
    tests.remove(&uuid)
}

fn put_speed_test(uuid: u128, session: SpeedTestSession) {
    let mut tests = lock_speed_tests();
    tests.insert(uuid, session);
}

/// Reserves `uuid`'s single speed-test slot; false when a test is already running.
fn reserve_speed_test(uuid: u128, session: SpeedTestSession) -> bool {
    let mut tests = lock_speed_tests();
    if tests.contains_key(&uuid) {
        return false;
    }
    tests.insert(uuid, session);
    true
}

/// The latest completed server loop timings (nanoseconds), recorded by the
/// dedicated server loop; -1 means "not recorded" (fall back to the clock).
static TICK_SERVER_METHOD_NANOS: AtomicI64 = AtomicI64::new(-1);
static SCHEDULED_TASKS_NANOS: AtomicI64 = AtomicI64::new(-1);
static IDLE_NANOS: AtomicI64 = AtomicI64::new(-1);
static FULL_TICK_NANOS: AtomicI64 = AtomicI64::new(-1);
static NEXT_MAGIC: AtomicI64 = AtomicI64::new(1);

fn clamp_nanos(nanos: u64) -> i64 {
    i64::try_from(nanos).unwrap_or(i64::MAX)
}

/// Records the wall time of the latest completed `tick_server` invocation, in
/// nanoseconds (dedicated server loop, excluding the wait for the next tick and
/// the console/control prelude). Read by [`tick`] on the next tick.
pub(in crate::game) fn record_tick_server_method(nanos: u64) {
    TICK_SERVER_METHOD_NANOS.store(clamp_nanos(nanos), Ordering::Relaxed);
}

/// Records the post-tick / scheduled work between the server tick method and
/// the wait for the next tick, in nanoseconds.
pub(in crate::game) fn record_scheduled_tasks(nanos: u64) {
    SCHEDULED_TASKS_NANOS.store(clamp_nanos(nanos), Ordering::Relaxed);
}

/// Records the wait for the next server tick, in nanoseconds.
pub(in crate::game) fn record_idle(nanos: u64) {
    IDLE_NANOS.store(clamp_nanos(nanos), Ordering::Relaxed);
}

/// Records the latest completed full server loop period, in nanoseconds,
/// including the wait for the next tick (vanilla's `logFullTickTime` period).
pub(in crate::game) fn record_full_tick(nanos: u64) {
    FULL_TICK_NANOS.store(clamp_nanos(nanos), Ordering::Relaxed);
}

fn timings() -> MsptTimings {
    let load = |slot: &AtomicI64| {
        let value = slot.load(Ordering::Relaxed);
        (value >= 0).then_some(value)
    };
    MsptTimings {
        tick_server_method: load(&TICK_SERVER_METHOD_NANOS),
        scheduled_tasks: load(&SCHEDULED_TASKS_NANOS),
        idle: load(&IDLE_NANOS),
        full_tick: load(&FULL_TICK_NANOS),
    }
}

fn clear_timings() {
    TICK_SERVER_METHOD_NANOS.store(-1, Ordering::Relaxed);
    SCHEDULED_TASKS_NANOS.store(-1, Ordering::Relaxed);
    IDLE_NANOS.store(-1, Ordering::Relaxed);
    FULL_TICK_NANOS.store(-1, Ordering::Relaxed);
}

fn clear_speed_tests() {
    lock_speed_tests().clear();
}

/// A world loaded: no client's supported set or active speed test carries over.
pub(super) fn init() {
    lock().clear();
    clear_speed_tests();
    clear_timings();
}

/// The world closed: back to the starting state.
pub(super) fn stop() {
    lock().clear();
    clear_speed_tests();
    clear_timings();
}

/// A player left: forget their advertised S2C packets (`onPlayerDisconnected`)
/// and drop any speed test they had running.
pub(super) fn player_left(uuid: u128) {
    lock().remove_player(uuid);
    lock_speed_tests().remove(&uuid);
}

fn send_custom(host: &mut LanHost, conn: u32, data: Vec<u8>) {
    host.hub.send_to(
        conn,
        &C::CustomPayload(CustomPayload {
            channel: tiscm::CHANNEL.to_owned(),
            data,
        }),
    );
}

fn send_chat(host: &mut LanHost, conn: u32, text: &str) {
    let content = component_nbt(&Text::literal(text.to_owned()).component());
    host.hub.send_to(
        conn,
        &C::SystemChat(play::SystemChat {
            content,
            overlay: false,
        }),
    );
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn next_magic() -> i64 {
    NEXT_MAGIC.fetch_add(1, Ordering::Relaxed)
}

/// Handles one `tiscm:network/v1` payload from the guest on `conn`.
pub(super) fn packet(_game: &mut Game, host: &mut LanHost, conn: u32, data: &[u8]) {
    let enabled = super::with_state(|s| {
        s.carpet
            .as_ref()
            .is_some_and(|c| c.tiscm_network_protocol())
    })
    .unwrap_or(false);
    if !enabled {
        return;
    }
    let Some((uuid, name)) = host.hub.guest(conn).map(|g| (g.uuid, g.name.clone())) else {
        return;
    };
    let (packet_id, tag) = match tiscm::decode_payload(data) {
        Ok(decoded) => decoded,
        Err(e) => {
            crate::game::dedicated::log(
                "WARN",
                &format!("TISCM: invalid payload from {name}: {e}"),
            );
            return;
        }
    };
    let Some(packet) = C2s::parse(&packet_id) else {
        return;
    };
    match packet {
        C2s::Hi => {
            let info = tiscm::parse_platform_info(&tag);
            crate::game::dedicated::log(
                "INFO",
                &format!(
                    "Player {name} connected with TISCM protocol support ({} @ {})",
                    info.platform_name, info.platform_version
                ),
            );
            for reply in tiscm::hello_replies() {
                send_custom(host, conn, reply);
            }
        }
        C2s::SupportedS2cPackets => {
            let result = {
                let mut clients = lock();
                clients.handle_supported_s2c(uuid, &tag)
            };
            if let Err(e) = result {
                crate::game::dedicated::log(
                    "WARN",
                    &format!("TISCM: invalid supported_s2c_packets from {name}: {e}"),
                );
            }
        }
        C2s::SpeedTestUploadPayload => {
            // Every upload payload counts as 16 KiB whatever its `buf` holds.
            handle_upload_payload(host, uuid, conn);
        }
        C2s::SpeedTestPing => {
            let ping = tiscm::parse_speed_test_ping(&tag);
            handle_speed_test_ping(host, uuid, conn, &name, &ping);
        }
    }
}

/// One server tick: sends the MSPT samples to their subscribers and advances
/// active `/speedtest` sessions.
pub(super) fn tick(game: &mut Game) {
    tick_mspt(game);
    tick_speed_tests(game);
}

/// One `mspt_metrics_sample` of each measured tick type to every player that
/// advertised `mspt_metrics_sample`.
///
/// As upstream, only `syncServerMsptMetricsData` is checked here: a client's
/// cached supported set stays until logout even if `tiscmNetworkProtocol` is
/// turned off after it advertised its packets.
fn tick_mspt(game: &mut Game) {
    let sync = super::with_state(|s| {
        s.carpet
            .as_ref()
            .is_some_and(|c| c.sync_server_mspt_metrics_data())
    })
    .unwrap_or(false);
    if !sync {
        return;
    }
    let subscribers = {
        let clients = lock();
        clients.subscribers_mspt()
    };
    if subscribers.is_empty() {
        return;
    }
    let fallback = i64::try_from(game.clock.average_nanos()).unwrap_or(i64::MAX);
    let payloads: Vec<Vec<u8>> = timings()
        .samples(fallback)
        .into_iter()
        .map(|(kind, nanos)| {
            tiscm::encode_payload(
                tiscm::S2C_MSPT_METRICS_SAMPLE,
                &tiscm::mspt_metrics_sample_nbt(nanos, kind),
            )
        })
        .collect();
    let Some(host) = game.lan.as_mut() else {
        return;
    };
    for uuid in subscribers {
        let Some(conn) = host
            .hub
            .guests
            .iter()
            .find(|g| g.uuid == uuid && g.placed)
            .map(|g| g.conn)
        else {
            continue;
        };
        for payload in &payloads {
            send_custom(host, conn, payload.clone());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// `/speedtest`
// ---------------------------------------------------------------------------------------------

/// Payload packets sent per server tick after the initial burst (16 per tick
/// keeps the test off the blocking path while still measuring a real rate).
const DOWNLOAD_PACKETS_PER_TICK: u32 = 16;
/// The longest a `/speedtest ping` interval may be, in seconds.
const MAX_PING_INTERVAL_SECS: u32 = 10;
const SPEED_TEST_PLAYER_ONLY_TEXT: &str = "This command can only be run by a player";
const SPEED_TEST_USAGE: &str =
    "Usage: /speedtest <download [size]|upload [size]|ping [count] [interval]|abort|help>";

fn speedtest_help_lines() -> Vec<String> {
    vec![
        SPEED_TEST_USAGE.to_owned(),
        "  download [size]   download a test payload from the server (size in MiB)".to_owned(),
        "  upload [size]     upload a test payload to the server (size in MiB)".to_owned(),
        "  ping [count] [interval]  ping the client (default 3 times, every 1 s)".to_owned(),
        "  abort             stop the running speed test".to_owned(),
        "  help              show this help".to_owned(),
    ]
}

/// The parsed `/speedtest` arguments (`args` is the text after `speedtest`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum SpeedTestCommand {
    Help,
    Download {
        size_mb: Option<i32>,
    },
    Upload {
        size_mb: Option<i32>,
    },
    Ping {
        count: Option<u32>,
        interval: Option<u32>,
    },
    Abort,
}

fn parse_speed_test_command(args: &str) -> Result<SpeedTestCommand, String> {
    let words: Vec<&str> = args.split_whitespace().collect();
    let Some(&word) = words.first() else {
        return Ok(SpeedTestCommand::Help);
    };
    let parse_size = |word: &str| -> Result<i32, String> {
        match word.parse::<i32>() {
            Ok(size) if size >= 1 => Ok(size),
            _ => Err(format!("Invalid test size: {word}")),
        }
    };
    match word {
        "help" | "?" if words.len() == 1 => Ok(SpeedTestCommand::Help),
        "download" | "upload" => {
            let size_mb = match words.len() {
                1 => None,
                2 => Some(parse_size(words[1])?),
                _ => return Err(SPEED_TEST_USAGE.to_owned()),
            };
            Ok(if word == "download" {
                SpeedTestCommand::Download { size_mb }
            } else {
                SpeedTestCommand::Upload { size_mb }
            })
        }
        "ping" => {
            if words.len() > 3 {
                return Err(SPEED_TEST_USAGE.to_owned());
            }
            let count = match words.get(1) {
                Some(word) => match word.parse::<u32>() {
                    Ok(count) if count >= 1 => Some(count),
                    _ => return Err(format!("Invalid ping count: {word}")),
                },
                None => None,
            };
            let interval = match words.get(2) {
                Some(word) => match word.parse::<u32>() {
                    Ok(seconds) if seconds <= MAX_PING_INTERVAL_SECS => Some(seconds),
                    _ => {
                        return Err(format!(
                            "Ping interval must be between 0 and {MAX_PING_INTERVAL_SECS} seconds"
                        ));
                    }
                },
                None => None,
            };
            Ok(SpeedTestCommand::Ping { count, interval })
        }
        "abort" if words.len() == 1 => Ok(SpeedTestCommand::Abort),
        _ => Err(SPEED_TEST_USAGE.to_owned()),
    }
}

/// The rule values `/speedtest` needs: whether `commandSpeedTest` allows this
/// permission level, whether the TISCM protocol is on, and the maximum size.
fn rule_gate(permission: u8) -> (bool, bool, i32) {
    super::with_state(|s| match s.carpet.as_ref() {
        Some(carpet) => (
            carpet.command_rule_allows("commandSpeedTest", permission),
            carpet.tiscm_network_protocol(),
            carpet.speed_test_command_max_test_size(),
        ),
        None => (false, false, 10),
    })
    .unwrap_or((false, false, 10))
}

fn client_supports(uuid: u128, packet: S2c) -> bool {
    lock().supports(uuid, packet)
}

struct PendingPing {
    magic: i64,
}

struct DownloadSession {
    size_mb: i32,
    packet_count: u32,
    sender: DownloadSender,
    pending_ping: Option<PendingPing>,
    started: Instant,
    last_progress: Instant,
}

struct UploadSession {
    size_mb: i32,
    packet_count: u32,
    processed: u32,
    started: Instant,
    last_progress: Instant,
}

struct PingSession {
    count: u32,
    interval_secs: u32,
    sent_rounds: u32,
    completed: u32,
    pending_magic: Option<i64>,
    pending_timestamp_ms: i64,
    total_ms: u64,
    next_at: Instant,
}

enum SpeedTestKind {
    Download(DownloadSession),
    Upload(UploadSession),
    Ping(PingSession),
}

struct SpeedTestSession {
    conn: u32,
    kind: SpeedTestKind,
}

fn send_download_ping(host: &mut LanHost, conn: u32, dl: &mut DownloadSession) {
    let magic = next_magic();
    let timestamp = now_millis();
    dl.pending_ping = Some(PendingPing { magic });
    let packet = tiscm::encode_payload(
        tiscm::S2C_SPEED_TEST_PING,
        &tiscm::speed_test_ping_nbt(tiscm::SPEED_TEST_PING_TYPE, magic, timestamp),
    );
    send_custom(host, conn, packet);
}

fn send_transfer_done(host: &mut LanHost, conn: u32, size_mb: i32, started: Instant) {
    let cost = started.elapsed().as_secs_f64();
    let size_mib = f64::from(size_mb);
    let speed = if cost > 0.0 { size_mib / cost } else { 0.0 };
    send_chat(
        host,
        conn,
        &tiscm::speed_test_done_text(size_mb, cost, speed),
    );
}

fn maybe_progress(
    host: &mut LanHost,
    conn: u32,
    processed_bytes: u64,
    total_bytes: u64,
    started: Instant,
    last_progress: &mut Instant,
) {
    if last_progress.elapsed() < Duration::from_secs(1) {
        return;
    }
    *last_progress = Instant::now();
    let elapsed = started.elapsed().as_secs_f64();
    let speed = if elapsed > 0.0 {
        processed_bytes as f64 / (1024.0 * 1024.0) / elapsed
    } else {
        0.0
    };
    send_chat(
        host,
        conn,
        &tiscm::speed_test_progress_text(processed_bytes, total_bytes, speed),
    );
}

/// Sends the download's initial burst (up to 3 payloads) and, if the final
/// payload is already among them, its ping. Returns whether the session stays.
fn start_download(host: &mut LanHost, conn: u32, dl: &mut DownloadSession) -> bool {
    let burst = dl.sender.burst_remaining();
    let payload = tiscm::encode_payload(
        tiscm::S2C_SPEED_TEST_DOWNLOAD_PAYLOAD,
        &tiscm::speed_test_payload_nbt(),
    );
    let total_bytes = u64::from(dl.packet_count) * tiscm::SPEED_TEST_PACKET_BYTES;
    for _ in 0..burst {
        match dl.sender.next_step() {
            DownloadStep::Payload => {
                send_custom(host, conn, payload.clone());
                let processed = u64::from(dl.sender.sent()) * tiscm::SPEED_TEST_PACKET_BYTES;
                maybe_progress(
                    host,
                    conn,
                    processed,
                    total_bytes,
                    dl.started,
                    &mut dl.last_progress,
                );
            }
            DownloadStep::Ping => {
                send_download_ping(host, conn, dl);
                return true;
            }
            DownloadStep::Wait => return true,
            DownloadStep::Done => return false,
        }
    }
    // A test of 3 or fewer packets (never from `/speedtest`, whose minimum is
    // 1 MiB = 64 packets) has its final ping due right after the burst.
    if dl.sender.ping_due() && matches!(dl.sender.next_step(), DownloadStep::Ping) {
        send_download_ping(host, conn, dl);
    }
    !dl.sender.is_done()
}

/// Sends up to [`DOWNLOAD_PACKETS_PER_TICK`] payloads, or the due ping; returns
/// whether the session stays.
fn service_download(host: &mut LanHost, conn: u32, dl: &mut DownloadSession) -> bool {
    if dl.pending_ping.is_some() {
        return true;
    }
    if dl.sender.is_done() {
        send_transfer_done(host, conn, dl.size_mb, dl.started);
        return false;
    }
    let payload = tiscm::encode_payload(
        tiscm::S2C_SPEED_TEST_DOWNLOAD_PAYLOAD,
        &tiscm::speed_test_payload_nbt(),
    );
    let total_bytes = u64::from(dl.packet_count) * tiscm::SPEED_TEST_PACKET_BYTES;
    let mut sent_this_tick = 0u32;
    loop {
        match dl.sender.next_step() {
            DownloadStep::Payload => {
                send_custom(host, conn, payload.clone());
                sent_this_tick += 1;
                let processed = u64::from(dl.sender.sent()) * tiscm::SPEED_TEST_PACKET_BYTES;
                maybe_progress(
                    host,
                    conn,
                    processed,
                    total_bytes,
                    dl.started,
                    &mut dl.last_progress,
                );
                let sent = dl.sender.sent();
                let boundary = sent.is_multiple_of(tiscm::SPEED_TEST_PING_INTERVAL_PACKETS)
                    || sent == dl.packet_count;
                if sent_this_tick >= DOWNLOAD_PACKETS_PER_TICK && !boundary {
                    break;
                }
            }
            DownloadStep::Ping => {
                send_download_ping(host, conn, dl);
                break;
            }
            DownloadStep::Wait => break,
            DownloadStep::Done => {
                send_transfer_done(host, conn, dl.size_mb, dl.started);
                return false;
            }
        }
    }
    true
}

fn send_ping_round(host: &mut LanHost, conn: u32, ps: &mut PingSession) -> bool {
    if ps.pending_magic.is_some() || ps.sent_rounds >= ps.count {
        return false;
    }
    ps.sent_rounds += 1;
    let magic = next_magic();
    let timestamp = now_millis();
    ps.pending_magic = Some(magic);
    ps.pending_timestamp_ms = timestamp;
    let packet = tiscm::encode_payload(
        tiscm::S2C_SPEED_TEST_PING,
        &tiscm::speed_test_ping_nbt(tiscm::SPEED_TEST_PING_TYPE, magic, timestamp),
    );
    send_custom(host, conn, packet);
    true
}

fn start_session(host: &mut LanHost, conn: u32, session: &mut SpeedTestSession) -> bool {
    match &mut session.kind {
        SpeedTestKind::Download(dl) => start_download(host, conn, dl),
        SpeedTestKind::Upload(upload) => {
            let packet = tiscm::encode_payload(
                tiscm::S2C_SPEED_TEST_UPLOAD_REQUEST,
                &tiscm::speed_test_upload_request_nbt(upload.size_mb),
            );
            send_custom(host, conn, packet);
            true
        }
        SpeedTestKind::Ping(ps) => {
            send_ping_round(host, conn, ps);
            true
        }
    }
}

fn start_reserved(game: &mut Game, uuid: u128) {
    let Some(mut session) = take_speed_test(uuid) else {
        return;
    };
    let conn = session.conn;
    if let Some(host) = game.lan.as_mut()
        && start_session(host, conn, &mut session)
    {
        put_speed_test(uuid, session);
    }
}

fn handle_speed_test_ping(
    host: &mut LanHost,
    uuid: u128,
    conn: u32,
    name: &str,
    ping: &tiscm::SpeedTestPing,
) {
    match ping.kind.as_str() {
        tiscm::SPEED_TEST_PING_TYPE => {
            // A client's ping: echo its magic and timestamp back as a pong.
            let reply = tiscm::encode_payload(
                tiscm::S2C_SPEED_TEST_PING,
                &tiscm::speed_test_pong_nbt(ping.magic, ping.timestamp),
            );
            send_custom(host, conn, reply);
        }
        tiscm::SPEED_TEST_PONG_TYPE => {
            let Some(mut session) = take_speed_test(uuid) else {
                return;
            };
            let keep = handle_pong_session(host, conn, &mut session, ping);
            if keep {
                put_speed_test(uuid, session);
            }
        }
        other => {
            crate::game::dedicated::log(
                "WARN",
                &format!("TISCM: unknown speed test ping type '{other}' from {name}"),
            );
        }
    }
}

fn handle_pong_session(
    host: &mut LanHost,
    conn: u32,
    session: &mut SpeedTestSession,
    ping: &tiscm::SpeedTestPing,
) -> bool {
    match &mut session.kind {
        SpeedTestKind::Download(dl) => {
            let Some(pending) = dl.pending_ping.as_ref() else {
                return true;
            };
            if pending.magic != ping.magic {
                return true;
            }
            dl.pending_ping = None;
            dl.sender.on_pong();
            if dl.sender.is_done() {
                send_transfer_done(host, conn, dl.size_mb, dl.started);
                return false;
            }
            service_download(host, conn, dl)
        }
        SpeedTestKind::Ping(ps) => {
            if ps.pending_magic != Some(ping.magic) {
                return true;
            }
            let now = now_millis();
            let sent_at = if ping.timestamp != 0 {
                ping.timestamp
            } else {
                ps.pending_timestamp_ms
            };
            let millis = now.saturating_sub(sent_at).max(0) as u64;
            ps.total_ms = ps.total_ms.saturating_add(millis);
            ps.completed = ps.completed.saturating_add(1);
            ps.pending_magic = None;
            send_chat(
                host,
                conn,
                &tiscm::speed_test_ping_text(ps.completed, millis),
            );
            if ps.completed >= ps.count {
                let average = ps.total_ms as f64 / f64::from(ps.count.max(1));
                send_chat(
                    host,
                    conn,
                    &tiscm::speed_test_ping_done_text(ps.count, average),
                );
                return false;
            }
            let wait = Duration::from_secs(u64::from(ps.interval_secs))
                .saturating_sub(Duration::from_millis(millis));
            ps.next_at = Instant::now() + wait;
            if wait.is_zero() {
                // No wait left (interval 0, or a ping slower than the interval):
                // the next round starts now.
                send_ping_round(host, conn, ps);
            }
            true
        }
        SpeedTestKind::Upload(_) => true,
    }
}

fn handle_upload_payload(host: &mut LanHost, uuid: u128, conn: u32) {
    let Some(mut session) = take_speed_test(uuid) else {
        return;
    };
    let keep = match &mut session.kind {
        SpeedTestKind::Upload(upload) => update_upload(host, conn, upload),
        _ => true,
    };
    if keep {
        put_speed_test(uuid, session);
    }
}

fn update_upload(host: &mut LanHost, conn: u32, upload: &mut UploadSession) -> bool {
    upload.processed = upload.processed.saturating_add(1).min(upload.packet_count);
    let processed_bytes = u64::from(upload.processed) * tiscm::SPEED_TEST_PACKET_BYTES;
    let total_bytes = u64::from(upload.packet_count) * tiscm::SPEED_TEST_PACKET_BYTES;
    if upload.processed >= upload.packet_count {
        send_transfer_done(host, conn, upload.size_mb, upload.started);
        return false;
    }
    maybe_progress(
        host,
        conn,
        processed_bytes,
        total_bytes,
        upload.started,
        &mut upload.last_progress,
    );
    true
}

fn tick_speed_tests(game: &mut Game) {
    let uuids: Vec<u128> = {
        let tests = lock_speed_tests();
        if tests.is_empty() {
            return;
        }
        let mut uuids: Vec<u128> = tests.keys().copied().collect();
        uuids.sort_unstable();
        uuids
    };
    let Some(host) = game.lan.as_mut() else {
        return;
    };
    for uuid in uuids {
        let Some(mut session) = take_speed_test(uuid) else {
            continue;
        };
        let conn = session.conn;
        let online = host
            .hub
            .guests
            .iter()
            .any(|g| g.conn == conn && g.uuid == uuid && g.placed);
        if !online {
            continue;
        }
        let keep = match &mut session.kind {
            SpeedTestKind::Download(dl) => service_download(host, conn, dl),
            SpeedTestKind::Upload(_) => true,
            SpeedTestKind::Ping(ps) => {
                if ps.pending_magic.is_none()
                    && ps.sent_rounds < ps.count
                    && Instant::now() >= ps.next_at
                {
                    send_ping_round(host, conn, ps);
                }
                true
            }
        };
        if keep {
            put_speed_test(uuid, session);
        }
    }
}

#[derive(Clone, Copy)]
enum Transfer {
    Download,
    Upload,
}

fn start_transfer(
    game: &mut Game,
    conn: u32,
    uuid: u128,
    transfer: Transfer,
    size_mb: Option<i32>,
    max_size: i32,
) -> Vec<Line> {
    let size = match size_mb {
        None => 10.min(max_size).max(1),
        Some(size) if size > max_size => {
            return vec![Line::Failure(Text::literal(
                tiscm::speed_test_size_too_large_text(size, max_size),
            ))];
        }
        Some(size) => size,
    };
    let support = match transfer {
        Transfer::Download => S2c::SpeedTestDownloadPayload,
        Transfer::Upload => S2c::SpeedTestUploadRequest,
    };
    if !client_supports(uuid, support) {
        return vec![Line::Failure(Text::literal(
            tiscm::SPEED_TEST_UNSUPPORTED_CLIENT_TEXT,
        ))];
    }
    let Some(packet_count) = tiscm::speed_test_packet_count(size) else {
        return vec![Line::Failure(Text::literal(
            tiscm::speed_test_size_too_large_text(size, max_size),
        ))];
    };
    let started = Instant::now();
    let kind = match transfer {
        Transfer::Download => SpeedTestKind::Download(DownloadSession {
            size_mb: size,
            packet_count,
            sender: DownloadSender::new(packet_count),
            pending_ping: None,
            started,
            last_progress: started,
        }),
        Transfer::Upload => SpeedTestKind::Upload(UploadSession {
            size_mb: size,
            packet_count,
            processed: 0,
            started,
            last_progress: started,
        }),
    };
    if !reserve_speed_test(uuid, SpeedTestSession { conn, kind }) {
        return vec![Line::Failure(Text::literal(tiscm::SPEED_TEST_ONGOING_TEXT))];
    }
    start_reserved(game, uuid);
    vec![Line::Success(Text::literal(tiscm::speed_test_start_text(
        size,
    )))]
}

fn start_ping_test(
    game: &mut Game,
    conn: u32,
    uuid: u128,
    count: Option<u32>,
    interval: Option<u32>,
) -> Vec<Line> {
    if !client_supports(uuid, S2c::SpeedTestPing) {
        return vec![Line::Failure(Text::literal(
            tiscm::SPEED_TEST_UNSUPPORTED_CLIENT_TEXT,
        ))];
    }
    let ping = PingSession {
        count: count.unwrap_or(3),
        interval_secs: interval.unwrap_or(1),
        sent_rounds: 0,
        completed: 0,
        pending_magic: None,
        pending_timestamp_ms: 0,
        total_ms: 0,
        next_at: Instant::now(),
    };
    if !reserve_speed_test(
        uuid,
        SpeedTestSession {
            conn,
            kind: SpeedTestKind::Ping(ping),
        },
    ) {
        return vec![Line::Failure(Text::literal(tiscm::SPEED_TEST_ONGOING_TEXT))];
    }
    start_reserved(game, uuid);
    Vec::new()
}

fn abort_speed_test(game: &mut Game, conn: u32, uuid: u128) -> Vec<Line> {
    let Some(session) = take_speed_test(uuid) else {
        return vec![Line::Quiet(Text::literal("No ongoing speed test"))];
    };
    // Upstream sends an abort packet only to a client uploading; download and
    // ping tests just stop being driven.
    if matches!(&session.kind, SpeedTestKind::Upload(_))
        && let Some(host) = game.lan.as_mut()
    {
        let packet =
            tiscm::encode_payload(tiscm::S2C_SPEED_TEST_ABORT, &tiscm::speed_test_abort_nbt());
        send_custom(host, conn, packet);
    }
    vec![Line::Quiet(Text::literal("Test aborted"))]
}

/// `/speedtest <args>` for a source of `permission` (`args`: the text after
/// `speedtest`, empty or starting with a space). Returns whether the command
/// was handled; every reply goes through `answer` (the command feedback).
pub(super) fn run_speedtest(game: &mut Game, args: &str, permission: u8) -> bool {
    let (allowed, protocol, max_size) = rule_gate(permission);
    if !allowed {
        answer(game, vec![Line::Unknown]);
        return true;
    }
    let command = match parse_speed_test_command(args) {
        Ok(command) => command,
        Err(message) => {
            answer(game, vec![Line::Failure(Text::literal(message))]);
            return true;
        }
    };
    if command == SpeedTestCommand::Help {
        let lines: Vec<Line> = speedtest_help_lines()
            .into_iter()
            .map(|line| Line::Quiet(Text::literal(line)))
            .collect();
        answer(game, lines);
        return true;
    }
    let (Some(conn), Some(uuid)) = (game.lan_acting, game.lan_acting_uuid) else {
        answer(
            game,
            vec![Line::Failure(Text::literal(SPEED_TEST_PLAYER_ONLY_TEXT))],
        );
        return true;
    };
    if game.lan.is_none() {
        answer(
            game,
            vec![Line::Failure(Text::literal("The server is not running"))],
        );
        return true;
    }
    if command == SpeedTestCommand::Abort {
        let lines = abort_speed_test(game, conn, uuid);
        answer(game, lines);
        return true;
    }
    if !protocol {
        answer(
            game,
            vec![Line::Failure(Text::literal(
                tiscm::SPEED_TEST_PROTOCOL_DISABLED_TEXT,
            ))],
        );
        return true;
    }
    let lines = match command {
        SpeedTestCommand::Download { size_mb } => {
            start_transfer(game, conn, uuid, Transfer::Download, size_mb, max_size)
        }
        SpeedTestCommand::Upload { size_mb } => {
            start_transfer(game, conn, uuid, Transfer::Upload, size_mb, max_size)
        }
        SpeedTestCommand::Ping { count, interval } => {
            start_ping_test(game, conn, uuid, count, interval)
        }
        SpeedTestCommand::Abort | SpeedTestCommand::Help => Vec::new(),
    };
    answer(game, lines);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speedtest_command_parses_subcommands_and_defaults() {
        assert_eq!(parse_speed_test_command(""), Ok(SpeedTestCommand::Help));
        assert_eq!(parse_speed_test_command("  "), Ok(SpeedTestCommand::Help));
        assert_eq!(
            parse_speed_test_command(" help"),
            Ok(SpeedTestCommand::Help)
        );
        assert_eq!(parse_speed_test_command(" ?"), Ok(SpeedTestCommand::Help));
        assert_eq!(
            parse_speed_test_command(" download"),
            Ok(SpeedTestCommand::Download { size_mb: None })
        );
        assert_eq!(
            parse_speed_test_command(" download 10"),
            Ok(SpeedTestCommand::Download { size_mb: Some(10) })
        );
        assert_eq!(
            parse_speed_test_command(" upload 1024"),
            Ok(SpeedTestCommand::Upload {
                size_mb: Some(1024)
            })
        );
        assert_eq!(
            parse_speed_test_command(" upload"),
            Ok(SpeedTestCommand::Upload { size_mb: None })
        );
        assert_eq!(
            parse_speed_test_command(" ping"),
            Ok(SpeedTestCommand::Ping {
                count: None,
                interval: None
            })
        );
        assert_eq!(
            parse_speed_test_command(" ping 5"),
            Ok(SpeedTestCommand::Ping {
                count: Some(5),
                interval: None
            })
        );
        assert_eq!(
            parse_speed_test_command(" ping 5 0"),
            Ok(SpeedTestCommand::Ping {
                count: Some(5),
                interval: Some(0)
            })
        );
        assert_eq!(
            parse_speed_test_command(" ping 2 10"),
            Ok(SpeedTestCommand::Ping {
                count: Some(2),
                interval: Some(10)
            })
        );
        assert_eq!(
            parse_speed_test_command(" abort"),
            Ok(SpeedTestCommand::Abort)
        );
    }

    #[test]
    fn speedtest_command_rejects_bad_arguments_and_sizes() {
        assert!(parse_speed_test_command(" download 0").is_err());
        assert!(parse_speed_test_command(" download -1").is_err());
        assert!(parse_speed_test_command(" download abc").is_err());
        assert!(parse_speed_test_command(" upload 1.5").is_err());
        assert!(parse_speed_test_command(" download 1 2").is_err());
        assert!(parse_speed_test_command(" ping 0").is_err());
        assert!(parse_speed_test_command(" ping abc").is_err());
        assert!(parse_speed_test_command(" ping 3 11").is_err());
        assert!(parse_speed_test_command(" ping 3 -1").is_err());
        assert!(parse_speed_test_command(" ping 3 1 2").is_err());
        assert!(parse_speed_test_command(" abort extra").is_err());
        assert!(parse_speed_test_command(" help extra").is_err());
        assert!(parse_speed_test_command(" nope").is_err());
        assert!(parse_speed_test_command(" DOWNLOAD").is_err());
    }

    #[test]
    fn speedtest_support_checks_use_the_required_s2c_packets() {
        // The glue's required ids are the protocol enum's speed-test packets;
        // abort needs no advertisement (upstream sends it without a check).
        assert!(!S2c::SpeedTestDownloadPayload.is_handshake());
        assert!(!S2c::SpeedTestUploadRequest.is_handshake());
        assert!(!S2c::SpeedTestPing.is_handshake());
        assert_eq!(
            tiscm::S2C_SPEED_TEST_DOWNLOAD_PAYLOAD,
            S2c::SpeedTestDownloadPayload.as_str()
        );
        assert_eq!(
            tiscm::S2C_SPEED_TEST_UPLOAD_REQUEST,
            S2c::SpeedTestUploadRequest.as_str()
        );
        assert_eq!(tiscm::S2C_SPEED_TEST_PING, S2c::SpeedTestPing.as_str());
    }

    #[test]
    fn timings_use_recorded_samples_in_wire_order() {
        clear_timings();
        record_tick_server_method(4_000_000);
        record_scheduled_tasks(500_000);
        record_idle(45_500_000);
        record_full_tick(50_000_000);
        let recorded = timings();
        assert_eq!(recorded.tick_server_method, Some(4_000_000));
        assert_eq!(recorded.scheduled_tasks, Some(500_000));
        assert_eq!(recorded.idle, Some(45_500_000));
        assert_eq!(recorded.full_tick, Some(50_000_000));
        assert_eq!(
            recorded.samples(9),
            [
                (tiscm::MsptKind::TickServerMethod, 4_000_000),
                (tiscm::MsptKind::ScheduledTasks, 500_000),
                (tiscm::MsptKind::Idle, 45_500_000),
                (tiscm::MsptKind::FullTick, 50_000_000),
            ]
        );
        clear_timings();
        assert_eq!(timings(), MsptTimings::default());
    }
}
