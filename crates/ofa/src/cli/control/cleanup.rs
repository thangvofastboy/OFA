//! `cleanup`: the Clean up drawer of the running app. `open` shows it, which
//! scans; `status` reads it. Ticking, deleting, and confirming happen only
//! in the drawer. `auto` reads automatic clean up and `junk` junk process
//! clean up; turning either on or running it stays in Settings.
use super::{Args, CliError, MAX_WAIT, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupCommand {
    /// What automatic clean up is set to and has done.
    Auto,
    /// What junk process clean up is set to and has done; with `list`, what
    /// one look finds.
    Junk { list: bool },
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
        // `auto` and `auto status` read the same; there is nothing else.
        "auto" if wait.is_none() => match args.verb() {
            None => CleanupCommand::Auto,
            Some(verb) if verb == "status" => CleanupCommand::Auto,
            Some(verb) => return Err(unknown("cleanup auto", verb)),
        },
        // `junk` and `junk status` read the same; `--list` adds a look.
        "junk" if wait.is_none() => {
            let list = args.flag("--list");
            match args.verb() {
                None => CleanupCommand::Junk { list },
                Some(verb) if verb == "status" => CleanupCommand::Junk { list },
                Some(verb) => return Err(unknown("cleanup junk", verb)),
            }
        }
        "auto" | "junk" | "open" => {
            return Err(CliError::Unexpected {
                command: args.name(),
                argument: "--wait".into(),
            });
        }
        _ => return Err(unknown("cleanup", verb.unwrap_or_default())),
    })
}
