//! A raw attach to one terminal, the way `herdr terminal attach` and an SSH
//! client see a shell: while attached, the daemon sizes that terminal to this
//! client's grid and streams its output as ANSI; when the attach ends, the
//! other clients get their size back. All I/O runs on a worker thread; the
//! caller only sets the size and takes the bytes, so it never blocks on the
//! socket. Dropping an [`Attach`] stops the worker without joining it.

use crate::{
    Result,
    frame::FrameReader,
    limits::{POLL, TIMEOUT},
    protocol::{ClientMessage, MAX_FRAME_SIZE, ServerMessage, write_message},
    transport::Stream,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// The raw terminal protocol version Herdr's own `terminal attach` speaks.
const VERSION: u32 = 22;
/// Output kept for a reader that has not caught up. Past it the attach ends,
/// and the caller attaches again for a fresh full repaint.
const MAX_PENDING: usize = 1024 * 1024;
/// The cell size reported to the daemon; it only scales pixel mouse reports,
/// which this client does not ask for.
const CELL: (u32, u32) = (8, 16);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the terminal output was not read in time")]
    Behind,
    #[error("Herdr did not greet the terminal attach")]
    NoWelcome,
    /// The daemon's own reason, a diagnostic payload.
    #[error("Herdr refused the terminal attach: {0}")]
    Refused(String),
}

/// Output since the reader's last read, and the offset to read from next.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    pub bytes: Vec<u8>,
    pub next: u64,
}

#[derive(Debug)]
struct Shared {
    /// Output from `start` on that the reader has not acknowledged.
    bytes: Vec<u8>,
    ended: bool,
    last_read: Instant,
    size: (u16, u16),
    start: u64,
}

/// One live attach. See the module documentation.
#[derive(Debug)]
pub struct Attach {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Attach {
    /// Attaches to `terminal_id` through the daemon's client `socket` at
    /// `cols` x `rows`. Returns at once; a failure shows as [`Attach::ended`].
    /// The attach ends by itself once nothing reads for `idle`.
    pub fn start(
        socket: PathBuf,
        terminal_id: String,
        (cols, rows): (u16, u16),
        idle: Duration,
    ) -> Result<Self> {
        let shared = Arc::new(Mutex::new(Shared {
            bytes: Vec::new(),
            ended: false,
            last_read: Instant::now(),
            size: (cols, rows),
            start: 0,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (worker, halt) = (shared.clone(), stop.clone());
        thread::Builder::new()
            .name("herdr-attach".into())
            .spawn(move || {
                if let Err(error) = run(&socket, terminal_id, &worker, &halt, idle) {
                    tracing::warn!(%error, "terminal attach ended");
                }
                lock(&worker).ended = true;
            })?;
        Ok(Self { shared, stop })
    }

    /// Asks for a new grid size; the worker sends it on its next turn.
    pub fn resize(&self, cols: u16, rows: u16) {
        lock(&self.shared).size = (cols, rows);
    }

    /// Whether the worker has stopped, by failure, idleness, or the daemon.
    pub fn ended(&self) -> bool {
        lock(&self.shared).ended
    }

    /// The output from `from` on, or `None` when `from` is not an offset this
    /// attach can continue from. Reading acknowledges everything before `from`.
    // ponytail: one reader per attach; a second one makes the first fall out
    // of step. Keep a cursor per reader if several phones must watch at once.
    pub fn read(&self, from: u64) -> Option<Chunk> {
        let mut shared = lock(&self.shared);
        shared.last_read = Instant::now();
        let end = shared.start + shared.bytes.len() as u64;
        if from < shared.start || from > end {
            return None;
        }
        let seen = usize::try_from(from - shared.start).ok()?;
        shared.bytes.drain(..seen);
        shared.start = from;
        Some(Chunk {
            bytes: shared.bytes.clone(),
            next: end,
        })
    }
}

impl Drop for Attach {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn run(
    socket: &Path,
    terminal_id: String,
    shared: &Mutex<Shared>,
    stop: &AtomicBool,
    idle: Duration,
) -> Result<()> {
    let mut stream = Stream::connect(socket)?;
    stream.set_read_timeout(Some(POLL))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut size = lock(shared).size;
    write_message(
        &mut stream,
        &ClientMessage::TerminalHello {
            version: VERSION,
            cols: size.0,
            rows: size.1,
            cell_width_px: CELL.0,
            cell_height_px: CELL.1,
            pixel_mouse: false,
        },
        MAX_FRAME_SIZE,
    )?;
    let mut reader = FrameReader::new();
    let greeted_by = Instant::now() + TIMEOUT;
    loop {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        if Instant::now() > greeted_by {
            return Err(Error::NoWelcome.into());
        }
        match reader.poll(&mut stream)? {
            Some(ServerMessage::Welcome {
                error: Some(why), ..
            }) => {
                return Err(Error::Refused(why).into());
            }
            Some(ServerMessage::Welcome { .. }) => break,
            Some(_) => return Err(Error::NoWelcome.into()),
            None => {}
        }
    }
    write_message(
        &mut stream,
        &ClientMessage::AttachTerminal {
            terminal_id,
            takeover: false,
        },
        MAX_FRAME_SIZE,
    )?;
    while !stop.load(Ordering::Acquire) {
        let (wanted, quiet) = {
            let shared = lock(shared);
            (shared.size, shared.last_read.elapsed() > idle)
        };
        if quiet {
            break;
        }
        if wanted != size {
            size = wanted;
            write_message(
                &mut stream,
                &ClientMessage::Resize {
                    cols: size.0,
                    rows: size.1,
                    cell_width_px: CELL.0,
                    cell_height_px: CELL.1,
                    pixel_mouse: false,
                },
                MAX_FRAME_SIZE,
            )?;
        }
        match reader.poll_batch(&mut stream)? {
            Some(ServerMessage::Terminal(frame)) => {
                push(&mut lock(shared), frame.full, &frame.bytes)?;
            }
            Some(ServerMessage::ServerShutdown { .. }) => return Ok(()),
            _ => {}
        }
    }
    // Best effort: closing the socket detaches as well.
    let _ = write_message(&mut stream, &ClientMessage::Detach, MAX_FRAME_SIZE);
    Ok(())
}

/// Adds a frame. A full frame repaints everything, so what came before it is
/// dropped, and a reader still behind it falls out of step.
fn push(shared: &mut Shared, full: bool, bytes: &[u8]) -> Result<()> {
    if full {
        shared.start += shared.bytes.len() as u64;
        shared.bytes.clear();
    }
    if shared.bytes.len() + bytes.len() > MAX_PENDING {
        return Err(Error::Behind.into());
    }
    shared.bytes.extend_from_slice(bytes);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
