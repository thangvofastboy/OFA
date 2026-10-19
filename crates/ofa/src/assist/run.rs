//! The helper's child process: the user's `claude` command in print mode,
//! with no tools and no saved session, run from a scratch directory so it
//! reads no project files. Its input goes in on stdin, and its output and
//! lifetime are bounded.
use super::{Error, MAX_OUTPUT, Result, TIMEOUT};
use std::{
    ffi::OsStr,
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(50);

/// Runs `model` with `system` as its instructions and `user` as its message,
/// and returns its answer, at most [`MAX_OUTPUT`] bytes. Blocks.
pub(crate) fn run(model: &str, system: &str, user: &str) -> Result<String> {
    run_with("claude", &[], TIMEOUT, model, system, user)
}

/// [`run`] with the program, arguments to put before ours, and the time
/// limit chosen, so a test can stand in for `claude`.
pub(super) fn run_with(
    program: impl AsRef<OsStr>,
    leading: &[&OsStr],
    timeout: Duration,
    model: &str,
    system: &str,
    user: &str,
) -> Result<String> {
    let mut command = Command::new(program);
    command
        .args(leading)
        .args([
            "-p",
            "--model",
            model,
            "--tools",
            "",
            "--no-session-persistence",
        ])
        .args(["--output-format", "text", "--system-prompt", system])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(Error::Spawn)?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Pipe(std::io::Error::other("missing pipe")));
    };
    // A writer thread, so a child that stops reading cannot block the wait.
    let input = user.to_owned();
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
                .take(MAX_OUTPUT as u64 + 1)
                .read_to_end(&mut bytes);
            // Keep draining what is over the bound, so a chatty child is not
            // killed by a closed pipe; the deadline still ends it.
            let _ = sender.send((index, bytes));
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        });
    }
    drop(sender);
    let start = Instant::now();
    let status = loop {
        match child.try_wait().map_err(Error::Pipe)? {
            Some(status) => break status,
            None if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::TimedOut);
            }
            None => thread::sleep(POLL),
        }
    };
    let _ = writer.join();
    let mut out = Vec::new();
    let mut err = Vec::new();
    for (index, bytes) in receiver.iter().take(2) {
        if index == 0 {
            out = bytes;
        } else {
            err = bytes;
        }
    }
    if !status.success() {
        let detail = String::from_utf8_lossy(&err);
        let detail = detail.trim();
        return Err(Error::Failed {
            detail: if detail.is_empty() {
                status.to_string()
            } else {
                super::sanitize(detail, 400).text
            },
        });
    }
    let text = String::from_utf8_lossy(&out);
    let text = super::sanitize(text.trim(), MAX_OUTPUT).text;
    if text.trim().is_empty() {
        return Err(Error::NoAnswer);
    }
    Ok(text)
}
