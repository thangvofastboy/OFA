//! A small HTTP/1.1 server for the phone's web app: one request per
//! connection, every size and time bounded, no keep-alive, no chunked bodies,
//! no new dependency. Parsing is separate from the sockets so it can be
//! tested on byte slices.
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
const MAX_HEADERS: usize = 48;
const MAX_PATH: usize = 256;
/// How many requests are served at once; a phone needs one or two.
const MAX_CONNECTIONS: usize = 16;
/// The longest a client may take to send its whole request.
const REQUEST_TIME: Duration = Duration::from_secs(10);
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
}

impl ReadError {
    fn status(&self) -> Option<u16> {
        match self {
            Self::Closed => None,
            Self::Malformed => Some(400),
            Self::TimedOut => Some(408),
            Self::TooLarge => Some(413),
            Self::Unsupported => Some(501),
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
    if length > MAX_BODY {
        return Err(ReadError::TooLarge);
    }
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
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason(response.status),
        response.body.len()
    );
    for (name, value) in &response.headers {
        // Values are this server's own; refuse a break that would split one.
        if value.contains(['\r', '\n']) {
            continue;
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    writer.write_all(head.as_bytes())?;
    writer.write_all(&response.body)?;
    writer.flush()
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

/// What answers a request.
pub(crate) type Handler = Arc<dyn Fn(&Request) -> Response + Send + Sync>;

pub(crate) fn bind(addr: SocketAddr) -> Result<TcpListener> {
    let listener = TcpListener::bind(addr).map_err(|source| Error::Bind { addr, source })?;
    listener
        .set_nonblocking(true)
        .map_err(|source| Error::Bind { addr, source })?;
    Ok(listener)
}

/// Serves `listener` until `stop` is set. Blocks: run it on its own thread.
pub(crate) fn serve(listener: &TcpListener, handler: &Handler, stop: &AtomicBool) {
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
                let (handler, active) = (handler.clone(), active.clone());
                let spawned = thread::Builder::new()
                    .name("ofa-remote-connection".into())
                    .spawn({
                        let active = active.clone();
                        move || {
                            connection(stream, &handler);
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

fn connection(mut stream: TcpStream, handler: &Handler) {
    // A listener that was non-blocking hands out streams that may be too.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(READ_STEP));
    let _ = stream.set_write_timeout(Some(WRITE_TIME));
    let deadline = Instant::now() + REQUEST_TIME;
    let peer = stream.peer_addr().ok().map(|address| address.ip());
    let response = match read_request(&mut stream, deadline) {
        Ok(request) => handler(&Request { peer, ..request }),
        Err(error) => match error.status() {
            Some(status) => plain(status),
            None => return,
        },
    };
    let _ = write_response(&mut stream, &response);
    let _ = stream.shutdown(std::net::Shutdown::Both);
}
