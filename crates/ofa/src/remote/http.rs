//! A small HTTP/1.1 server for the phone: requests are answered one after
//! another on a connection that stays open for a few of them, every size and
//! time bounded, no pipelining (a connection that pipelines is closed after its
//! first request), no chunked bodies, no new dependency. A reply
//! may instead be a stream that keeps its connection while it writes (the live
//! feed). Parsing is separate from the sockets so it can be tested on bytes.
use super::{Error, Result, lockout, stream::Slot};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_HEAD: usize = 8 * 1024;
// Fits a 4096-character task message of 4-byte UTF-8 with its JSON around it.
pub(super) const MAX_BODY: usize = 20 * 1024;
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
const MAX_CONNECTIONS: usize = 32;
/// The longest a client may take to send its whole request.
const REQUEST_TIME: Duration = Duration::from_secs(10);
/// How long a kept-alive connection may sit idle before this server closes it.
const IDLE_TIME: Duration = Duration::from_secs(30);
/// Requests served on one connection before it is closed.
const MAX_REQUESTS: usize = 100;
const READ_STEP: Duration = Duration::from_secs(2);
const WRITE_TIME: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);
/// The most a request turned away as too large or busy has drained before
/// its connection closes: a little over the largest upload. A larger body, or
/// one still coming after [`REQUEST_TIME`], may see a reset instead.
const MAX_DRAIN: usize = 2 * MAX_IMAGE_BODY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
}

/// Which of the app's listeners a request came in on, stamped by [`serve`]
/// from the socket it accepted, never from anything the client sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Listener {
    /// The phone listener on `bind:port`, whatever address it binds.
    Main,
    /// The peer listener on `127.0.0.1:peer_port`, reached over an SSH forward.
    Peer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) body: Vec<u8>,
    /// Lowercased names with their values.
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) listener: Listener,
    pub(crate) method: Method,
    /// The path without its query.
    pub(crate) path: String,
    /// Who connected, when the socket says.
    pub(crate) peer: Option<IpAddr>,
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

/// A request whose head is read and whose body may still be on the wire.
pub(crate) struct Head {
    /// The request, its body holding only what came with the head.
    request: Request,
    /// The body's declared length.
    length: usize,
    /// Whether bytes followed the body, as a pipelining client sends.
    pipelined: bool,
}

impl Head {
    /// Whether its body is larger than an ordinary request's: only an upload's
    /// may be, and that one is judged on its head before the body is read.
    fn large(&self) -> bool {
        self.length > MAX_BODY
    }

    /// Whether it sends a picture or a file, which gets more time.
    fn upload(&self) -> bool {
        is_upload(self.request.method, &self.request.path)
    }
}

fn is_upload(method: Method, path: &str) -> bool {
    method == Method::Post && (path == IMAGE_PATH || path == FILE_PATH)
}

/// Reads one whole request from `reader`, giving up at `deadline`. Nothing
/// judges its head first, so the server itself reads with [`read_head`].
#[cfg(test)]
pub(crate) fn read_request(
    reader: &mut impl Read,
    deadline: Instant,
) -> std::result::Result<Request, ReadError> {
    let head = read_head(reader, deadline)?;
    read_body(reader, head, deadline).map(|(request, _)| request)
}

/// Reads one request's head from `reader`, giving up at `deadline`, and
/// checks its body's declared length without reading the body.
pub(crate) fn read_head(
    reader: &mut impl Read,
    deadline: Instant,
) -> std::result::Result<Head, ReadError> {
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
    let image = is_upload(method, &path);
    if length > if image { MAX_IMAGE_BODY } else { MAX_BODY } {
        return Err(ReadError::TooLarge);
    }
    let mut body = buffer[head_end + 4..].to_vec();
    let pipelined = body.len() > length;
    // Pipelined bytes are not served: the connection closes after this reply.
    body.truncate(length);
    Ok(Head {
        request: Request {
            body,
            headers,
            method,
            path,
            listener: Listener::Main,
            peer: None,
        },
        length,
        pipelined,
    })
}

