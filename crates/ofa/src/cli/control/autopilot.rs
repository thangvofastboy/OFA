//! `autopilot`: the active company's supervised autopilot. `status` and
//! `queue` are answered here from the company files and the ledger; `stop`
//! asks the running app to turn every autopilot off at once. Approving a
//! proposal happens only in the app.
use super::{Args, CliError, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutopilotCommand {
    /// The active company's mode, waiting proposals, and last plan.
    Status,
    /// The active company's waiting proposals.
    Queue,
    /// Turn every company's autopilot off and clear its waiting proposals.
    Stop,
}

pub(super) fn autopilot(args: &mut Args) -> Result<AutopilotCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(AutopilotCommand::Status);
    };
    Ok(match verb.to_str() {
        Some("status") => AutopilotCommand::Status,
        Some("queue") => AutopilotCommand::Queue,
        Some("stop") => AutopilotCommand::Stop,
        _ => return Err(unknown("autopilot", verb)),
    })
}
