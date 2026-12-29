//! `pr`, `host`, and `ports`.
use super::{Args, CliError, unknown};
use crate::pull_request::MergeMethod;

/// The longest check name `pr log` sends; GitHub's are far shorter.
const MAX_CHECK_NAME: usize = 256;
/// The longest commit message `git commit` accepts.
pub const MAX_COMMIT_MESSAGE: usize = 4096;
/// The longest PR title `pr create` accepts.
pub const MAX_PR_TITLE: usize = 256;
/// The longest PR body, comment, or review body accepted.
pub const MAX_PR_BODY: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitCommand {
    /// Stage all changes and create a local commit in the caller's checkout.
    Commit { message: String },
    /// Push the current branch's HEAD to origin (confirmed on caller remotely).
    Push,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrReviewKind {
    Approve,
    Changes,
    Comment,
}

impl PrReviewKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "approve" => Some(Self::Approve),
            "changes" | "request-changes" => Some(Self::Changes),
            "comment" => Some(Self::Comment),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn key(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Changes => "changes",
            Self::Comment => "comment",
        }
    }
}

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
    /// Push the branch and open a pull request on GitHub (remote confirm).
    Create {
        title: Option<String>,
        body: String,
    },
    /// Post a conversation comment on the pull request (remote confirm).
    Comment {
        body: String,
    },
    /// Submit a pull request review bound to HEAD (remote confirm).
    Review {
        kind: PrReviewKind,
        body: String,
    },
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

pub(super) fn git(args: &mut Args) -> Result<GitCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Err(CliError::MissingArgument {
            command: "git",
            what: "commit|push",
        });
    };
    Ok(match verb.to_str() {
        Some("commit") => {
            let message = args.words()?.ok_or(CliError::MissingArgument {
                command: "git commit",
                what: "MESSAGE",
            })?;
            let trimmed = message.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_COMMIT_MESSAGE {
                return Err(CliError::InvalidValue("MESSAGE"));
            }
            GitCommand::Commit {
                message: trimmed.to_owned(),
            }
        }
        Some("push") => GitCommand::Push,
        _ => return Err(unknown("git", verb)),
    })
}

pub(super) fn pr(args: &mut Args) -> Result<PrCommand, CliError> {
    let title = args.text_option("--title")?;
    let body = args.text_option("--body")?;
    let Some(verb) = args.verb() else {
        if title.is_some() || body.is_some() {
            return Err(CliError::UnknownOption(
                if title.is_some() { "--title" } else { "--body" }.into(),
            ));
        }
        return Ok(PrCommand::Status);
    };
    let name = verb.to_str();
    if title.is_some() && name != Some("create") {
        return Err(CliError::UnknownOption("--title".into()));
    }
    if body.is_some() && !matches!(name, Some("create" | "review")) {
        return Err(CliError::UnknownOption("--body".into()));
    }
    Ok(match name {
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
        Some("create") => {
            let title = title
                .map(|t| {
                    let trimmed = t.trim().to_owned();
                    (!trimmed.is_empty() && trimmed.chars().count() <= MAX_PR_TITLE)
                        .then_some(trimmed)
                        .ok_or(CliError::InvalidValue("--title"))
                })
                .transpose()?;
            let body = body.unwrap_or_default();
            if body.chars().count() > MAX_PR_BODY {
                return Err(CliError::InvalidValue("--body"));
            }
            PrCommand::Create { title, body }
        }
        Some("comment") => {
            let text = args.words()?.ok_or(CliError::MissingArgument {
                command: "pr comment",
                what: "TEXT",
            })?;
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_PR_BODY {
                return Err(CliError::InvalidValue("TEXT"));
            }
            PrCommand::Comment {
                body: trimmed.to_owned(),
            }
        }
        Some("review") => {
            let kind = args
                .verb()
                .and_then(|word| word.to_str().and_then(PrReviewKind::parse))
                .ok_or(CliError::InvalidValue("approve|changes|comment"))?;
            let body = body.unwrap_or_default();
            if body.chars().count() > MAX_PR_BODY {
                return Err(CliError::InvalidValue("--body"));
            }
            PrCommand::Review { kind, body }
        }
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
