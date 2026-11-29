//! Running a program to its end on a worker, bounded in every way a caller
//! cannot see coming: no shell, input through a writer thread so a program
//! that stops reading cannot block the wait, output read up to a cap and the
//! rest drained, a kill at the time limit, and a short grace for the output
//! once the program exits. That grace matters because a program it started
//! in the background (`sh -c 'cmd &'`, psql's `\!`, sqlite3's `.shell`) can
//! hold the pipes open long after. Blocking: call it from a worker.

use std::{
    ffi::OsStr,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// How often a running program is checked on.
const POLL: Duration = Duration::from_millis(25);
/// How long the output may take to arrive once the program has exited. It is
/// already in the pipes then; one still open after this is held by a program
/// it left running.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// What a program printed, and how it ended.
#[derive(Debug)]
pub(crate) struct Output {
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) status: ExitStatus,
    /// Stdout went past the cap and was cut there.
    pub(crate) truncated: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    /// How it ended is kept: an updater that restarts a daemon leaves it
    /// holding the output, yet succeeded.
    #[error("the program finished, but one it started still holds its output")]
    Held { status: ExitStatus },
    /// The `io::Error` is kept whole, so a caller can try another program
    /// on `NotFound`.
    #[error("could not start the program")]
    Spawn(#[source] std::io::Error),
    #[error("the program did not finish in time")]
    TimedOut,
    // keep-sorted end
}

/// Runs `program` with `args` and `env` added to this process's own, feeds it
/// `input`, and waits up to `timeout`. Stdout and stderr are each kept up to
/// `max_output` bytes.
pub(crate) fn run_bounded(
    program: impl AsRef<OsStr>,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    env: impl IntoIterator<Item = (impl AsRef<OsStr>, impl AsRef<OsStr>)>,
    input: &str,
    timeout: Duration,
    max_output: usize,
) -> Result<Output, Error> {
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(env)
        .current_dir(std::env::temp_dir());
    run_command(command, input, timeout, max_output)
}

/// [`run_bounded`] of a `command` whose program, arguments, environment and
/// directory the caller set; its pipes and process group are set here.
pub(crate) fn run_command(
    mut command: Command,
    input: &str,
    timeout: Duration,
    max_output: usize,
) -> Result<Output, Error> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Its own process group, so a timeout ends what it started as well.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(Error::Spawn)?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Spawn(std::io::Error::other("missing pipe")));
    };
    // A writer thread, so a program that stops reading cannot block the wait.
    let input = input.to_owned();
    let writer = thread::spawn(move || stdin.write_all(input.as_bytes()));
    let (sender, receiver) = mpsc::channel();
    for (index, pipe) in [Box::new(stdout) as Box<dyn Read + Send>, Box::new(stderr)]
        .into_iter()
        .enumerate()
    {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let mut pipe = pipe;
            let _ = pipe
                .by_ref()
                .take(max_output as u64 + 1)
                .read_to_end(&mut bytes);
            let _ = sender.send((index, bytes));
            // Drained past the bound, so a chatty program is not stopped by a
            // closed pipe; the time limit still ends it.
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        });
    }
    drop(sender);
    let status = wait(&mut child, timeout, |child| {
        let _ = end(child);
        true
    })?;
    // Not joined: the program is gone, and one it left running could still
    // hold stdin full. The write's result was never used.
    drop(writer);
    let deadline = Instant::now() + DRAIN_GRACE;
    let (mut out, mut err) = (None, None);
    while out.is_none() || err.is_none() {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left) {
            Ok((0, bytes)) => out = Some(bytes),
            Ok((_, bytes)) => err = Some(bytes),
            // shortcut: the reader threads stay blocked until whatever holds
            // the pipes exits; killing a grandchild needs a process group.
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(Error::Held { status }),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let (mut stdout, mut stderr) = (out.unwrap_or_default(), err.unwrap_or_default());
    let truncated = stdout.len() > max_output;
    stdout.truncate(max_output);
    stderr.truncate(max_output);
    Ok(Output {
        stdout,
        stderr,
        status,
        truncated,
    })
}

