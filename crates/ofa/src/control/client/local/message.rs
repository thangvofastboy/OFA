//! `message send` hands the text to the running app, which asks the user
//! before typing it into the other agent's pane; `message revoke` ends the
//! standing allowances there; `message log` reads the saved log here.
use super::Output;
use crate::{
    agent_message::log::{self, MAX_ENTRIES},
    cli::control::MessageCommand,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
};
use serde_json::json;

/// What `message log` shows without `--limit`.
const DEFAULT_LIMIT: usize = 20;

pub(in crate::control::client) fn message(
    command: MessageCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        MessageCommand::Send { to, text } => {
            context.act(Request::Work, WorkOp::Message { to, text })
        }
        MessageCommand::Revoke => context.act(Request::Work, WorkOp::MessageRevoke),
        MessageCommand::Log { limit } => {
            let limit = limit.unwrap_or(DEFAULT_LIMIT).min(MAX_ENTRIES);
            let saved = log::load();
            let shown: Vec<_> = saved.entries().iter().rev().take(limit).collect();
            let text = if shown.is_empty() {
                "No agent messages yet".to_owned()
            } else {
                shown
                    .iter()
                    .map(|entry| {
                        format!(
                            "{}  {} -> {}  [{}]  {}",
                            entry.at.format("%Y-%m-%d %H:%M:%S"),
                            entry.from.as_deref().unwrap_or("?"),
                            entry.to,
                            entry.outcome.as_str(),
                            entry.text,
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let entries: Vec<_> = shown
                .iter()
                .map(|entry| {
                    json!({
                        "at": entry.at,
                        "from": entry.from,
                        "to": entry.to,
                        "outcome": entry.outcome.as_str(),
                        "text": entry.text,
                        "note": entry.note,
                    })
                })
                .collect();
            Output::data(text, &json!({ "entries": entries }))
        }
    }
}
