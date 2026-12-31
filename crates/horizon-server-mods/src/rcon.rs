//! RCON for a bare dedicated server (`horizon-client --dedicated`), where the `horizon-server`
//! supervisor is not running. The supervisor has its own copy in
//! `crates/horizon-server/src/rcon.rs`; this module is the same protocol, with no dependencies
//! beyond `std`.
//!
//! The protocol is vanilla 1.21.5's `net.minecraft.server.rcon.thread.RconThread` and
//! `RconClient`: little-endian packets of a length, a request id, a type, a payload and two NULs.
//!
//! Where it differs from vanilla, on purpose (copied from the supervisor's copy): a packet is read
//! from the stream (vanilla takes one `read` for one packet, so a command that TCP splits closes
//! the connection), the password is compared in constant time, and a connection that hasn't logged
//! in within [`LOGIN_WITHIN`] is closed, with at most [`MAX_CLIENTS`] open at once (vanilla has
//! neither limit). A reply is cut in packets of 4096 characters, where vanilla cuts at 4096 UTF-16
//! units.

use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// `RconClient.SERVERDATA_AUTH`: the login, with the password as its payload.
const AUTH: i32 = 3;
/// `SERVERDATA_EXECCOMMAND`: a command to run.
const EXEC: i32 = 2;
/// `SERVERDATA_AUTH_RESPONSE`: the answer to a login.
const AUTH_RESPONSE: i32 = 2;
/// `SERVERDATA_RESPONSE_VALUE`: the output of a command.
const RESPONSE: i32 = 0;
/// The request id of a refused login.
const AUTH_FAILURE: i32 = -1;
/// `RconClient.buf`: the most a request takes, the length included.
pub const MAX_REQUEST: usize = 1460;
/// The characters of a reply in one packet (`sendCmdResponse`).
pub const CHUNK: usize = 4096;
/// How long a connection may take to log in.
pub const LOGIN_WITHIN: Duration = Duration::from_secs(30);
/// The connections open at once.
pub const MAX_CLIENTS: usize = 16;

/// Compares a token without depending on where the first differing byte is.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// How a server bounds its RCON listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The connections open at once; one more is closed at once.
    pub clients: usize,
    /// How long a connection may take to log in.
    pub login: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            clients: MAX_CLIENTS,
            login: LOGIN_WITHIN,
        }
    }
}

/// Frees a connection's place when its thread ends.
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Serves `listener` until the process ends, a thread per connection. `run` runs a command and
/// `warn` logs.
pub fn serve(
    listener: TcpListener,
    password: String,
    limits: Limits,
    run: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    warn: impl Fn(&str) + Send + Sync + 'static,
) -> io::Result<()> {
    let (password, run, warn) = (Arc::new(password), Arc::new(run), Arc::new(warn));
    let open = Arc::new(AtomicUsize::new(0));
    thread::Builder::new().name("rcon".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if open.fetch_add(1, Ordering::SeqCst) >= limits.clients {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let place = Place(open.clone());
            let (password, run, warn) = (password.clone(), run.clone(), warn.clone());
            let login = limits.login;
            let _ = thread::Builder::new()
                .name("rcon-client".into())
                .spawn(move || {
                    // The place is free again before the client sees the connection close.
                    let mut stream = stream;
                    let _place = place;
                    let from = stream
                        .peer_addr()
                        .map_or_else(|_| "?".into(), |a| a.ip().to_string());
                    // The client going away, or sending what isn't RCON, ends its connection.
                    let _ = client(&mut stream, &password, login, &*run, &|why| {
                        warn(&format!("RCON {why} from {from}"));
                    });
                });
        }
    })?;
    Ok(())
}

/// One connection: login and commands until the client leaves, or sends what vanilla would close
/// on.
fn client(
    stream: &mut TcpStream,
    password: &str,
    login: Duration,
    run: &dyn Fn(&str) -> Result<String, String>,
    warn: &dyn Fn(&str),
) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let deadline = Instant::now() + login;
    let mut authed = false;
    loop {
        let Some(request) = read_request(stream, (!authed).then_some(deadline))? else {
            return Ok(());
        };
        match request.kind {
            AUTH => {
                // An empty password never matches, as in vanilla.
                authed = !request.text.is_empty() && same_token(&request.text, password);
                if authed {
                    send(stream, request.id, AUTH_RESPONSE, "")?;
                } else {
                    warn("login refused");
                    send(stream, AUTH_FAILURE, AUTH_RESPONSE, "")?;
                }
            }
            EXEC if authed => {
                let output = run(&request.text)
                    .unwrap_or_else(|why| format!("Error executing: {} ({why})", request.text));
                send_output(stream, request.id, &output)?;
            }
            EXEC => send(stream, AUTH_FAILURE, AUTH_RESPONSE, "")?,
            other => send_output(stream, request.id, &format!("Unknown request {other:x}"))?,
        }
    }
}

struct Request {
    id: i32,
    kind: i32,
    /// The payload up to its first NUL.
    text: String,
}

