//! `cleanup`: the Clean up drawer of the running app. `open` shows it, which
//! scans; `status` reads it. Ticking, deleting, and confirming happen only
//! in the drawer.
use super::{Args, CliError, MAX_WAIT, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupCommand {
    /// Open the drawer, unless it is open already.
    Open,
    /// The drawer's state, waiting up to `wait` seconds for a scan or removal
    /// to finish.
    Status { wait: u64 },
}

pub(super) fn cleanup(args: &mut Args) -> Result<CleanupCommand, CliError> {
    // The option first, so it is never taken for the verb.
    let wait = args.number("--wait", 0..=MAX_WAIT)?;
    let verb = args.verb();
    let word = match &verb {
        None => "status",
        Some(verb) => verb.to_str().unwrap_or_default(),
    };
    Ok(match word {
        "status" => CleanupCommand::Status {
            wait: wait.unwrap_or(0),
        },
        "open" if wait.is_none() => CleanupCommand::Open,
        "open" => {
            return Err(CliError::Unexpected {
                command: args.name(),
                argument: "--wait".into(),
            });
        }
        _ => return Err(unknown("cleanup", verb.unwrap_or_default())),
    })
}
