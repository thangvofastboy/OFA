//! `claude`: the Claude Code session of a pane, and the Claude session
//! drawer of the running app. `status` reads the session, `activity` what
//! it does beside its conversation; `open` shows the drawer.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaudeCommand {
    /// The plan, sub-agents, shells and changed files of `pane`'s session,
    /// default the caller's own.
    Activity { pane: Option<String> },
    /// Open the drawer, unless it is open already.
    Open,
    /// The session of `pane`, default the caller's own (`HERDR_PANE_ID`).
    Status { pane: Option<String> },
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
        "activity" => ClaudeCommand::Activity { pane },
        "status" => ClaudeCommand::Status { pane },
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
