//! `message send`: hands the text to the running app, which asks the user
//! before typing it into the other agent's pane.
use super::Output;
use crate::{
    cli::control::MessageCommand,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
};

pub(in crate::control::client) fn message(
    command: MessageCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        MessageCommand::Send { to, text } => {
            context.act(Request::Work, WorkOp::Message { to, text })
        }
    }
}
