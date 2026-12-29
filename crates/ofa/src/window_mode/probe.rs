//! Checks that a display answers before the app switches to it. gpui's
//! Wayland attach has no timeout, so a compositor that accepts and never
//! answers would block the UI thread, and the remote pump with it. The probe
//! runs on a thread of its own and is given up on at its deadline.
use super::Session;
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

/// How long a display has to answer.
pub(crate) const DEADLINE: Duration = Duration::from_secs(5);

/// The most messages read while waiting for the Wayland sync's answer.
const MAX_MESSAGES: usize = 64;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    // keep-sorted start
    #[error("Could not reach the display at {path}")]
    Connect {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("The display at {path} answered with something else")]
    Garbled { path: PathBuf },
    #[error("The display at {path} stopped answering")]
    NoAnswer {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("The session names no display")]
    NoDisplay,
    #[error("WAYLAND_DISPLAY names no path and XDG_RUNTIME_DIR is not set")]
    NoRuntimeDir,
    #[error("Could not start the display check")]
    Spawn(#[source] io::Error),
    #[error("The display did not answer within {secs} s")]
    Timeout { secs: u64 },
    #[error("DISPLAY {display} is not a display on this computer")]
    Unsupported { display: String },
    // keep-sorted end
}

/// The display a session names, the way gpui picks it: Wayland whenever
/// `WAYLAND_DISPLAY` is set, X11 otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Wayland(PathBuf),
    X11(PathBuf),
}

impl Target {
    pub(crate) fn of(session: &Session) -> Result<Self, Error> {
        if let Some(name) = session.wayland.as_deref() {
            let name = Path::new(name);
            if name.is_absolute() {
                return Ok(Self::Wayland(name.to_owned()));
            }
            let dir = session.runtime_dir.as_ref().ok_or(Error::NoRuntimeDir)?;
            return Ok(Self::Wayland(dir.join(name)));
        }
        let display = session.display.as_deref().ok_or(Error::NoDisplay)?;
        let unsupported = || Error::Unsupported {
            display: display.to_owned(),
        };
        // `:N`, `:N.S` and `unix:N` are this computer's; a host name is not.
        let (host, rest) = display.split_once(':').ok_or_else(unsupported)?;
        if !(host.is_empty() || host == "unix") {
            return Err(unsupported());
        }
        let number = rest.split('.').next().unwrap_or_default();
        if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
            return Err(unsupported());
        }
        Ok(Self::X11(PathBuf::from(format!(
            "/tmp/.X11-unix/X{number}"
        ))))
    }

    fn path(&self) -> &Path {
        match self {
            Self::Wayland(path) | Self::X11(path) => path,
        }
    }

    /// Asks the display one question and waits at most `deadline` for it.
    fn answer(&self, deadline: Duration) -> Result<(), Error> {
        let path = self.path();
        let mut stream = UnixStream::connect(path).map_err(|source| Error::Connect {
            path: path.to_owned(),
            source,
        })?;
        let no_answer = |source| Error::NoAnswer {
            path: path.to_owned(),
            source,
        };
        stream.set_read_timeout(Some(deadline)).map_err(no_answer)?;
        stream
            .set_write_timeout(Some(deadline))
            .map_err(no_answer)?;
        match self {
            Self::Wayland(_) => wayland_sync(&mut stream, path, Instant::now() + deadline),
            Self::X11(_) => x11_setup(&mut stream, path),
        }
    }
}

/// `wl_display.sync` (object 1, opcode 0, new callback 2), then reads until
/// `wl_callback.done` on object 2.
fn wayland_sync(stream: &mut UnixStream, path: &Path, until: Instant) -> Result<(), Error> {
    let no_answer = |source| Error::NoAnswer {
        path: path.to_owned(),
        source,
    };
    let garbled = || Error::Garbled {
        path: path.to_owned(),
    };
    let mut request = Vec::with_capacity(12);
    for word in [1u32, 12 << 16, 2] {
        request.extend_from_slice(&word.to_le_bytes());
    }
    stream.write_all(&request).map_err(no_answer)?;
    for _ in 0..MAX_MESSAGES {
        if Instant::now() >= until {
            return Err(no_answer(io::ErrorKind::TimedOut.into()));
        }
        let mut header = [0u8; 8];
        stream.read_exact(&mut header).map_err(no_answer)?;
        let object = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let word = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let (size, opcode) = ((word >> 16) as usize, word & 0xffff);
        if size < 8 || size % 4 != 0 {
            return Err(garbled());
        }
        let mut body = vec![0u8; size - 8];
        stream.read_exact(&mut body).map_err(no_answer)?;
        match (object, opcode) {
            (2, 0) => return Ok(()),
            // `wl_display.error`: the compositor refused the request.
            (1, 0) => return Err(garbled()),
            _ => {}
        }
    }
    Err(garbled())
}

/// The X11 connection setup with no authorization. Any of its three
/// answers (failed, success, authenticate) shows the server answers.
fn x11_setup(stream: &mut UnixStream, path: &Path) -> Result<(), Error> {
    let no_answer = |source| Error::NoAnswer {
        path: path.to_owned(),
        source,
    };
    // Little-endian, protocol 11.0, no authorization name or data.
    let setup = [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    stream.write_all(&setup).map_err(no_answer)?;
    let mut status = [0u8; 1];
    stream.read_exact(&mut status).map_err(no_answer)?;
    match status[0] {
        0..=2 => Ok(()),
        _ => Err(Error::Garbled {
            path: path.to_owned(),
        }),
    }
}

/// Whether `session`'s display answers within `deadline`, asked on a thread
/// of its own so a display that never answers cannot hold the caller.
pub(crate) fn probe(session: &Session, deadline: Duration) -> Result<(), Error> {
    let target = Target::of(session)?;
    let (answered, answer) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("ofa-display-probe".to_owned())
        .spawn(move || {
            let _ = answered.send(target.answer(deadline));
        })
        .map_err(Error::Spawn)?;
    answer
        .recv_timeout(deadline + Duration::from_millis(250))
        .unwrap_or(Err(Error::Timeout {
            secs: deadline.as_secs(),
        }))
}
