//! `claude`: read the Claude Code session of a pane or what it does beside
//! its conversation, or open the Claude session drawer of the running app.
//! Reading prints sizes, token counts, names and clipped activity labels,
//! with every estimate marked, and starts nothing. Exits 0 with a
//! report; an app that refuses (no Claude session in the pane, a window of
//! another computer, no drawer yet) exits as any refusal does.
mod text;

#[cfg(test)]
mod tests;

use super::{Context, Output, unexpected};
use crate::{
    cli::control::ClaudeCommand,
    control::protocol::{
        Request, Response,
        claude::{ClaudeOp, Reply},
    },
};

pub(super) fn claude(command: ClaudeCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        ClaudeCommand::Activity { pane } => ClaudeOp::Activity { pane },
        ClaudeCommand::Open => ClaudeOp::Open,
        ClaudeCommand::Status { pane } => ClaudeOp::Status { pane },
    };
    match context.call(Request::Claude, op)? {
        Response::Claude {
            reply: Reply::Activity { activity },
        } => Output::data(text::activity(&activity), &*activity),
        Response::Claude {
            reply: Reply::Opened { already_open },
        } => opened(already_open),
        Response::Claude {
            reply: Reply::Status { status },
        } => Output::data(text::status(&status), &*status),
        response => Err(unexpected(response)),
    }
}

fn opened(already_open: bool) -> crate::Result<Output> {
    let text = if already_open {
        "The Claude session drawer is open already; left as it is"
    } else {
        "Opened the Claude session drawer"
    };
    Output::data(
        text,
        &serde_json::json!({ "already_open": already_open, "opened": !already_open }),
    )
}
