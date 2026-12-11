//! `claude`: the Claude Code session of a pane, and the Claude session
//! drawer of the running app. `status` reads the session; `open` shows the
//! drawer.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaudeCommand {
    /// Open the drawer, unless it is open already.
    Open,
    /// The session of `pane`, default the caller's own (`HERDR_PANE_ID`).
    Status { pane: Option<String> },
    /// Live plan, sub-agents, background shells, and changed files for `pane`.
    Activity { pane: Option<String> },
}

pub(super) fn claude(args: &mut Args) -> Result<ClaudeCommand, CliError> {
    // The option first, so its value is never taken for the verb.
    let pane = args.text_option("--pane")?;
    let verb = args.verb();
    let word = match &verb {
        None => "status",
        Some(verb) => verb.to_str().unwrap_or_default(),
    };
    Ok(match word {
        "status" => ClaudeCommand::Status { pane },
        "activity" => ClaudeCommand::Activity { pane },
        "open" if pane.is_none() => ClaudeCommand::Open,
        "open" => {
            return Err(CliError::Unexpected {
                command: args.name(),
                argument: "--pane".into(),
            });
        }
        _ => return Err(unknown("claude", verb.unwrap_or_default())),
    })
}
