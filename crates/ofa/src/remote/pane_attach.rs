//! The phone's terminal the way an SSH app shows a shell: OFA attaches to the
//! focused pane's terminal at the phone's grid size, so Herdr resizes that
//! pane while the phone watches and gives the size back once it stops
//! polling. Runs on the HTTP threads, never the UI thread: finding the
//! terminal is a blocking call to the daemon's JSON API.
//!
//! The daemon's output is untrusted. Before it reaches the phone, every OSC,
//! DCS, APC, PM, and SOS string is removed, in its 7-bit (ESC) and 8-bit (C1)
//! forms, so no title, clipboard, link, or graphics command crosses; what
//! remains is cursor movement and color. A string a read cuts off is not
//! sent: the cursor stops before it, so the next read removes it whole.
use super::{api::Failure, terminal::Colors};
use crate::agent_peek::{self, api_socket, call};
use herdr_client::Attach;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// A phone that stops polling for this long gives the pane back.
const IDLE: Duration = Duration::from_secs(10);
const API_WITHIN: Duration = Duration::from_secs(2);
const COLS: std::ops::RangeInclusive<u16> = 20..=300;
/// The longest unfinished string held back for the next read; a longer one is
/// dropped through the end of the read instead, so a string that never ends
/// cannot stall the phone. Its later bytes then arrive as plain text, never as
/// a command, since the introducer is gone.
const MAX_HELD: usize = 64 * 1024;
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
        let (data, used) = untrusted(&chunk.bytes);
        // What was held back is read again next time, from where it starts.
        let next = chunk.next - (chunk.bytes.len() - used) as u64;
        Ok(json!({
            "mode": "stream",
            "cols": size.cols,
            "rows": size.rows,
            "cursor": format!("{}:{}", live.generation, next),
            "reset": reset,
            "data": data,
            "theme": focus.colors.to_json(),
        }))
    }
}

/// Asks the daemon which terminal runs in `pane_id`.
fn terminal_id(client: &Path, pane_id: &str) -> Result<String, Failure> {
    pane_get(client, pane_id)?["terminal_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Failure::Refused("Herdr did not name the pane's terminal".to_owned()))
}

/// The daemon's `pane.get` answer for `pane_id`: the `pane` object, with its
/// terminal and agent session. Blocking, so never on the UI thread.
pub(crate) fn pane_get(client: &Path, pane_id: &str) -> Result<Value, Failure> {
    let mut result = api(client, "pane.get", pane_id)?;
    match result.get_mut("pane").map(Value::take) {
        Some(pane @ Value::Object(_)) => Ok(pane),
        _ => Err(Failure::Refused("Herdr did not find the pane".to_owned())),
    }
}

/// The daemon's `pane.process_info` answer for `pane_id`: the processes in
/// the pane's foreground, each with its name and pid. Blocking, so never on
/// the UI thread.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn pane_processes(client: &Path, pane_id: &str) -> Result<Value, Failure> {
    let mut result = api(client, "pane.process_info", pane_id)?;
    match result.get_mut("process_info").map(Value::take) {
        Some(info @ Value::Object(_)) => Ok(info),
        _ => Err(Failure::Refused(
            "Herdr did not describe the pane's processes".to_owned(),
        )),
    }
}

/// What the pane's `claude` processes say of their config folder: only
/// Linux shows another process's environment. Blocking, so never on the UI
/// thread.
#[cfg(target_os = "linux")]
pub(crate) fn pane_process_config(
    client: &Path,
    pane_id: &str,
) -> Option<crate::claude_session::environ::ProcessConfig> {
    let processes = pane_processes(client, pane_id).ok()?;
    crate::claude_session::gather::process_config(&processes, crate::claude_session::environ::read)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn pane_process_config(
    _: &Path,
    _: &str,
) -> Option<crate::claude_session::environ::ProcessConfig> {
    None
}

/// One request of the daemon's JSON API about `pane_id`, and its `result`.
fn api(client: &Path, method: &str, pane_id: &str) -> Result<Value, Failure> {
    let asked = api_socket(client).and_then(|api| {
        let params = json!({ "pane_id": pane_id });
        call(&api, method, params, Instant::now() + API_WITHIN)
    });
    match asked {
        // The callers word what the daemon would not describe.
        Err(agent_peek::Error::Daemon { .. }) => Ok(Value::Null),
        asked => asked.map_err(|error| Failure::Refused(error.to_string())),
    }
}

/// The daemon's output without its string commands (see the module notes),
/// as text, and how many bytes of `bytes` that covers. An unfinished string, a
/// lone ESC, or a character cut in half at the end is left for the next read.
pub(super) fn untrusted(bytes: &[u8]) -> (String, usize) {
    let mut out = Vec::with_capacity(bytes.len());
    let mut used = bytes.len();
    let mut plain_to_end = false;
    // Plain bytes kept since the last removed string: only those may be
    // handed back as a character cut in half.
    let mut plain_run = 0;
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let opens = match (bytes[i], bytes.get(i + 1)) {
            (0x1b | 0xc2, None) => {
                used = start;
                break;
            }
            (0x1b, Some(b']' | b'P' | b'_' | b'^' | b'X')) => true,
            // U+0090 DCS, U+0098 SOS, U+009D OSC, U+009E PM, U+009F APC.
            (0xc2, Some(0x90 | 0x98 | 0x9d | 0x9e | 0x9f)) => true,
            _ => false,
        };
        if !opens {
            out.push(bytes[i]);
            i += 1;
            plain_run += 1;
            plain_to_end = i == bytes.len();
            continue;
        }
        // A lone ESC or C1 lead kept just before a string would join what
        // follows the string once it is gone, and form a command after all.
        while out.last().is_some_and(|byte| matches!(byte, 0x1b | 0xc2)) {
            out.pop();
        }
        plain_run = 0;
        plain_to_end = false;
        i += 2;
        let mut ended = false;
        while i < bytes.len() {
            match (bytes[i], bytes.get(i + 1)) {
                (0x07, _) => i += 1,
                (0x1b, Some(b'\\')) | (0xc2, Some(0x9c)) => i += 2,
                _ => {
                    i += 1;
                    continue;
                }
            }
            ended = true;
            break;
        }
        if !ended && bytes.len() - start <= MAX_HELD {
            used = start;
            break;
        }
    }
    if plain_to_end {
        let cut = incomplete_tail(&out).min(plain_run);
        out.truncate(out.len() - cut);
        used -= cut;
    }
    (String::from_utf8_lossy(&out).into_owned(), used)
}

/// How many bytes at the end of `bytes` start a UTF-8 character they do not
/// finish.
fn incomplete_tail(bytes: &[u8]) -> usize {
    let tail = bytes.len().min(3);
    for back in 1..=tail {
        let byte = bytes[bytes.len() - back];
        if byte & 0xc0 == 0x80 {
            continue;
        }
        let needed = match byte {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => return 0,
        };
        return if back < needed { back } else { 0 };
    }
    0
}