/// Reads exactly `buf.len()` bytes, within `deadline` if there is one. `false` when the client had
/// closed before the first.
fn fill(stream: &mut TcpStream, buf: &mut [u8], deadline: Option<Instant>) -> io::Result<bool> {
    let mut have = 0;
    while have < buf.len() {
        let left = deadline
            .map(|d| {
                d.checked_duration_since(Instant::now())
                    .filter(|left| !left.is_zero())
                    .ok_or(io::ErrorKind::TimedOut)
            })
            .transpose()?;
        stream.set_read_timeout(left)?;
        match stream.read(&mut buf[have..]) {
            Ok(0) if have == 0 => return Ok(false),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => have += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// The next request, or `None` when the client has closed. A length vanilla closes on (it takes a
/// request of 10 to 1460 bytes, the length's four included) is an error.
fn read_request(stream: &mut TcpStream, deadline: Option<Instant>) -> io::Result<Option<Request>> {
    let mut length = [0; 4];
    if !fill(stream, &mut length, deadline)? {
        return Ok(None);
    }
    let length = i32::from_le_bytes(length);
    let length = usize::try_from(length)
        .ok()
        .filter(|length| (10..=MAX_REQUEST - 4).contains(length))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an RCON request"))?;
    let mut body = vec![0; length];
    if !fill(stream, &mut body, deadline)? {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let int = |at: usize| i32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
    // `PktUtils.stringFromByteArray`: the payload ends at the first NUL.
    let payload = &body[8..];
    let end = payload
        .iter()
        .position(|b| *b == 0)
        .unwrap_or(payload.len());
    Ok(Some(Request {
        id: int(0),
        kind: int(4),
        text: String::from_utf8_lossy(&payload[..end]).into_owned(),
    }))
}

/// One packet, as `RconClient.send` writes it.
fn encode(id: i32, kind: i32, text: &str) -> Vec<u8> {
    let mut packet = Vec::with_capacity(text.len() + 14);
    packet.extend_from_slice(&(text.len() as i32 + 10).to_le_bytes());
    packet.extend_from_slice(&id.to_le_bytes());
    packet.extend_from_slice(&kind.to_le_bytes());
    packet.extend_from_slice(text.as_bytes());
    packet.extend_from_slice(&[0, 0]);
    packet
}

fn send(stream: &mut TcpStream, id: i32, kind: i32, text: &str) -> io::Result<()> {
    stream.write_all(&encode(id, kind, text))
}

/// A command's output in packets of [`CHUNK`] characters: `sendCmdResponse` sends one, even when
/// it is empty.
fn send_output(stream: &mut TcpStream, id: i32, output: &str) -> io::Result<()> {
    let mut rest = output;
    loop {
        let end = rest
            .char_indices()
            .nth(CHUNK)
            .map_or(rest.len(), |(i, _)| i);
        send(stream, id, RESPONSE, &rest[..end])?;
        rest = &rest[end..];
        if rest.is_empty() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    /// A reply: its request id, type and payload.
    fn reply(stream: &mut TcpStream) -> (i32, i32, String) {
        let mut length = [0; 4];
        stream.read_exact(&mut length).unwrap();
        let mut body = vec![0; i32::from_le_bytes(length) as usize];
        stream.read_exact(&mut body).unwrap();
        let int = |at: usize| i32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        let text = String::from_utf8(body[8..body.len() - 2].to_vec()).unwrap();
        assert_eq!(body[body.len() - 2..], [0, 0], "two NULs end the payload");
        (int(0), int(4), text)
    }

    /// RCON on a port of its own, whose commands answer `echo:` and the command, or fail on `boom`.
    fn server(limits: Limits) -> (SocketAddr, Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let warned = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = warned.clone();
        serve(
            listener,
            "hunter2".into(),
            limits,
            |line| match line {
                "boom" => Err("it blew up".into()),
                "long" => Ok("é".repeat(CHUNK + 5)),
                "silent" => Ok(String::new()),
                line => Ok(format!("echo:{line}")),
            },
            move |message| log.lock().unwrap().push(message.to_owned()),
        )
        .unwrap();
        (address, warned)
    }

    fn limits() -> Limits {
        Limits {
            clients: MAX_CLIENTS,
            login: LOGIN_WITHIN,
        }
    }

    fn connect(address: SocketAddr) -> TcpStream {
        let stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
    }

    #[test]
    fn a_packet_is_vanillas() {
        assert_eq!(
            encode(7, AUTH_RESPONSE, ""),
            [10, 0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            encode(-1, RESPONSE, "hi"),
            [
                12, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, b'h', b'i', 0, 0
            ]
        );
    }

    #[test]
    fn a_session_logs_in_and_runs_commands() {
        let (address, warned) = server(limits());
        let mut rcon = connect(address);
        // A command before the login, and a wrong password: refused, and the connection stays open.
        rcon.write_all(&encode(1, EXEC, "list")).unwrap();
        assert_eq!(
            reply(&mut rcon),
            (AUTH_FAILURE, AUTH_RESPONSE, String::new())
        );
        rcon.write_all(&encode(2, AUTH, "hunter3")).unwrap();
        assert_eq!(
            reply(&mut rcon),
            (AUTH_FAILURE, AUTH_RESPONSE, String::new())
        );
        rcon.write_all(&encode(3, AUTH, "")).unwrap();
        assert_eq!(
            reply(&mut rcon),
            (AUTH_FAILURE, AUTH_RESPONSE, String::new())
        );
        rcon.write_all(&encode(4, AUTH, "hunter2")).unwrap();
        assert_eq!(reply(&mut rcon), (4, AUTH_RESPONSE, String::new()));
        rcon.write_all(&encode(5, EXEC, "say hi")).unwrap();
        assert_eq!(reply(&mut rcon), (5, RESPONSE, "echo:say hi".into()));
        // A command that fails, one with no output, and a type vanilla doesn't know.
        rcon.write_all(&encode(6, EXEC, "boom")).unwrap();
        assert_eq!(
            reply(&mut rcon),
            (6, RESPONSE, "Error executing: boom (it blew up)".into())
        );
        rcon.write_all(&encode(7, EXEC, "silent")).unwrap();
        assert_eq!(reply(&mut rcon), (7, RESPONSE, String::new()));
        rcon.write_all(&encode(8, -2, "")).unwrap();
        assert_eq!(
            reply(&mut rcon),
            (8, RESPONSE, "Unknown request fffffffe".into())
        );
        // A login that fails takes the login back.
        rcon.write_all(&encode(9, AUTH, "nope")).unwrap();
        assert_eq!(reply(&mut rcon).0, AUTH_FAILURE);
        rcon.write_all(&encode(10, EXEC, "list")).unwrap();
        assert_eq!(reply(&mut rcon).0, AUTH_FAILURE);
        assert_eq!(
            warned.lock().unwrap().len(),
            3,
            "each refused login is logged"
        );
    }

    #[test]
    fn a_long_output_comes_in_packets_of_4096_characters() {
        let (address, _) = server(limits());
        let mut rcon = connect(address);
        rcon.write_all(&encode(1, AUTH, "hunter2")).unwrap();
        reply(&mut rcon);
        rcon.write_all(&encode(2, EXEC, "long")).unwrap();
        let first = reply(&mut rcon);
        let second = reply(&mut rcon);
        assert_eq!(
            (first.0, first.1, first.2.chars().count()),
            (2, RESPONSE, CHUNK)
        );
        assert_eq!((second.0, second.2.chars().count()), (2, 5));
    }

    #[test]
    fn a_packet_split_by_tcp_is_one_request() {
        let (address, _) = server(limits());
        let mut rcon = connect(address);
        let login = encode(1, AUTH, "hunter2");
        let (head, tail) = login.split_at(6);
        rcon.write_all(head).unwrap();
        rcon.flush().unwrap();
        thread::sleep(Duration::from_millis(50));
        rcon.write_all(tail).unwrap();
        assert_eq!(reply(&mut rcon), (1, AUTH_RESPONSE, String::new()));
        // Two requests in one write are two requests.
        let mut both = encode(2, EXEC, "a");
        both.extend(encode(3, EXEC, "b"));
        rcon.write_all(&both).unwrap();
        assert_eq!(reply(&mut rcon), (2, RESPONSE, "echo:a".into()));
        assert_eq!(reply(&mut rcon), (3, RESPONSE, "echo:b".into()));
    }

    #[test]
    fn what_vanilla_closes_on_closes() {
        let (address, _) = server(limits());
        // A length under 10, over what vanilla's buffer takes, or negative.
        for length in [9, MAX_REQUEST as i32 - 3, -1, i32::MAX] {
            let mut rcon = connect(address);
            // The server may close before the rest is written.
            let _ = rcon.write_all(&length.to_le_bytes());
            let _ = rcon.write_all(&[0; 16]);
            let mut byte = [0];
            assert!(
                matches!(rcon.read(&mut byte), Ok(0) | Err(_)),
                "length {length}"
            );
        }
        // The largest request takes.
        let mut rcon = connect(address);
        rcon.write_all(&encode(1, AUTH, "hunter2")).unwrap();
        reply(&mut rcon);
        let command = "x".repeat(MAX_REQUEST - 14);
        rcon.write_all(&encode(2, EXEC, &command)).unwrap();
        assert_eq!(reply(&mut rcon).2, format!("echo:{command}"));
    }

    #[test]
    fn a_connection_that_does_not_log_in_is_closed() {
        let (address, _) = server(Limits {
            clients: 1,
            login: Duration::from_secs(1),
        });
        let mut idle = connect(address);
        // The only place is taken: the next connection is closed at once.
        let mut second = connect(address);
        let mut byte = [0];
        assert!(matches!(second.read(&mut byte), Ok(0) | Err(_)));
        assert!(matches!(idle.read(&mut byte), Ok(0) | Err(_)));
        // Its place is free again.
        let mut again = connect(address);
        again.write_all(&encode(1, AUTH, "hunter2")).unwrap();
        assert_eq!(reply(&mut again).0, 1);
    }
}
