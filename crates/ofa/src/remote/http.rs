//! A small HTTP/1.1 server for the phone: requests are answered one after
//! another on a connection that stays open for a few of them, every size and
//! time bounded, no pipelining, no chunked bodies, no new dependency. A reply
//! may instead be a stream that keeps its connection while it writes (the live
//! feed). Parsing is separate from the sockets so it can be tested on bytes.
use super::{Error, Result};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_HEAD: usize = 8 * 1024;
pub(super) const MAX_BODY: usize = 8 * 1024;
/// The one route that takes a larger body: a picture from the phone.
pub(crate) const IMAGE_PATH: &str = "/api/terminal/image";
/// The route that takes a file from the phone, as large as a picture.
pub(crate) const FILE_PATH: &str = "/api/terminal/file";
/// A phone's picture, already shrunk to at most 2048 px; generous for a PNG.
/// A file from the phone has the same limit.
pub(crate) const MAX_IMAGE_BODY: usize = 8 * 1024 * 1024;
/// More time to send a picture than a small request gets.
const IMAGE_TIME: Duration = Duration::from_secs(30);
const MAX_HEADERS: usize = 48;
const MAX_PATH: usize = 256;
/// How many requests are served at once; a phone needs one or two.
const MAX_CONNECTIONS: usize = 16;
/// The longest a client may take to send its whole request.
const REQUEST_TIME: Duration = Duration::from_secs(10);
/// How long a kept-alive connection may sit idle before this server closes it.
const IDLE_TIME: Duration = Duration::from_secs(10);
/// Requests served on one connection before it is closed.
const MAX_REQUESTS: usize = 100;
const READ_STEP: Duration = Duration::from_secs(2);
const WRITE_TIME: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) body: Vec<u8>,
    /// Lowercased names with their values.
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) method: Method,
    /// The path without its query.
    pub(crate) path: String,
    /// Who connected, when the socket says.
    pub(crate) peer: Option<std::net::IpAddr>,
}

