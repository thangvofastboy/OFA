//! Runs one of the tools' commands with a time limit and a size limit. The
//! arguments are fixed by the caller or checked first; nothing is passed
//! through a shell.

use super::Error;
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(60);
const OUTPUT_LIMIT: u64 = 1024 * 1024;
const ERROR_LIMIT: u64 = 64 * 1024;
/// Characters of the tool's last error line kept for the page.
const DETAIL_LIMIT: usize = 200;

/// What `program` prints on success, read at most [`OUTPUT_LIMIT`] bytes.
pub(super) fn run(program: &'static str, args: &[&str]) -> Result<String, Error> {
    let mut command = Command::new(program);
    crate::login_env::apply(&mut command);
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => Error::Missing(program),
            _ => Error::Spawn { program, source },
        })?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(Error::Failed {
            program,
            code: -1,
            detail: String::new(),
        });
    };
    // Both pipes are drained at once, so a tool filling one cannot stall.
    let reader = std::thread::spawn(move || read_bounded(stdout, OUTPUT_LIMIT));
    let errors = std::thread::spawn(move || read_bounded(stderr, ERROR_LIMIT));
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child
            .try_wait()
            .map_err(|source| Error::Spawn { program, source })?
        {
            Some(status) => {
                let text = reader.join().unwrap_or_default();
                let errors = errors.join().unwrap_or_default();
                return if status.success() {
                    Ok(text)
                } else {
                    Err(Error::Failed {
                        program,
                        code: status.code().unwrap_or(-1),
                        detail: last_line(&errors),
                    })
                };
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Timeout { program });
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn read_bounded(pipe: impl Read, limit: u64) -> String {
    let mut text = String::new();
    let _ = pipe.take(limit).read_to_string(&mut text);
    text
}

/// The last non-empty line of `text`, cut to [`DETAIL_LIMIT`] characters.
pub(super) fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("exited without a message")
        .trim()
        .chars()
        .take(DETAIL_LIMIT)
        .collect()
}
