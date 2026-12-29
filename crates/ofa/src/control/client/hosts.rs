//! `pr`, `host`, `ports`, `usage`, and `system`.
mod text;

pub(super) use text::bytes;

#[cfg(test)]
mod tests;

use super::{Context, Output, unexpected};
use crate::{
    cli::control::{GitCommand, HostCommand, PortsCommand, PrCommand},
    control::{
        ErrorCode,
        protocol::{
            Request, Response,
            hosts::{HostOp, Reply},
            work::WorkOp,
        },
    },
};

/// No pull request: said on stderr, exiting [`super::exit::NOTHING`].
fn no_pr(note: Option<String>) -> crate::Result<Output> {
    let text = note.unwrap_or_else(|| "No pull request for this branch".into());
    Ok(Output::data(
        text.clone(),
        &serde_json::json!({ "pr": null, "note": text }),
    )?
    .nothing())
}

pub(super) fn git(command: GitCommand, context: &Context) -> crate::Result<Output> {
    match command {
        GitCommand::Commit { message } => context.act(Request::Work, WorkOp::Commit { message }),
        GitCommand::Push => Err(crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message:
                "Push from OFA's Git dialog, or from a paired device with remote confirm enabled"
                    .into(),
        }),
    }
}

pub(super) fn pr(command: PrCommand, context: &Context) -> crate::Result<Output> {
    let checks = command == PrCommand::Checks;
    let op = match command {
        PrCommand::Status | PrCommand::Checks => HostOp::Pr,
        PrCommand::Comments => HostOp::PrComments,
        PrCommand::Open => HostOp::PrOpen,
        PrCommand::Merge(method) => HostOp::PrMerge { method },
        PrCommand::Queue => HostOp::PrQueue,
        PrCommand::Log(check) => HostOp::PrLog { check },
        PrCommand::Create { .. } | PrCommand::Comment { .. } | PrCommand::Review { .. } => {
            return Err(crate::Error::ControlRejected {
                code: ErrorCode::InvalidRequest,
                message: "Run this from OFA's PR dialog, or from a paired device with remote confirm enabled".into(),
            });
        }
    };
    match context.call(Request::Host, op)? {
        Response::Done { message } => Ok(Output::message(message)),
        Response::Host {
            reply: Reply::Pr { pr: None, note },
        } => no_pr(note),
        Response::Host {
            reply: Reply::Pr { pr: Some(pr), .. },
        } if checks => Output::data(text::checks(&pr.checks), &pr.checks),
        Response::Host {
            reply: Reply::Pr { pr: Some(pr), .. },
        } => Output::data(text::pr(&pr), &pr),
        Response::Host {
            reply:
                Reply::Log {
                    check,
                    excerpt,
                    truncated,
                },
        } => {
            let json =
                serde_json::json!({ "check": check, "excerpt": excerpt, "truncated": truncated });
            Output::data(text::log(&check, &excerpt, truncated), &json)
        }
        Response::Host {
            reply: Reply::Comments { comments },
        } => {
            let output = Output::data(text::comments(&comments), &comments)?;
            Ok(if comments.is_empty() {
                output.nothing()
            } else {
                output
            })
        }
        response => Err(unexpected(response)),
    }
}

pub(super) fn host(command: HostCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        HostCommand::List => HostOp::List,
        HostCommand::Select(id) => HostOp::Select { id },
    };
    match context.call(Request::Host, op)? {
        Response::Done { message } => Ok(Output::message(message)),
        Response::Host {
            reply: Reply::Hosts { hosts },
        } => Output::data(text::hosts(&hosts), &hosts),
        response => Err(unexpected(response)),
    }
}

pub(super) fn ports(command: PortsCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        PortsCommand::List => HostOp::Ports,
        PortsCommand::Forward(port) => HostOp::Forward { port },
        PortsCommand::Unforward(port) => HostOp::Unforward { port },
        PortsCommand::Open(port) => HostOp::OpenPort { port },
    };
    match context.call(Request::Host, op)? {
        Response::Done { message } => Ok(Output::message(message)),
        Response::Host {
            reply: Reply::Ports(ports),
        } => {
            let empty = ports.listening.is_empty() && ports.forwards.is_empty();
            let output = Output::data(text::ports(&ports), &ports)?;
            Ok(if empty { output.nothing() } else { output })
        }
        response => Err(unexpected(response)),
    }
}

pub(super) fn usage(context: &Context) -> crate::Result<Output> {
    match context.call(Request::Host, HostOp::Usage)? {
        Response::Host {
            reply: reply @ Reply::Usage { .. },
        } => {
            let empty = matches!(&reply, Reply::Usage { usage, .. } if usage.is_empty());
            let output = Output::data(text::usage(&reply), &reply)?;
            Ok(if empty { output.nothing() } else { output })
        }
        response => Err(unexpected(response)),
    }
}

pub(super) fn system(context: &Context) -> crate::Result<Output> {
    match context.call(Request::Host, HostOp::System)? {
        Response::Host {
            reply: reply @ Reply::System { .. },
        } => {
            let empty = matches!(&reply, Reply::System { load: None, .. });
            let output = Output::data(text::system(&reply), &reply)?;
            Ok(if empty { output.nothing() } else { output })
        }
        response => Err(unexpected(response)),
    }
}
