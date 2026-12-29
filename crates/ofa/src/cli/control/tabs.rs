//! `tab`, `code`, `devices`, `orchestrator`, and `review`.
use super::{Args, CliError, unknown};
use std::{ffi::OsString, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabCommand {
    List,
    Focus { id: u64 },
    Close { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceCommand {
    Close { id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorktreeCommand {
    Remove { id: String },
}

/// `FILE[:LINE]`. A trailing `:N` is a line, as compilers and `grep -n`
/// print them; a file whose name really ends that way needs `./` and a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileAt {
    pub path: PathBuf,
    pub line: Option<u32>,
}

impl From<OsString> for FileAt {
    fn from(value: OsString) -> Self {
        let split = value.to_str().and_then(|text| {
            let (path, line) = text.rsplit_once(':')?;
            let line = line.parse::<u32>().ok().filter(|line| *line > 0)?;
            (!path.is_empty()).then(|| (PathBuf::from(path), line))
        });
        match split {
            Some((path, line)) => Self {
                path,
                line: Some(line),
            },
            None => Self {
                path: value.into(),
                line: None,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeCommand {
    /// A read-only code tab beside the terminals.
    Open(FileAt),
    /// The user's terminal editor, in a new pane.
    Edit(FileAt),
    /// Bounded UTF-8 excerpt of a file inside a checkout.
    Read {
        path: PathBuf,
        repo: Option<PathBuf>,
        start: usize,
        lines: usize,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Items {
    #[default]
    All,
    Issues,
    PullRequests,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrchestratorCommand {
    Open {
        repo: Option<PathBuf>,
    },
    /// The issues and pull requests the orchestrator last synced, read from
    /// its local database.
    Items {
        repo: Option<PathBuf>,
        items: Items,
    },
}

fn id(args: &mut Args) -> Result<u64, CliError> {
    args.required_text("ID")?
        .parse()
        .map_err(|_| CliError::InvalidValue("ID"))
}

fn bounded_id(args: &mut Args, what: &'static str) -> Result<String, CliError> {
    let raw = args.required_text(what)?;
    if raw.is_empty() || raw.len() > 128 || raw.chars().any(char::is_control) {
        return Err(CliError::InvalidValue(what));
    }
    Ok(raw)
}

pub(super) fn workspace(args: &mut Args) -> Result<WorkspaceCommand, CliError> {
    let verb = args.verb().ok_or(CliError::MissingArgument {
        command: "workspace",
        what: "close ID",
    })?;
    Ok(match verb.to_str() {
        Some("close") => WorkspaceCommand::Close {
            id: bounded_id(args, "ID")?,
        },
        _ => return Err(unknown("workspace", verb)),
    })
}

pub(super) fn worktree(args: &mut Args) -> Result<WorktreeCommand, CliError> {
    let verb = args.verb().ok_or(CliError::MissingArgument {
        command: "worktree",
        what: "remove ID",
    })?;
    Ok(match verb.to_str() {
        Some("remove") => WorktreeCommand::Remove {
            id: bounded_id(args, "ID")?,
        },
        _ => return Err(unknown("worktree", verb)),
    })
}

pub(super) fn tab(args: &mut Args) -> Result<TabCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(TabCommand::List);
    };
    Ok(match verb.to_str() {
        Some("list") => TabCommand::List,
        Some("focus") => TabCommand::Focus { id: id(args)? },
        Some("close") => TabCommand::Close { id: id(args)? },
        _ => return Err(unknown("tab", verb)),
    })
}

pub(super) fn code(args: &mut Args) -> Result<CodeCommand, CliError> {
    let verb = args.verb().ok_or(CliError::MissingArgument {
        command: "code",
        what: "open|edit|read",
    })?;
    Ok(match verb.to_str() {
        Some("open") => CodeCommand::Open(args.required("FILE[:LINE]")?.into()),
        Some("edit") => CodeCommand::Edit(args.required("FILE[:LINE]")?.into()),
        Some("read") => {
            let repo = args.option("--repo")?.map(PathBuf::from);
            let start = args.number::<usize>("--start", 1..=1_000_000)?.unwrap_or(1);
            let lines = args.number::<usize>("--lines", 1..=400)?.unwrap_or(120);
            let path = args.required("FILE")?.into();
            CodeCommand::Read {
                path,
                repo,
                start,
                lines,
            }
        }
        _ => return Err(unknown("code", verb)),
    })
}

/// A family whose only verb is `open`, which may be left out.
pub(super) fn open_only(args: &mut Args) -> Result<(), CliError> {
    match args.verb() {
        None => Ok(()),
        Some(verb) if verb == "open" => Ok(()),
        Some(verb) => Err(unknown(args.name(), verb)),
    }
}

pub(super) fn orchestrator(args: &mut Args) -> Result<OrchestratorCommand, CliError> {
    // The option first, so `orchestrator --repo PATH` opens PATH.
    let repo = args.option("--repo")?.map(PathBuf::from);
    let verb = args.verb();
    Ok(match verb.as_ref().and_then(|verb| verb.to_str()) {
        None | Some("open") => OrchestratorCommand::Open { repo },
        Some("items") => OrchestratorCommand::Items {
            repo,
            items: Items::All,
        },
        Some("issues") => OrchestratorCommand::Items {
            repo,
            items: Items::Issues,
        },
        Some("prs") => OrchestratorCommand::Items {
            repo,
            items: Items::PullRequests,
        },
        _ => return Err(unknown("orchestrator", verb.unwrap_or_default())),
    })
}
