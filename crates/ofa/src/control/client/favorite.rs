//! Caller side of `ofa favorite [status|on|off]`.

use super::{Context, Output, unexpected};
use crate::{
    cli::control::FavoriteCommand,
    control::protocol::{
        Request, Response,
        favorite::{FavoriteOp, Reply},
    },
};

pub(super) fn favorite(command: FavoriteCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        FavoriteCommand::Status => FavoriteOp::Status {},
        FavoriteCommand::Set { pane, favorite } => FavoriteOp::Set { pane, favorite },
    };
    match context.call(Request::Favorite, op)? {
        Response::Favorite {
            reply: Reply::Status { panes },
        } => {
            let text = if panes.is_empty() {
                "No favorite agents".to_owned()
            } else {
                panes.join("\n")
            };
            Output::data(text, &serde_json::json!({ "panes": panes }))
        }
        Response::Favorite {
            reply: Reply::Changed { pane, favorite },
        } => {
            let text = if favorite {
                format!("Added {pane} to favorites")
            } else {
                format!("Removed {pane} from favorites")
            };
            Output::data(
                text,
                &serde_json::json!({ "pane": pane, "favorite": favorite }),
            )
        }
        response => Err(unexpected(response)),
    }
}