/// Reads the rest of `head`'s body from `reader`, giving up at `deadline`, or
/// later for an upload. Only a couple of large bodies are read at a time, so
/// paired phones cannot tie up the connections by trickling megabytes in.
/// Also says whether bytes followed the body.
pub(crate) fn read_body(
    reader: &mut impl Read,
    head: Head,
    deadline: Instant,
) -> std::result::Result<(Request, bool), ReadError> {
    let _large = if head.large() {
        Some(LargeBody::take().ok_or(ReadError::Busy)?)
    } else {
        None
    };
    let deadline = if head.upload() {
        deadline.max(Instant::now() + IMAGE_TIME)
    } else {
        deadline
    };
    let Head {
        mut request,
        length,
        mut pipelined,
    } = head;
    let body = &mut request.body;
    let mut chunk = [0u8; 1024];
    while body.len() < length {
        if Instant::now() >= deadline {
            return Err(ReadError::TimedOut);
        }
        match reader.read(&mut chunk) {
            Ok(0) => return Err(ReadError::Malformed),
            Ok(count) => {
                let wanted = length - body.len();
                pipelined |= count > wanted;
                body.extend_from_slice(&chunk[..count.min(wanted)]);
            }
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
    Ok((request, pipelined))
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
        202 => "Accepted",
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
        507 => "Insufficient Storage",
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

type Answer = dyn Fn(&Request) -> Reply + Send + Sync;
/// Judges a request on its head alone, `Err` holding the refusal.
type Admit = dyn Fn(&Request) -> std::result::Result<(), Response> + Send + Sync;

/// What answers a request, and what judges an upload before its body is read.
#[derive(Clone)]
pub(crate) struct Handler {
    answer: Arc<Answer>,
    /// Without one, every large body is refused unread.
    admit: Option<Arc<Admit>>,
}

impl Handler {
    pub(crate) fn new(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        Self {
            answer: Arc::new(answer),
            admit: None,
        }
    }

    /// Lets a large body be read once `admit` accepts its request's head, so
    /// a request without a valid token is refused before megabytes arrive.
    pub(crate) fn admitting(
        mut self,
        admit: impl Fn(&Request) -> std::result::Result<(), Response> + Send + Sync + 'static,
    ) -> Self {
        self.admit = Some(Arc::new(admit));
        self
    }

    /// Whether the body of `head`'s request may be read.
    fn admits(&self, head: &Head) -> std::result::Result<(), Response> {
        if !head.large() {
            return Ok(());
        }
        match &self.admit {
            Some(admit) => admit(&head.request),
            None => Err(plain(413)),
        }
    }
}

/// Connections from one peer address held at once: a phone's browser opens up
/// to six to one host, the live feed among them, and the app polls beside
/// it, so one LAN host cannot take every connection.
pub(crate) const MAX_PER_PEER: usize = 24;

/// Tailscale's IPv6 range, fd7a:115c:a1e0::/48: each address is one device.
const TAILSCALE_V6: [u16; 3] = [0xfd7a, 0x115c, 0xa1e0];

/// The address a peer's connections are counted under: an IPv6 peer by its
/// /64, which one host can fill with addresses of its own, except a loopback
/// or Tailscale peer, whose every address is its own device.
pub(crate) fn peer_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) if v6.is_loopback() || v6.segments()[..3] == TAILSCALE_V6 => ip,
        _ => lockout::key(ip),
    }
}

/// Connections open per peer address, counted under [`peer_key`].
#[derive(Default)]
pub(crate) struct Peers(Mutex<HashMap<Option<IpAddr>, usize>>);

/// One connection's place in [`Peers`]; dropping it frees the place.
struct PeerSlot {
    peers: Arc<Peers>,
    key: Option<IpAddr>,
}

impl Peers {
    fn take(self: &Arc<Self>, peer: Option<IpAddr>) -> Option<PeerSlot> {
        let key = peer.map(peer_key);
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let count = open.entry(key).or_default();
        if *count >= MAX_PER_PEER {
            return None;
        }
        *count += 1;
        Some(PeerSlot {
            peers: self.clone(),
            key,
        })
    }
}

impl Drop for PeerSlot {
    fn drop(&mut self) {
        let mut open = self.peers.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = open.get_mut(&self.key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                open.remove(&self.key);
            }
        }
    }
}

