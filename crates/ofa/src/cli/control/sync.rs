//! `sync`: the company files and Supabase. `status` says whether it is set
//! up, answered here without touching the network; `open` opens the app's own
//! window, where a push or pull is confirmed. No command sends or writes.
use super::{Args, CliError, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncCommand {
    Open,
    Status,
}

pub(super) fn sync(args: &mut Args) -> Result<SyncCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(SyncCommand::Status);
    };
    Ok(match verb.to_str() {
        Some("status") => SyncCommand::Status,
        Some("open") => SyncCommand::Open,
        _ => return Err(unknown("sync", verb)),
    })
}
