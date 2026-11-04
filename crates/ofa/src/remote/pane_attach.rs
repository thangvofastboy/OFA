//! The phone's terminal the way an SSH app shows a shell: OFA attaches to the
//! focused pane's terminal at the phone's grid size, so Herdr resizes that
//! pane while the phone watches and gives the size back once it stops
//! polling. Runs on the HTTP threads, never the UI thread: finding the
//! terminal is a blocking call to the daemon's JSON API.
//!
//! The daemon's output is untrusted. Before it reaches the phone, every OSC,
//! DCS, APC, PM, and SOS string is removed, so no title, clipboard, link, or
//! graphics command crosses; what remains is cursor movement and color.
use super::{api::Failure, terminal::Colors};
use herdr_client::{Attach, Stream};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

/// A phone that stops polling for this long gives the pane back.
const IDLE: Duration = Duration::from_secs(10);
const API_WITHIN: Duration = Duration::from_secs(2);
const MAX_API_REPLY: usize = 64 * 1024;
const COLS: std::ops::RangeInclusive<u16> = 20..=300;
const ROWS: std::ops::RangeInclusive<u16> = 5..=200;

/// What the UI thread knows about the focused pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Attachable {
    pub(crate) colors: Colors,
    pub(crate) pane_id: String,
    /// The daemon's client socket.
    pub(crate) socket: PathBuf,
}

/// A grid the phone asks for, as `COLSxROWS`, within sane bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Size {
    pub(crate) cols: u16,
    pub(crate) rows: u16,
}

impl Size {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (cols, rows) = text.split_once('x')?;
        let size = Self {
            cols: cols.parse().ok()?,
            rows: rows.parse().ok()?,
        };
        (COLS.contains(&size.cols) && ROWS.contains(&size.rows)).then_some(size)
    }
}

#[derive(Debug)]
struct Live {
    attach: Attach,
    generation: u64,
    pane_id: String,
}

/// The one attach the phones share.
#[derive(Debug, Default)]
pub(crate) struct Attaches {
    live: Mutex<(u64, Option<Live>)>,
}

impl Attaches {
    /// The output since `cursor` (`GENERATION:OFFSET` from the last answer).
    /// A new pane, a lost step, or an ended attach starts a fresh attach, and
    /// the answer says `reset` so the phone clears its screen first.
    pub(crate) fn serve(
        &self,
        focus: Attachable,
        size: Size,
        cursor: Option<&str>,
    ) -> Result<Value, Failure> {
        let (generation, offset) = cursor
            .and_then(|cursor| cursor.split_once(':'))
            .and_then(|(generation, offset)| Some((generation.parse().ok()?, offset.parse().ok()?)))
            .unwrap_or((0, 0));
        let mut guard = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let (counter, live) = &mut *guard;
        let current = live.as_ref().filter(|live| {
            live.pane_id == focus.pane_id && live.generation == generation && !live.attach.ended()
        });
        let (reset, chunk) = match current.and_then(|live| live.attach.read(offset)) {
            Some(chunk) => (false, chunk),
            None => {
                // The old attach goes first, so its size is not held meanwhile.
                *live = None;
                let terminal = terminal_id(&focus.socket, &focus.pane_id)?;
                let attach = Attach::start(focus.socket, terminal, (size.cols, size.rows), IDLE)
                    .map_err(|error| Failure::Refused(error.to_string()))?;
                *counter += 1;
                let chunk = attach.read(0).unwrap_or_default();
                *live = Some(Live {
                    attach,
                    generation: *counter,
                    pane_id: focus.pane_id,
                });
                (true, chunk)
            }
        };
        let Some(live) = live.as_ref() else {
            return Err(Failure::Unavailable);
        };
        live.attach.resize(size.cols, size.rows);
        Ok(json!({
            "mode": "stream",
            "cols": size.cols,
            "rows": size.rows,
            "cursor": format!("{}:{}", live.generation, chunk.next),
            "reset": reset,
            "data": untrusted(&chunk.bytes),
            "theme": focus.colors.to_json(),
        }))
    }
}

/// The JSON API socket beside a client socket: `herdr.sock` for
/// `herdr-client.sock`, as herdr-client's discovery names them.
pub(super) fn api_socket(client: &Path) -> Option<PathBuf> {
    let name = client.file_name()?.to_str()?;
    Some(client.with_file_name(format!("{}.sock", name.strip_suffix("-client.sock")?)))
}

/// Asks the daemon which terminal runs in `pane_id`.
fn terminal_id(client: &Path, pane_id: &str) -> Result<String, Failure> {
    let refused = |text: &str| Failure::Refused(text.to_owned());
    let api = api_socket(client).ok_or_else(|| refused("Herdr's API socket is unknown"))?;
    let ask = || -> std::io::Result<Vec<u8>> {
        let mut stream = Stream::connect(&api)?;
        stream.set_read_timeout(Some(API_WITHIN))?;
        stream.set_write_timeout(Some(API_WITHIN))?;
        let request =
            json!({ "id": "ofa:remote", "method": "pane.get", "params": { "pane_id": pane_id } });
        stream.write_all(format!("{request}\n").as_bytes())?;
        let mut reply = Vec::new();
        let mut buf = [0; 8192];
        while !reply.contains(&b'\n') && reply.len() < MAX_API_REPLY {
            let n = stream.read(&mut buf)?;
            if n == 0 {
                break;
            }
            reply.extend_from_slice(&buf[..n]);
        }
        Ok(reply)
    };
    let reply = ask().map_err(|_| refused("Herdr's API did not answer"))?;
    let reply: Value =
        serde_json::from_slice(reply.split(|b| *b == b'\n').next().unwrap_or_default())
            .map_err(|_| refused("Herdr's API answered something else"))?;
    reply["result"]["pane"]["terminal_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| refused("Herdr did not name the pane's terminal"))
}

/// The daemon's output without its string commands (see the module notes),
/// as text. A string cut off at the end of a frame is dropped too.
pub(super) fn untrusted(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let starts_string = bytes[i] == 0x1b
            && bytes
                .get(i + 1)
                .is_some_and(|next| matches!(next, b']' | b'P' | b'_' | b'^' | b'X'));
        if !starts_string {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 2;
        while i < bytes.len() {
            if bytes[i] == 0x07 {
                i += 1;
                break;
            }
            if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'\\') {
                i += 2;
                break;
            }
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
