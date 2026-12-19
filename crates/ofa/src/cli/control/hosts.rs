//! `pr`, `host`, and `ports`.
use super::{Args, CliError, unknown};
use crate::pull_request::MergeMethod;

/// The longest check name `pr log` sends; GitHub's are far shorter.
const MAX_CHECK_NAME: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrCommand {
    Status,
    Checks,
    Comments,
    Open,
    /// The end of a failed GitHub Actions check's log: the named check, or
    /// the first failed one with a log.
    Log(Option<String>),
    /// Open the merge dialog, with the method chosen when one is named. The
    /// user confirms there.
    Merge(Option<MergeMethod>),
    /// Open the confirmation that adds it to the merge queue.
    Queue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostCommand {
    List,
    Select(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortsCommand {
    List,
    Forward(u16),
    Unforward(u16),
    Open(u16),
}

pub(super) fn pr(args: &mut Args) -> Result<PrCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(PrCommand::Status);
    };
    Ok(match verb.to_str() {
        Some("status") => PrCommand::Status,
        Some("checks") => PrCommand::Checks,
        Some("comments") => PrCommand::Comments,
        Some("open") => PrCommand::Open,
        Some("log") => PrCommand::Log(
            args.optional_text()?
                .map(|check| {
                    (!check.is_empty() && check.chars().count() <= MAX_CHECK_NAME)
                        .then_some(check)
                        .ok_or(CliError::InvalidValue("CHECK"))
                })
                .transpose()?,
        ),
        Some("merge") => PrCommand::Merge(
            args.option("--method")?
                .map(|method| match method.to_str() {
                    Some("merge") => Ok(MergeMethod::Merge),
                    Some("squash") => Ok(MergeMethod::Squash),
                    Some("rebase") => Ok(MergeMethod::Rebase),
                    _ => Err(CliError::InvalidValue("--method")),
                })
                .transpose()?,
        ),
        Some("queue") => PrCommand::Queue,
        _ => return Err(unknown("pr", verb)),
    })
}

pub(super) fn host(args: &mut Args) -> Result<HostCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(HostCommand::List);
    };
    Ok(match verb.to_str() {
        Some("list") => HostCommand::List,
        Some("select") => HostCommand::Select(args.required_text("HOST")?),
        _ => return Err(unknown("host", verb)),
    })
}

fn port(args: &mut Args) -> Result<u16, CliError> {
    args.required_text("PORT")?
        .parse()
        .ok()
        .filter(|port| *port > 0)
        .ok_or(CliError::InvalidValue("PORT"))
}

pub(super) fn ports(args: &mut Args) -> Result<PortsCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(PortsCommand::List);
    };
    Ok(match verb.to_str() {
        Some("list") => PortsCommand::List,
        Some("forward") => PortsCommand::Forward(port(args)?),
        Some("unforward") => PortsCommand::Unforward(port(args)?),
        Some("open") => PortsCommand::Open(port(args)?),
        _ => return Err(unknown("ports", verb)),
    })
}
