//! In-engine RCON and GS4 query listeners for a bare dedicated server
//! (`horizon-client --dedicated`). `horizon-server` serves both itself and sets
//! `HORIZON_SUPERVISOR=1` when it launches the game, so the game leaves them off then.
//! The protocols live in `horizon_server_mods::{rcon, query}`; this file binds the
//! sockets `server.properties` asks for and passes their requests to the server thread.
use super::super::dedicated::log;
use horizon_client::server::properties::ServerProperties;
use horizon_server_mods::{
    query::{self, Info},
    rcon::{self, Limits},
};
use std::{
    net::{TcpListener, UdpSocket},
    sync::{
        Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};

/// How long an RCON command or a query waits for the server thread to answer.
const REPLY_WAIT: Duration = Duration::from_secs(30);
/// The query asks the server thread who is online at most this often.
const INFO_CACHE: Duration = Duration::from_secs(1);

/// An RCON command waiting for the server thread to run it.
pub(in crate::game) struct RconRequest {
    pub line: String,
    reply: SyncSender<Result<String, String>>,
}

impl RconRequest {
    pub fn answer(self, output: Vec<String>) {
        let _ = self.reply.send(Ok(output.concat()));
    }
}

/// A query waiting for the server thread to say who is online.
pub(in crate::game) struct QueryRequest {
    reply: SyncSender<(Vec<String>, i32)>,
}

impl QueryRequest {
    pub fn answer(self, players: Vec<String>, max_players: i32) {
        let _ = self.reply.send((players, max_players));
    }
}

/// The receiving ends of the listeners this process opened.
#[derive(Default)]
struct Net {
    rcon_rx: Option<Receiver<RconRequest>>,
    query_rx: Option<Receiver<QueryRequest>>,
}

static NET: Mutex<Option<Net>> = Mutex::new(None);

/// The next RCON command a client sent, if one waits.
pub(in crate::game) fn next_rcon_request() -> Option<RconRequest> {
    let mut guard = NET.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut()?.rcon_rx.as_mut()?.try_recv().ok()
}

/// The next query a client sent, if one waits.
pub(in crate::game) fn next_query_request() -> Option<QueryRequest> {
    let mut guard = NET.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut()?.query_rx.as_mut()?.try_recv().ok()
}

/// Opens the RCON and query listeners `props` asks for. Nothing opens under the
/// `horizon-server` supervisor, which serves both itself.
pub(in crate::game) fn start_network(props: &ServerProperties) {
    if std::env::var_os("HORIZON_SUPERVISOR").is_some() {
        return;
    }
    let mut net = Net::default();
    if props.enable_rcon {
        net.rcon_rx = start_rcon(props);
    }
    if props.enable_query {
        net.query_rx = start_query(props);
    }
    if net.rcon_rx.is_some() || net.query_rx.is_some() {
        *NET.lock().unwrap_or_else(|e| e.into_inner()) = Some(net);
    }
}

/// The world closes: the listeners' requests are no longer answered.
pub(in crate::game) fn stop_network() {
    *NET.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The address to bind: `server-ip`, or every interface when unset.
fn host(props: &ServerProperties) -> &str {
    if props.server_ip.is_empty() {
        "0.0.0.0"
    } else {
        props.server_ip.as_str()
    }
}

/// Starts the RCON listener when `server.properties` turns it on. As in vanilla, what keeps it
/// off is a warning in the log, not a server that doesn't start.
fn start_rcon(props: &ServerProperties) -> Option<Receiver<RconRequest>> {
    let Some(port) = u16::try_from(props.rcon_port).ok().filter(|p| *p > 0) else {
        log(
            "WARN",
            &format!(
                "Invalid rcon port {} found in server.properties, rcon disabled!",
                props.rcon_port
            ),
        );
        return None;
    };
    if props.rcon_password.is_empty() {
        log(
            "WARN",
            "No rcon password set in server.properties, rcon disabled!",
        );
        return None;
    }
    let host = host(props);
    let listener = match TcpListener::bind((host, port)) {
        Ok(listener) => listener,
        Err(e) => {
            log(
                "WARN",
                &format!("Unable to initialise RCON on {host}:{port}: {e}"),
            );
            return None;
        }
    };
    let (tx, rx) = mpsc::channel::<RconRequest>();
    // `rcon::serve` takes an `Fn + Send + Sync` runner, and `Sender` isn't `Sync`.
    let tx = Mutex::new(tx);
    let run = move |line: &str| -> Result<String, String> {
        let line = line.trim_start_matches('/');
        if line.contains(['\n', '\r']) {
            return Err("a command is one line".into());
        }
        if line.trim().is_empty() {
            return Ok(String::new());
        }
        let (reply, answer) = mpsc::sync_channel(1);
        let request = RconRequest {
            line: line.to_owned(),
            reply,
        };
        tx.lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(request)
            .map_err(|_| "the server isn't running right now".to_owned())?;
        answer
            .recv_timeout(REPLY_WAIT)
            .map_err(|_| "the game didn't answer".to_owned())?
    };
    if let Err(e) = rcon::serve(
        listener,
        props.rcon_password.clone(),
        Limits::default(),
        run,
        |why| log("WARN", why),
    ) {
        log("WARN", &format!("RCON: {e}"));
        return None;
    }
    log("INFO", &format!("RCON running on {host}:{port}"));
    Some(rx)
}

/// The fields of `query::Info` that stay the same for the server's lifetime.
struct QueryBase {
    motd: String,
    world: String,
    version: String,
    port: u16,
    host_ip: String,
}

/// Starts the query listener when `server.properties` turns it on.
fn start_query(props: &ServerProperties) -> Option<Receiver<QueryRequest>> {
    let Some(port) = u16::try_from(props.query_port).ok().filter(|p| *p > 0) else {
        log(
            "WARN",
            &format!(
                "Invalid query port {} found in server.properties (queries disabled)",
                props.query_port
            ),
        );
        return None;
    };
    let host = host(props);
    let socket = match UdpSocket::bind((host, port)) {
        Ok(socket) => socket,
        Err(e) => {
            log(
                "WARN",
                &format!("Unable to initialise query system on {host}:{port}: {e}"),
            );
            return None;
        }
    };
    let (tx, rx) = mpsc::channel::<QueryRequest>();
    let base = QueryBase {
        motd: props.motd.clone(),
        world: props.level_name.clone(),
        version: horizon_core::version::VERSION_ID.to_owned(),
        port: u16::try_from(props.server_port).unwrap_or(25565),
        host_ip: if props.server_ip.is_empty() {
            query::local_ip()
        } else {
            props.server_ip.clone()
        },
    };
    let mut last: Option<(Instant, Info)> = None;
    let info = move || -> Option<Info> {
        if let Some((at, cached)) = &last
            && at.elapsed() < INFO_CACHE
        {
            return Some(cached.clone());
        }
        let (reply, answer) = mpsc::sync_channel(1);
        tx.send(QueryRequest { reply }).ok()?;
        let (players, max_players) = answer.recv_timeout(REPLY_WAIT).ok()?;
        let info = Info {
            motd: base.motd.clone(),
            world: base.world.clone(),
            version: base.version.clone(),
            players,
            max_players,
            port: base.port,
            host_ip: base.host_ip.clone(),
        };
        last = Some((Instant::now(), info.clone()));
        Some(info)
    };
    if let Err(e) = query::serve(socket, info) {
        log("WARN", &format!("query: {e}"));
        return None;
    }
    log("INFO", &format!("Query running on {host}:{port}"));
    Some(rx)
}
