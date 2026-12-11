//! `claude`: read the Claude Code session of a pane, or open the Claude
//! session drawer of the running app. Reading prints sizes, token counts and
//! names, with every estimate marked, and starts nothing. Exits 0 with a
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
        ClaudeCommand::Open => ClaudeOp::Open,
        ClaudeCommand::Status { pane } => ClaudeOp::Status { pane },
        ClaudeCommand::Activity { pane } => ClaudeOp::Activity { pane },
    };
    match context.call(Request::Claude, op)? {
        Response::Claude {
            reply: Reply::Opened { already_open },
        } => opened(already_open),
        Response::Claude {
            reply: Reply::Status { status },
        } => Output::data(text::status(&status), &*status),
        Response::Claude {
            reply: Reply::Activity { activity },
        } => {
            let (plan_done, plan_total) = activity.plan_progress();
            let payload = serde_json::json!({
                "plan": activity.plan,
                "sub_agents": activity.sub_agents,
                "shells": activity.shells,
                "changed_files": activity.changed_files,
                "counts": {
                    "plan_done": plan_done,
                    "plan_total": plan_total,
                    "sub_agents": activity.sub_agents.len(),
                    "shells": activity.shells.len(),
                    "changed_files": activity.changed_files.len(),
                },
            });
            let output = Output::data(text::activity(&activity), &payload)?;
            Ok(if activity.is_empty() {
                output.nothing()
            } else {
                output
            })
        }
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
