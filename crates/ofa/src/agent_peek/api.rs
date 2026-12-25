//! One request of the daemon's JSON API: a JSON object and a newline each way,
//! on its own connection, under one overall deadline and a bounded reply.
use herdr_client::Stream;
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The longest reply line accepted: well past a 500 by 200 screen of the
/// widest characters.
pub(super) const MAX_REPLY: usize = 512 * 1024;
/// How much of the daemon's error code and message is kept.
const MAX_DIAGNOSTIC: usize = 200;
/// How long to wait before knocking again on a daemon whose backlog is full.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const RETRY: Duration = Duration::from_millis(5);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Herdr's API socket is unknown")]
    NoSocket,
    #[error("Herdr's API did not answer")]
    Io(#[source] io::Error),
    #[error("Herdr's API answered something else")]
    Decode(#[from] Malformed),
    #[error("Herdr's API refused the request ({code}): {message}")]
    Daemon { code: String, message: String },
    #[error("Herdr's API did not answer")]
    Deadline,
}

/// Why a reply could not be used.
#[derive(Debug, thiserror::Error)]
pub enum Malformed {
    #[error("the reply is not JSON")]
    Json(#[source] serde_json::Error),
    #[error("the reply is not a JSON object")]
    NotAnObject,
    #[error("the reply is over {MAX_REPLY} bytes")]
    Oversized,
    #[error("the reply has no screen text")]
    NoText,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            // How an expired socket timeout reads on Unix and on Windows.
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => Self::Deadline,
            _ => Self::Io(error),
        }
    }
}

/// Why a tile has no preview.
#[cfg_attr(not(test), allow(dead_code))] // T2/T3 map failures to tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The daemon no longer has the pane.
    Gone,
    /// This daemon or socket cannot give a preview.
    Unsupported,
    /// It did not work this time.
    Unavailable,
}

impl Error {
    #[cfg_attr(not(test), allow(dead_code))] // T2/T3 map failures to tiles.
    pub(crate) fn reason(&self) -> Reason {
        match self {
            Self::Daemon { code, .. } if code == "pane_not_found" => Reason::Gone,
            // What the daemon answers for a request it does not know; OFA
            // built this one, so it is the daemon that is too old for it.
            Self::Daemon { code, .. } if code == "invalid_request" => Reason::Unsupported,
            Self::NoSocket => Reason::Unsupported,
            Self::Io(_) | Self::Decode(_) | Self::Daemon { .. } | Self::Deadline => {
                Reason::Unavailable
            }
        }
    }
}

/// The JSON API socket beside a client socket: `herdr.sock` for
/// `herdr-client.sock`, as herdr-client's discovery names them. Any other name
/// has no known API socket.
pub(crate) fn api_socket(client: &Path) -> Result<PathBuf> {
    client
        .file_name()
        .and_then(|name| name.to_str()?.strip_suffix("-client.sock"))
        .map(|stem| client.with_file_name(format!("{stem}.sock")))
        .ok_or(Error::NoSocket)
}

/// The `result` of one request, null when the reply carries none. Blocking.
/// The deadline bounds connecting on Linux and macOS only.
pub(crate) fn call(
    api_socket: &Path,
    method: &str,
    params: Value,
    deadline: Instant,
) -> Result<Value> {
    remaining(deadline)?;
    let mut stream = connect(api_socket, deadline)?;
    let within = remaining(deadline)?;
    stream.set_read_timeout(Some(within))?;
    stream.set_write_timeout(Some(within))?;
    let request = json!({ "id": "ofa:api", "method": method, "params": params });
    stream.write_all(format!("{request}\n").as_bytes())?;

    let mut line = Vec::new();
    let mut buf = [0; 8192];
    loop {
        // A peer that trickles bytes must not restart the clock. Setting it
        // can fail on macOS once the peer has closed; the earlier timeout
        // then stands.
        let _ = stream.set_read_timeout(Some(remaining(deadline)?));
        let n = match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        let newline = buf[..n].iter().position(|byte| *byte == b'\n');
        line.extend_from_slice(&buf[..newline.unwrap_or(n)]);
        if line.len() > MAX_REPLY {
            return Err(Malformed::Oversized.into());
        }
        if newline.is_some() {
            break;
        }
    }
    result_of(&line)
}

/// Connects without blocking: a blocking connect to a daemon that has stopped
/// accepting, its backlog full, never returns. Linux says so with `EAGAIN`,
/// retried until the deadline; macOS refuses at once.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn connect(path: &Path, deadline: Instant) -> Result<Stream> {
    use nix::sys::socket::{self, AddressFamily, SockFlag, SockType, UnixAddr};
    use std::os::fd::AsRawFd;

    #[cfg(target_os = "linux")]
    let flags = SockFlag::SOCK_CLOEXEC;
    #[cfg(target_os = "macos")]
    let flags = SockFlag::empty();
    let address = UnixAddr::new(path).map_err(io::Error::from)?;
    loop {
        remaining(deadline)?;
        let socket = socket::socket(AddressFamily::Unix, SockType::Stream, flags, None)
            .map_err(io::Error::from)?;
        // The copy is close-on-exec, which macOS cannot ask of `socket`.
        let stream = Stream::from(socket.try_clone()?);
        stream.set_nonblocking(true)?;
        match socket::connect(stream.as_raw_fd(), &address) {
            Ok(()) => {
                stream.set_nonblocking(false)?;
                return Ok(stream);
            }
            Err(nix::errno::Errno::EAGAIN) => std::thread::sleep(RETRY.min(remaining(deadline)?)),
            Err(error) => return Err(io::Error::from(error).into()),
        }
    }
}

/// Elsewhere, Windows' named pipe included, the deadline does not bound
/// connecting, and how long it can take there is untested.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn connect(path: &Path, _deadline: Instant) -> Result<Stream> {
    Ok(Stream::connect(path)?)
}

fn remaining(deadline: Instant) -> Result<Duration> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(Error::Deadline);
    }
    Ok(remaining)
}

fn result_of(line: &[u8]) -> Result<Value> {
    let reply = serde_json::from_slice(line).map_err(Malformed::Json)?;
    let Value::Object(mut reply) = reply else {
        return Err(Malformed::NotAnObject.into());
    };
    if let Some(error) = reply.get("error").filter(|error| !error.is_null()) {
        return Err(Error::Daemon {
            code: diagnostic(&error["code"]),
            message: diagnostic(&error["message"]),
        });
    }
    Ok(reply.remove("result").unwrap_or_default())
}

fn diagnostic(value: &Value) -> String {
    let text = match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_DIAGNOSTIC)
        .collect()
}
