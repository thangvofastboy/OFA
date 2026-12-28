//! `cleanup`: open the Clean up drawer of the running app, or read it.
//! Reading prints what the drawer holds and starts nothing. Exits 0 with a
//! report (even one with nothing to clean), 4 while there is none yet, and 1
//! when the scan failed. `cleanup auto` reads automatic clean up and
//! `cleanup junk` junk process clean up; both exit 0.
mod auto;
mod junk;
mod text;

#[cfg(test)]
mod tests;

use super::{Context, Output, exit, unexpected};
use crate::{
    cleanup::State,
    cli::control::CleanupCommand,
    control::protocol::{
        Request, Response,
        cleanup::{AutoStatus, CleanupOp, Reply},
    },
};

pub(super) fn cleanup(command: CleanupCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        CleanupCommand::Auto => CleanupOp::Auto {},
        CleanupCommand::Junk { list } => CleanupOp::Junk { list },
        CleanupCommand::Open => CleanupOp::Open,
        CleanupCommand::Status { wait } => CleanupOp::Status { wait_seconds: wait },
    };
    match context.call(Request::Cleanup, op)? {
        Response::Cleanup {
            reply: Reply::Auto { status },
        } => auto_status(&status),
        Response::Cleanup {
            reply: Reply::Junk { status },
        } => Output::data(junk::text(&status), &status),
        Response::Cleanup {
            reply: Reply::Opened { already_open },
        } => opened(already_open),
        Response::Cleanup {
            reply:
                Reply::Status {
                    hidden,
                    host,
                    state,
                },
        } => shown_status(&state, hidden, host.as_deref()),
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

/// Automatic clean up's output: a read that always succeeds.
fn auto_status(status: &AutoStatus) -> crate::Result<Output> {
    Output::data(auto::text(status), status)
}

/// [`status`], naming the SSH device the scan ran on (`"host"` beside the
/// state, absent for this machine) and saying when the drawer is hidden
/// while its run goes on (`"hidden": true`). An older app sends neither.
fn shown_status(state: &State, hidden: bool, host: Option<&str>) -> crate::Result<Output> {
    let mut output = status(state)?;
    if let Some(host) = host {
        output.text = text::on_device(state, host);
        if let serde_json::Value::Object(fields) = &mut output.json {
            fields.insert("host".into(), host.into());
        }
    }
    if hidden {
        output
            .text
            .push_str("\nThe drawer is hidden; what it runs goes on.");
        if let serde_json::Value::Object(fields) = &mut output.json {
            fields.insert("hidden".into(), true.into());
        }
    }
    Ok(output)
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
