//! The scan of an SSH device: the open pane folders go on stdin, the script
//! runs within bounds on its output, its idle time and its whole time, and
//! its answer is parsed as untrusted. Only a Linux host is scanned.
use super::{
    Error, Item,
    parse::{Parser, Why},
    script, table,
};
use herdr_client::ScriptLimits;
use std::{
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// The most the scan may print: 13 rows of paths are far below it.
pub(super) const MAX_OUTPUT: usize = 256 * 1024;
/// The longest silence: heartbeats come every few seconds while a command runs.
pub(super) const IDLE: Duration = Duration::from_secs(20);
/// The longest a whole scan may take, heartbeats or not.
pub(super) const DEADLINE: Duration = Duration::from_secs(300);
/// The most pane folders sent; more refuses the run rather than leave one
/// unprotected.
const MAX_PANE_FOLDERS: usize = 1024;

/// Runs a script on the device: its text, its stdin, where its stdout
/// goes, its bounds, and the flag that stops it. Production passes
/// `Host::stream`; tests stand in for the host.
pub(crate) type Runner<'a> = dyn FnMut(
        &str,
        &[u8],
        &mut (dyn Write + Send),
        ScriptLimits,
        &AtomicBool,
    ) -> herdr_client::Result<u64>
    + 'a;

/// What an SSH device offered.
#[derive(Debug, Default)]
pub(crate) struct Scanned {
    /// The id the device names itself by; a removal without one is refused.
    pub(crate) device_id: Option<super::parse::DeviceId>,
    /// The daemon its Docker items were found on, which removal pins.
    pub(crate) docker: Option<super::docker::DockerPin>,
    /// Why it has no Docker part although `docker` is installed.
    pub(crate) docker_skipped: Option<super::docker::DockerSkipped>,
    /// Free space in its home folder's file system, when `df` told.
    pub(crate) free_kib: Option<u64>,
    pub(crate) items: Vec<Item>,
    /// Its `ps` could not list processes, so every item is busy; the
    /// drawer says so rather than leave them busy without a reason.
    pub(crate) ps_unsupported: bool,
    /// Rows it found but refused, and why.
    pub(crate) refused: Vec<Refused>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) row: &'static str,
    pub(crate) why: Why,
}

/// Scans the SSH device `host`, with the folders of its open panes in
/// `open`. Blocking for up to [`DEADLINE`]: run it on a thread of its own.
pub(crate) fn scan(
    host: &crate::teleport::Host,
    open: &[impl AsRef<str>],
    cancelled: &AtomicBool,
) -> Result<Scanned, Error> {
    // No test reaches a real SSH device.
    #[cfg(test)]
    if let Some(target) = host.ssh_target() {
        return Err(Error::Unavailable {
            host: target.to_owned(),
        });
    }
    let mut runner =
        |body: &str,
         input: &[u8],
         output: &mut (dyn Write + Send),
         limits: ScriptLimits,
         stop: &AtomicBool| { host.stream(body, input, output, limits, stop) };
    scan_with(&mut runner, open, DEADLINE, cancelled)
}

/// [`scan`] through `run`, stopped after `deadline`.
pub(crate) fn scan_with(
    run: &mut Runner<'_>,
    open: &[impl AsRef<str>],
    deadline: Duration,
    cancelled: &AtomicBool,
) -> Result<Scanned, Error> {
    let input = pane_input(open)?;
    let rows = table::rows();
    let body = script::scan_body(&rows, script::HEARTBEAT_SECS);
    let mut parser = Parser::new(&rows, MAX_OUTPUT);
    let limits = ScriptLimits {
        output: MAX_OUTPUT as u64,
        idle: IDLE,
    };
    let (ran, timed_out) = watched(run, &body, &input, &mut parser, limits, deadline, cancelled);
    if let Err(error) = ran {
        // The parser stopping the script says why better than the broken pipe.
        if parser.failed() {
            return Err(parser
                .finish()
                .err()
                .map_or(Error::Script(error), Error::Output));
        }
        if timed_out {
            return Err(Error::TimedOut);
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        return Err(Error::Script(error));
    }
    let parsed = parser.finish()?;
    if parsed.uname != "Linux" {
        return Err(Error::NotLinux {
            uname: parsed.uname,
        });
    }
    Ok(Scanned {
        device_id: parsed.device_id,
        docker: parsed.docker,
        docker_skipped: parsed.docker_skipped,
        free_kib: parsed.free_kib,
        items: parsed.items,
        ps_unsupported: parsed.ps_unsupported,
        refused: parsed
            .refused
            .into_iter()
            .map(|(row, why)| Refused { row, why })
            .collect(),
    })
}

/// Runs `body` through `run`, stopped on the caller's cancel or at
/// `deadline`, which heartbeats would otherwise put off forever; what the
/// runner returned and whether the deadline stopped it.
pub(super) fn watched(
    run: &mut Runner<'_>,
    body: &str,
    input: &[u8],
    sink: &mut (dyn Write + Send),
    limits: ScriptLimits,
    deadline: Duration,
    cancelled: &AtomicBool,
) -> (herdr_client::Result<u64>, bool) {
    let stop = AtomicBool::new(cancelled.load(Ordering::Relaxed));
    let timed_out = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    let ran = thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            while !done.load(Ordering::Relaxed) {
                if cancelled.load(Ordering::Relaxed) {
                    stop.store(true, Ordering::Relaxed);
                } else if started.elapsed() >= deadline {
                    timed_out.store(true, Ordering::Relaxed);
                    stop.store(true, Ordering::Relaxed);
                }
                thread::sleep(Duration::from_millis(20));
            }
        });
        // Set on drop so the watchdog also ends when the runner panics;
        // otherwise the scope would wait on it forever.
        let _done = SetOnDrop(&done);
        run(body, input, sink, limits, &stop)
    });
    (ran, timed_out.load(Ordering::Relaxed))
}

/// The script's stdin: one `O <folder>` line per open pane. A folder that
/// is not absolute or holds a control character could not be compared
/// safely, so it refuses the whole run.
pub(super) fn pane_input(open: &[impl AsRef<str>]) -> Result<Vec<u8>, Error> {
    if open.len() > MAX_PANE_FOLDERS {
        return Err(Error::UnsafePaneFolder);
    }
    let mut input = Vec::new();
    for folder in open {
        let folder = folder.as_ref();
        if !folder.starts_with('/')
            || folder.len() > super::parse::MAX_FIELD
            || folder.chars().any(char::is_control)
        {
            return Err(Error::UnsafePaneFolder);
        }
        input.extend_from_slice(b"O ");
        input.extend_from_slice(folder.as_bytes());
        input.push(b'\n');
    }
    Ok(input)
}

/// Sets its flag when dropped, unwinding included.
struct SetOnDrop<'a>(&'a AtomicBool);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
