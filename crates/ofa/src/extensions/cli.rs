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

/// What `program` prints on success, read at most [`OUTPUT_LIMIT`] bytes.
pub(super) fn run(program: &'static str, args: &[&str]) -> Result<String, Error> {
    let mut command = Command::new(program);
    crate::login_env::apply(&mut command);
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => Error::Missing(program),
            _ => Error::Spawn { program, source },
        })?;
    let Some(mut stdout) = child.stdout.take() else {
        return Err(Error::Failed { program, code: -1 });
    };
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = (&mut stdout).take(OUTPUT_LIMIT).read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child
            .try_wait()
            .map_err(|source| Error::Spawn { program, source })?
        {
            Some(status) => {
                let text = reader.join().unwrap_or_default();
                return if status.success() {
                    Ok(text)
                } else {
                    Err(Error::Failed {
                        program,
                        code: status.code().unwrap_or(-1),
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