/// How a program run with no pipe ended.
#[derive(Debug)]
pub(crate) struct Ended {
    pub(crate) status: ExitStatus,
    /// The end of what it complained.
    pub(crate) stderr: Vec<u8>,
}

/// Runs `command` with no pipe at all, so it can never die writing to one
/// that closed with this process (a quit, a restart, a crash): nothing on
/// its input, its output discarded, and its complaints in an unlinked
/// temporary file, whose last `max_stderr` bytes come back. For a program
/// this process may lose the right to end, such as one pkexec runs as root:
/// at `timeout` it is asked to end through `kill` once; when that fails
/// (`EPERM` once it belongs to root) it is waited on to its end, however
/// long, and how it ended is returned.
pub(crate) fn run_unpiped(
    mut command: Command,
    timeout: Duration,
    max_stderr: usize,
    mut kill: impl FnMut(&mut Child) -> std::io::Result<()>,
) -> Result<Ended, Error> {
    let complaints = tempfile::tempfile().map_err(Error::Spawn)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(complaints.try_clone().map_err(Error::Spawn)?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(Error::Spawn)?;
    // The command keeps its own copy of the file's descriptor.
    drop(command);
    let status = wait(&mut child, timeout, |child| kill(child).is_ok())?;
    Ok(Ended {
        status,
        stderr: last_bytes(complaints, max_stderr),
    })
}

/// The last `max` bytes of `file`; what cannot be read is left out.
fn last_bytes(mut file: File, max: usize) -> Vec<u8> {
    let length = file.seek(SeekFrom::End(0)).unwrap_or(0);
    let mut bytes = Vec::new();
    if file
        .seek(SeekFrom::Start(length.saturating_sub(max as u64)))
        .is_ok()
    {
        let _ = file.take(max as u64).read_to_end(&mut bytes);
    }
    bytes
}

/// Waits for `child` to end. At `timeout`, `overdue` is asked once to end
/// it: true when it did, so the run is [`Error::TimedOut`], false to wait on
/// however long. A failed wait leaves neither the program nor anything it
/// started running.
fn wait(
    child: &mut Child,
    timeout: Duration,
    mut overdue: impl FnMut(&mut Child) -> bool,
) -> Result<ExitStatus, Error> {
    let start = Instant::now();
    let mut patient = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if patient || start.elapsed() < timeout => thread::sleep(POLL),
            Ok(None) => {
                if overdue(child) {
                    let _ = child.wait();
                    return Err(Error::TimedOut);
                }
                patient = true;
            }
            Err(source) => {
                let _ = end(child);
                let _ = child.wait();
                return Err(Error::Spawn(source));
            }
        }
    }
}

/// Ends `child` and the process group it leads, which a program this
/// process may no longer signal refuses.
pub(crate) fn end(child: &mut Child) -> std::io::Result<()> {
    kill_group(child);
    child.kill()
}

/// Ends the process group `child` leads. A program that finished but left
/// one holding its output (`Held`) is not ended this way: that may be a
/// daemon an updater restarted on purpose.
fn kill_group(child: &Child) {
    #[cfg(unix)]
    if let Some(pid) = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    #[cfg(windows)]
    let _ = child;
}

/// The most characters of a program's complaint kept for display.
const MAX_COMPLAINT: usize = 400;

/// A program's stderr as one line of display text, without controls, at
/// most [`MAX_COMPLAINT`] characters.
pub(crate) fn complaint(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .split_whitespace()
        .flat_map(|word| std::iter::once(' ').chain(word.chars()))
        .skip(1)
        .filter(|c| !c.is_control())
        .take(MAX_COMPLAINT)
        .collect()
}

#[cfg(test)]
mod tests;
