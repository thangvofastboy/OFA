//! Runs one of the tools' commands with a time limit and a size limit. The
//! arguments are fixed by the caller or checked first; nothing is passed
//! through a shell.

use super::Error;
use crate::process;
use std::{path::Path, process::Command, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(60);
/// Bytes of each of the tool's outputs kept.
const OUTPUT_LIMIT: usize = 1024 * 1024;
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
    command.args(args);
    outcome(
        program,
        process::run_command(command, "", TIMEOUT, OUTPUT_LIMIT),
    )
}

/// What a run of `program` gives: its output on success, read lossily so a
/// cut or stray byte cannot empty it, else why it failed.
pub(super) fn outcome(
    program: &'static str,
    run: Result<process::Output, process::Error>,
) -> Result<String, Error> {
    let (status, stdout, stderr) = match run {
        Ok(output) => (output.status, output.stdout, output.stderr),
        // Something it started still holds its output, which is lost; how it
        // ended still decides.
        Err(process::Error::Held { status }) => (status, Vec::new(), Vec::new()),
        Err(process::Error::TimedOut) => return Err(Error::Timeout { program }),
        Err(process::Error::Spawn(source)) if source.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::Missing(program));
        }
        Err(process::Error::Spawn(source)) => return Err(Error::Spawn { program, source }),
    };
    if status.success() {
        return Ok(String::from_utf8_lossy(&stdout).into_owned());
    }
    Err(Error::Failed {
        program,
        code: status.code().unwrap_or(-1),
        detail: last_line(&String::from_utf8_lossy(&stderr)),
    })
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