/// Answers a connection that is not served with 503, from the accept loop,
/// which must not wait: one non-blocking write to a fresh socket, which its
/// empty send buffer takes whole, then a close. A client that already sent
/// its request may see a reset instead, as its bytes go unread.
fn turn_away(mut stream: TcpStream) {
    if stream.set_nonblocking(true).is_ok() {
        let _ = write_response(&mut stream, &plain(503));
    }
}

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
/// `peers` is the listener's own count, held by the caller, so the phone and
/// peer listeners never share one.
pub(crate) fn serve(
    listener: &TcpListener,
    tag: Listener,
    peers: &Arc<Peers>,
    handler: &Handler,
    stop: &Arc<AtomicBool>,
) {
    let active = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, address)) => {
                let Some(peer) = peers.take(Some(address.ip())) else {
                    turn_away(stream);
                    continue;
                };
                let Some(place) = Slot::within(&active, MAX_CONNECTIONS) else {
                    turn_away(stream);
                    continue;
                };
                let (handler, stop) = (handler.clone(), stop.clone());
                // Both places move into the thread and are freed when it ends,
                // panics, or is never spawned.
                let _ = thread::Builder::new()
                    .name("ofa-remote-connection".into())
                    .spawn(move || {
                        let _places = (peer, place);
                        connection(stream, tag, &handler, &stop);
                    });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(POLL),
            Err(_) => thread::sleep(POLL),
        }
    }
}

/// Why a connection's next request is not served.
enum Unread {
    Failed(ReadError),
    /// The handler refused its head; `unread` bytes of its body were not read.
    Refused {
        response: Response,
        unread: usize,
    },
}

/// Reads the next request from `peer`: its head, then its body only once the
/// handler admits the head. Also says whether bytes followed its body.
fn read_admitted(
    stream: &mut TcpStream,
    handler: &Handler,
    (peer, tag): (Option<IpAddr>, Listener),
    deadline: Instant,
) -> std::result::Result<(Request, bool), Unread> {
    let mut head = read_head(stream, deadline).map_err(Unread::Failed)?;
    // Before judging it: failures are counted against the peer that made them,
    // and a token is judged against the listener it came in on.
    head.request.peer = peer;
    head.request.listener = tag;
    if let Err(response) = handler.admits(&head) {
        let unread = head.length.saturating_sub(head.request.body.len());
        return Err(Unread::Refused { response, unread });
    }
    read_body(stream, head, deadline).map_err(Unread::Failed)
}

/// After a refusal: says no more will be written, then reads and drops up to
/// `unread` bytes for at most [`REQUEST_TIME`]. Closing with a body unread
/// makes the kernel reset the connection, and the client would lose the
/// refusal with it.
fn drain(stream: &mut TcpStream, unread: usize) {
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let deadline = Instant::now() + REQUEST_TIME;
    let mut left = unread;
    let mut chunk = [0u8; 16 * 1024];
    while left > 0 && Instant::now() < deadline {
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(count) => left = left.saturating_sub(count),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
    }
}

fn connection(mut stream: TcpStream, tag: Listener, handler: &Handler, stop: &AtomicBool) {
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
        let (request, pipelined) =
            match read_admitted(&mut stream, handler, (peer, tag), Instant::now() + wait) {
                Ok(read) => read,
                // A kept-alive connection the client left idle is closed quietly.
                Err(Unread::Failed(ReadError::TimedOut)) if served > 0 => break,
                Err(Unread::Failed(error)) => {
                    if let Some(status) = error.status()
                        && write_response(&mut stream, &plain(status)).is_ok()
                        && matches!(error, ReadError::TooLarge | ReadError::Busy)
                    {
                        // Its body is still coming: drained, so the client reads
                        // the refusal rather than a reset.
                        drain(&mut stream, MAX_DRAIN);
                    }
                    break;
                }
                // Its body is still on the wire, so the connection cannot go on.
                Err(Unread::Refused { response, unread }) => {
                    if write_response(&mut stream, &response).is_ok() {
                        drain(&mut stream, unread);
                    }
                    break;
                }
            };
        // The read may have waited out the stop: answer nothing after it.
        if stop.load(Ordering::Acquire) {
            break;
        }
        served += 1;
        // Bytes after the body were dropped unread, so the client must not
        // wait on this connection for an answer to them.
        let keep_alive = served < MAX_REQUESTS && !request.wants_close() && !pipelined;
        match (handler.answer)(&request) {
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
