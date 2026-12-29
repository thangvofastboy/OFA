//! `task`: the agent dispatch hub. `start` and `cancel` ask the user in the
//! app's own dialog; `open` shows the Tasks tab; `spawn`, `report` and `wait`
//! act for the task whose agent runs in the caller's pane; `list` and `show`
//! read OFA's ledger here.
use super::{Args, CliError, MAX_WAIT, unknown};
use crate::{control::LimitsDraft, ledger::ReportStatus};
use std::{ffi::OsString, path::PathBuf};

/// The largest budget `--limit budget_usd=` takes, in US dollars.
const MAX_BUDGET_USD: f64 = 1_000_000.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskCommand {
    Cancel {
        id: i64,
    },
    /// The newest roots, or root `root`'s whole tree.
    List {
        root: Option<i64>,
    },
    /// The Tasks tab of the caller's workspace, on task `id` when given.
    Open {
        id: Option<i64>,
    },
    Report {
        allow_dirty: bool,
        cancel_children: bool,
        status: ReportStatus,
        text: ReportText,
    },
    Show {
        id: i64,
    },
    Spawn {
        after: Option<i64>,
        effort: Option<String>,
        kind: Option<String>,
        model: Option<String>,
        /// A claude-swap profile name; the app checks it.
        profile: Option<String>,
        prompt: String,
        role: Option<String>,
    },
    Start {
        effort: Option<String>,
        goal: String,
        kind: Option<String>,
        limits: LimitsDraft,
        model: Option<String>,
        /// The supervisor's claude-swap profile, or `auto`.
        profile: Option<String>,
        /// A checkout of the repository; the caller's own workspace's
        /// when absent.
        repo: Option<PathBuf>,
    },
    /// Clean up merged, clean worktrees of root task `id`'s tree.
    Tidy {
        id: i64,
    },
    /// Task `id`, or any sub-task, ending; waits up to `wait` seconds.
    Wait {
        id: Option<i64>,
        wait: u64,
    },
}

/// A report's text: given, or read from a file by the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportText {
    File(PathBuf),
    Text(String),
}

pub(super) fn task(args: &mut Args) -> Result<TaskCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Err(CliError::MissingArgument {
            command: "task",
            what: "start, spawn, report, list, show, open, wait or cancel",
        });
    };
    Ok(match verb.to_str() {
        Some("cancel") => TaskCommand::Cancel { id: id(args)? },
        Some("list") => TaskCommand::List {
            root: args.number("--root", 1..=i64::MAX)?,
        },
        Some("open") => TaskCommand::Open {
            id: args.positional().map(parse_id).transpose()?,
        },
        Some("report") => report(args)?,
        Some("show") => TaskCommand::Show { id: id(args)? },
        Some("tidy") => TaskCommand::Tidy { id: id(args)? },
        Some("spawn") => TaskCommand::Spawn {
            after: args.number("--after", 1..=i64::MAX)?,
            effort: args.text_option("--effort")?,
            kind: args.text_option("--kind")?,
            model: args.text_option("--model")?,
            profile: args.text_option("--profile")?,
            role: args.text_option("--role")?,
            prompt: args.words()?.ok_or(CliError::MissingArgument {
                command: "task",
                what: "PROMPT",
            })?,
        },
        Some("start") => TaskCommand::Start {
            effort: args.text_option("--effort")?,
            kind: args.text_option("--kind")?,
            limits: limits(args.options("--limit")?)?,
            model: args.text_option("--model")?,
            profile: args.text_option("--profile")?,
            repo: args.option("--repo")?.map(Into::into),
            goal: args.words()?.ok_or(CliError::MissingArgument {
                command: "task",
                what: "GOAL",
            })?,
        },
        Some("wait") => {
            let any = args.flag("--any");
            let wait = args.number("--timeout", 0..=MAX_WAIT)?.unwrap_or(MAX_WAIT);
            let id = args.positional().map(parse_id).transpose()?;
            if any == id.is_some() {
                return Err(CliError::MissingArgument {
                    command: "task",
                    what: "--any or one task ID",
                });
            }
            TaskCommand::Wait { id, wait }
        }
        _ => return Err(unknown("task", verb)),
    })
}

fn report(args: &mut Args) -> Result<TaskCommand, CliError> {
    let status = match args.text_option("--status")? {
        None => ReportStatus::Done,
        Some(status) => status
            .parse()
            .map_err(|_| CliError::InvalidValue("--status"))?,
    };
    let file = args.option("--file")?.map(PathBuf::from);
    let text = match (file, args.words()?) {
        (Some(file), None) => ReportText::File(file),
        (None, Some(text)) => ReportText::Text(text),
        (Some(_), Some(_)) => return Err(CliError::InvalidValue("TEXT with --file")),
        (None, None) => {
            return Err(CliError::MissingArgument {
                command: "task",
                what: "TEXT or --file PATH",
            });
        }
    };
    Ok(TaskCommand::Report {
        allow_dirty: args.flag("--allow-dirty"),
        cancel_children: args.flag("--cancel-children"),
        status,
        text,
    })
}

fn id(args: &mut Args) -> Result<i64, CliError> {
    parse_id(args.required("ID")?)
}

fn parse_id(word: OsString) -> Result<i64, CliError> {
    word.to_str()
        .and_then(|text| text.parse().ok())
        .filter(|id| *id > 0)
        .ok_or(CliError::InvalidValue("ID"))
}

/// `--limit KEY=VALUE`, each over the `[tasks]` default.
fn limits(given: Vec<OsString>) -> Result<LimitsDraft, CliError> {
    const BAD: CliError = CliError::InvalidValue("--limit");
    let mut limits = LimitsDraft::default();
    for limit in given {
        let (key, value) = limit
            .to_str()
            .and_then(|text| text.split_once('='))
            .ok_or(BAD)?;
        let count = || {
            value
                .parse::<u32>()
                .ok()
                .filter(|count| *count > 0)
                .ok_or(BAD)
        };
        match key {
            "allowed_kinds" => limits.allowed_kinds = Some(names(value)),
            // Empty allows any enabled profile.
            "allowed_profiles" => limits.allowed_profiles = Some(names(value)),
            "budget_usd" => {
                let usd = value
                    .parse::<f64>()
                    .ok()
                    .filter(|usd| usd.is_finite() && *usd > 0.0 && *usd <= MAX_BUDGET_USD)
                    .ok_or(BAD)?;
                // Within MAX_BUDGET_USD, so the product fits an i64.
                limits.budget_micro_usd = Some((usd * 1_000_000.0).round() as i64);
            }
            "max_depth" => limits.max_depth = Some(count()?),
            "max_running" => limits.max_running = Some(count()?),
            "max_total" => limits.max_total = Some(count()?),
            _ => return Err(BAD),
        }
    }
    Ok(limits)
}

/// A comma-separated list, trimmed, without empty names.
fn names(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}