impl Request {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Whether the client asked for this to be the connection's last request.
    fn wants_close(&self) -> bool {
        self.header("connection").is_some_and(|value| {
            value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("close"))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Response {
    pub(crate) body: Vec<u8>,
    pub(crate) headers: Vec<(&'static str, String)>,
    pub(crate) status: u16,
}

/// Why a request was not read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReadError {
    /// The client closed before sending anything.
    Closed,
    Malformed,
    TimedOut,
    TooLarge,
    /// A method or encoding this server does not do.
    Unsupported,
    /// Too many large bodies are being read already.
    Busy,
}

/// Large bodies read at once, across connections.
static LARGE_BODIES: AtomicUsize = AtomicUsize::new(0);
const MAX_LARGE_BODIES: usize = 2;

/// One large body being read; dropping it frees its place.
struct LargeBody;

impl LargeBody {
    fn take() -> Option<Self> {
        if LARGE_BODIES.fetch_add(1, Ordering::AcqRel) >= MAX_LARGE_BODIES {
            LARGE_BODIES.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self)
    }
}

impl Drop for LargeBody {
    fn drop(&mut self) {
        LARGE_BODIES.fetch_sub(1, Ordering::AcqRel);
    }
}

impl ReadError {
    fn status(&self) -> Option<u16> {
        match self {
            Self::Closed => None,
            Self::Malformed => Some(400),
            Self::TimedOut => Some(408),
            Self::TooLarge => Some(413),
            Self::Unsupported => Some(501),
            Self::Busy => Some(503),
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Reads one request from `reader`, giving up at `deadline`.
pub(crate) fn read_request(
    reader: &mut impl Read,
    deadline: Instant,
) -> std::result::Result<Request, ReadError> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let head_end = loop {
        if let Some(at) = find(&buffer, b"\r\n\r\n") {
            break at;
        }
        if buffer.len() > MAX_HEAD {
            return Err(ReadError::TooLarge);
        }
        if Instant::now() >= deadline {
            return Err(ReadError::TimedOut);
        }
        match reader.read(&mut chunk) {
            Ok(0) if buffer.is_empty() => return Err(ReadError::Closed),
            Ok(0) => return Err(ReadError::Malformed),
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => return Err(ReadError::Closed),
        }
    };
    if head_end > MAX_HEAD {
        return Err(ReadError::TooLarge);
    }
    let head = std::str::from_utf8(&buffer[..head_end]).map_err(|_| ReadError::Malformed)?;
    let mut lines = head.split("\r\n");
    let (method, path) = request_line(lines.next().ok_or(ReadError::Malformed)?)?;
    let mut headers = Vec::new();
    let mut length: Option<usize> = None;
    for line in lines {
        if headers.len() >= MAX_HEADERS {
            return Err(ReadError::TooLarge);
        }
        let (name, value) = line.split_once(':').ok_or(ReadError::Malformed)?;
        let valid_name = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
        if !valid_name || value.bytes().any(|b| b < b' ' && b != b'\t' || b == 0x7f) {
            return Err(ReadError::Malformed);
        }
        let name = name.to_ascii_lowercase();
        let value = value.trim().to_owned();
        match name.as_str() {
            "transfer-encoding" => return Err(ReadError::Unsupported),
            "content-length" => {
                if length.is_some()
                    || value.is_empty()
                    || !value.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(ReadError::Malformed);
                }
                length = Some(value.parse().map_err(|_| ReadError::TooLarge)?);
            }
            _ => {}
        }
        headers.push((name, value));
    }
    let length = length.unwrap_or(0);
    let image = method == Method::Post && (path == IMAGE_PATH || path == FILE_PATH);
    if length > if image { MAX_IMAGE_BODY } else { MAX_BODY } {
        return Err(ReadError::TooLarge);
    }
    // A large body is read before the token is checked, so only one that names
    // a token is read at all, and only a couple at a time: a stranger cannot
    // tie up the connections by trickling megabytes in.
    let _large = if length > MAX_BODY {
        let named = headers
            .iter()
            .any(|(name, value)| name == "authorization" && value.starts_with("Bearer "));
        if !named {
            return Err(ReadError::TooLarge);
        }
        Some(LargeBody::take().ok_or(ReadError::Busy)?)
    } else {
        None
    };
    let deadline = if image {
        deadline.max(Instant::now() + IMAGE_TIME)
    } else {
        deadline
    };
    let mut body = buffer[head_end + 4..].to_vec();
    if body.len() > length {
        // Pipelined bytes are not served: one request per connection.
        body.truncate(length);
    }
    while body.len() < length {
        if Instant::now() >= deadline {
            return Err(ReadError::TimedOut);
        }
        match reader.read(&mut chunk) {
            Ok(0) => return Err(ReadError::Malformed),
            Ok(count) => body.extend_from_slice(&chunk[..count.min(length - body.len())]),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => return Err(ReadError::Closed),
        }
    }
    Ok(Request {
        body,
        headers,
        method,
        path,
        peer: None,
    })
}

fn request_line(line: &str) -> std::result::Result<(Method, String), ReadError> {
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(ReadError::Malformed);
    };
    if version != "HTTP/1.1" {
        return Err(ReadError::Unsupported);
    }
    let method = match method {
        "GET" => Method::Get,
        "POST" => Method::Post,
        "HEAD" | "PUT" | "DELETE" | "PATCH" | "OPTIONS" | "CONNECT" | "TRACE" => {
            return Err(ReadError::Unsupported);
        }
        _ => return Err(ReadError::Malformed),
    };
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    if !path.starts_with('/')
        || path.len() > MAX_PATH
        || path.bytes().any(|b| b <= b' ' || b == 0x7f || b == b'%')
    {
        return Err(ReadError::Malformed);
    }
    Ok((method, path.to_owned()))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Error",
    }
}

pub(crate) fn write_response(writer: &mut impl Write, response: &Response) -> std::io::Result<()> {
    write_response_with(writer, response, false)
}

/// Writes `response`, saying whether the connection stays open after it.
pub(crate) fn write_response_with(
    writer: &mut impl Write,
    response: &Response,
    keep_alive: bool,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: {}\r\n",
        response.status,
        reason(response.status),
        response.body.len(),
        if keep_alive { "keep-alive" } else { "close" },
    );
    if keep_alive {
        head.push_str(&format!(
            "Keep-Alive: timeout={}, max={MAX_REQUESTS}\r\n",
            IDLE_TIME.as_secs()
        ));
    }
    for (name, value) in &response.headers {
        // Values are this server's own; refuse a break that would split one.
        if value.contains(['\r', '\n']) {
            continue;
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    // One write: head and body in separate writes on a kept-alive connection
    // meet Nagle's algorithm and the peer's delayed ACK, a pause of ~40 ms.
    let mut message = head.into_bytes();
    message.extend_from_slice(&response.body);
    writer.write_all(&message)?;
    writer.flush()
}

/// Whether the client still holds the connection. A peer that hung up reads
/// as end of stream; one that is merely quiet has nothing to read. The socket
/// is switched to non-blocking only for this peek, on the thread that owns it.
fn client_present(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut byte = [0u8; 1];
    let present = match stream.peek(&mut byte) {
        Ok(0) => false,
        Ok(_) => true,
        Err(error) => error.kind() == std::io::ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    present
}

fn plain(status: u16) -> Response {
    Response {
        body: format!("{status} {}\n", reason(status)).into_bytes(),
        headers: vec![
            ("Content-Type", "text/plain; charset=utf-8".to_owned()),
            ("X-Content-Type-Options", "nosniff".to_owned()),
        ],
        status,
    }
}

/// A reply that writes as it goes. It owns the connection until it returns,
/// and the connection is closed after it. The second argument says whether
/// the client is still there, without waiting for a write to fail.
pub(crate) type Stream = Box<dyn FnOnce(&mut dyn Write, &mut dyn FnMut() -> bool) + Send>;

/// What answers a request: one response, or a stream.
pub(crate) enum Reply {
    Response(Response),
    Stream(Stream),
}

/// What answers a request.
pub(crate) type Handler = Arc<dyn Fn(&Request) -> Reply + Send + Sync>;

pub(crate) fn bind(addr: SocketAddr) -> Result<TcpListener> {
    let listener = TcpListener::bind(addr).map_err(|source| Error::Bind { addr, source })?;
    listener
        .set_nonblocking(true)
        .map_err(|source| Error::Bind { addr, source })?;
    Ok(listener)
}

/// Serves `listener` until `stop` is set. Blocks: run it on its own thread.
/// Connections already open end with it: a kept-alive one answers nothing
/// more and a live feed stops, so turning remote control off takes effect at
/// once rather than when each phone lets go.
pub(crate) fn serve(listener: &TcpListener, handler: &Handler, stop: &Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                if active.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
                    active.fetch_sub(1, Ordering::AcqRel);
                    let mut stream = stream;
                    let _ = stream.set_write_timeout(Some(WRITE_TIME));
                    let _ = write_response(&mut stream, &plain(503));
                    continue;
                }
                let (handler, active, stop) = (handler.clone(), active.clone(), stop.clone());
                let spawned = thread::Builder::new()
                    .name("ofa-remote-connection".into())
                    .spawn({
                        let active = active.clone();
                        move || {
                            connection(stream, &handler, &stop);
                            active.fetch_sub(1, Ordering::AcqRel);
                        }
                    });
                if spawned.is_err() {
                    active.fetch_sub(1, Ordering::AcqRel);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(POLL),
            Err(_) => thread::sleep(POLL),
        }
    }
}

fn connection(mut stream: TcpStream, handler: &Handler, stop: &AtomicBool) {
    // A listener that was non-blocking hands out streams that may be too.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(WRITE_TIME));
    // Replies and feed events are small and wanted at once, not batched.
    let _ = stream.set_nodelay(true);
    let peer = stream.peer_addr().ok().map(|address| address.ip());
    let mut served = 0;
    loop {
        let _ = stream.set_read_timeout(Some(READ_STEP));
        let wait = if served == 0 { REQUEST_TIME } else { IDLE_TIME };
        let request = match read_request(&mut stream, Instant::now() + wait) {
            Ok(request) => Request { peer, ..request },
            // A kept-alive connection the client left idle is closed quietly.
            Err(ReadError::TimedOut) if served > 0 => break,
            Err(error) => {
                if let Some(status) = error.status() {
                    let _ = write_response(&mut stream, &plain(status));
                }
                break;
            }
        };
        // The read may have waited out the stop: answer nothing after it.
        if stop.load(Ordering::Acquire) {
            break;
        }
        served += 1;
        let keep_alive = served < MAX_REQUESTS && !request.wants_close();
        match handler(&request) {
            Reply::Response(response) => {
                if write_response_with(&mut stream, &response, keep_alive).is_err() || !keep_alive {
                    break;
                }
            }
            Reply::Stream(run) => {
                let Ok(probe) = stream.try_clone() else {
                    break;
                };
                run(&mut stream, &mut || {
                    !stop.load(Ordering::Acquire) && client_present(&probe)
                });
                break;
            }
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
}
