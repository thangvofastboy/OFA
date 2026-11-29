//! Runs one of the tools' commands with a time limit and a size limit. The
//! arguments are fixed by the caller or checked first; nothing is passed
//! through a shell.

use super::Error;
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(60);
const OUTPUT_LIMIT: u64 = 1024 * 1024;
const ERROR_LIMIT: u64 = 64 * 1024;
/// Characters of the tool's last error line kept for the page.
const DETAIL_LIMIT: usize = 200;

/// Which `CLAUDE_CONFIG_DIR` a command runs with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConfigEnv<'a> {
    /// Whatever the login environment gives it.
    #[default]
    Inherit,
    /// None: Claude Code's default folder, even if the login shell sets one.
    Default,
    Dir(&'a Path),
}

/// Where a command runs: its working folder, and its config folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place<'a> {
    pub(crate) config: ConfigEnv<'a>,
    pub(crate) cwd: Option<&'a Path>,
}

/// Sets `place` on `command`, after the login environment so it wins.
pub(super) fn place(command: &mut Command, place: Place<'_>) {
    if let Some(cwd) = place.cwd {
        command.current_dir(cwd);
    }
    match place.config {
        ConfigEnv::Inherit => {}
        ConfigEnv::Default => {
            command.env_remove("CLAUDE_CONFIG_DIR");
        }
        ConfigEnv::Dir(dir) => {
            command.env("CLAUDE_CONFIG_DIR", dir);
        }
    }
}

/// What `program` prints on success, read at most [`OUTPUT_LIMIT`] bytes.
pub(super) fn run(program: &'static str, args: &[&str]) -> Result<String, Error> {
    run_at(program, args, Place::default())
}

/// [`run`], in `at`.
pub(super) fn run_at(program: &'static str, args: &[&str], at: Place<'_>) -> Result<String, Error> {
    let mut command = Command::new(program);
    crate::login_env::apply(&mut command);
    place(&mut command, at);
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
