//! `cleanup`: open the Clean up drawer of the running app, or read it.
//! Reading prints what the drawer holds and starts nothing. Exits 0 with a
//! report (even one with nothing to clean), 4 while there is none yet, and 1
//! when the scan failed.
mod text;

#[cfg(test)]
mod tests;

use super::{Context, Output, exit, unexpected};
use crate::{
    cleanup::State,
    cli::control::CleanupCommand,
    control::protocol::{
        Request, Response,
        cleanup::{CleanupOp, Reply},
    },
};

pub(super) fn cleanup(command: CleanupCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        CleanupCommand::Open => CleanupOp::Open,
        CleanupCommand::Status { wait } => CleanupOp::Status { wait_seconds: wait },
    };
    match context.call(Request::Cleanup, op)? {
        Response::Cleanup {
            reply: Reply::Opened { already_open },
        } => opened(already_open),
        Response::Cleanup {
            // Whether the drawer is hidden is told from P5.T12 on.
            reply: Reply::Status { state, .. },
        } => status(&state),
        response => Err(unexpected(response)),
    }
}

fn opened(already_open: bool) -> crate::Result<Output> {
    let text = if already_open {
        "The Clean up drawer is open already; left as it is"
    } else {
        "Opened the Clean up drawer, which is scanning"
    };
    Output::data(
        text,
        &serde_json::json!({ "already_open": already_open, "opened": !already_open }),
    )
}

/// The state's output and exit status.
pub(super) fn status(state: &State) -> crate::Result<Output> {
    let mut output = Output::data(text::state(state), state)?;
    match state {
        State::Report { .. } => {}
        State::Failed { .. } => output.status = exit::REFUSED,
        State::Closed
        | State::Removing { .. }
        | State::Scanning { .. }
        | State::Starting { .. } => {
            output = output.nothing();
        }
    }
    Ok(output)
}
