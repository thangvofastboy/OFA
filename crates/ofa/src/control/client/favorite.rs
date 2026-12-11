//! `favorite`: star or unstar the agent in a pane, or list the starred
//! panes, in the running app. An app that refuses (no agent in the pane, a
//! window of another session) exits as any refusal does; an app older than
//! the command answers `invalid_request` and exits 1.
use super::{Context, Output, unexpected};
use crate::{
    cli::control::FavoriteCommand,
    control::protocol::{
        Request, Response,
        favorite::{FavoriteOp, Reply},
    },
};
use serde_json::json;

pub(super) fn favorite(command: FavoriteCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        FavoriteCommand::Set { favorite, pane } => FavoriteOp::Set { favorite, pane },
        FavoriteCommand::Status => FavoriteOp::Status {},
    };
    match context.call(Request::Favorite, op)? {
        Response::Favorite {
            reply: Reply::Changed { favorite, pane },
        } => {
            let text = if favorite {
                format!("Starred the agent in pane {pane}")
            } else {
                format!("Unstarred the agent in pane {pane}")
            };
            Output::data(text, &json!({ "pane": pane, "favorite": favorite }))
        }
        Response::Favorite {
            reply: Reply::Status { panes },
        } => Output::data(status_text(&panes), &json!({ "panes": panes })),
        response => Err(unexpected(response)),
    }
}

fn status_text(panes: &[String]) -> String {
    if panes.is_empty() {
        "No favorite agents on the window's host".to_owned()
    } else {
        format!("Favorite agents: {}", panes.join(", "))
    }
}

#[cfg(test)]
mod tests;
