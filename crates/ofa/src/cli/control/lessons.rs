//! `lessons`: what earlier runs learned about the repository.
use super::{Args, CliError, unknown};
use crate::lessons::Kind;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LessonsCommand {
    Add {
        kind: Kind,
        repo: Option<PathBuf>,
        text: String,
    },
    Edit {
        number: usize,
        repo: Option<PathBuf>,
        text: String,
    },
    Forget {
        repo: Option<PathBuf>,
        which: LessonPick,
    },
    List {
        repo: Option<PathBuf>,
    },
    Search {
        repo: Option<PathBuf>,
        query: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonPick {
    All,
    Number(usize),
}

pub(super) fn lessons(args: &mut Args) -> Result<LessonsCommand, CliError> {
    let repo = args.option("--repo")?.map(PathBuf::from);
    let verb = args.verb();
    Ok(match verb.as_ref().map(|verb| verb.to_str()) {
        None | Some(Some("list")) => LessonsCommand::List { repo },
        Some(Some("search")) => LessonsCommand::Search {
            repo,
            query: args.words()?.ok_or(CliError::InvalidValue("QUERY"))?,
        },
        Some(Some("add")) => LessonsCommand::Add {
            kind: match args.option("--kind")? {
                Some(kind) => kind
                    .to_str()
                    .and_then(Kind::parse)
                    .ok_or(CliError::InvalidValue("--kind"))?,
                None => Kind::default(),
            },
            repo,
            text: args.words()?.ok_or(CliError::InvalidValue("TEXT"))?,
        },
        Some(Some("edit")) => LessonsCommand::Edit {
            number: number(args)?,
            repo,
            text: args.words()?.ok_or(CliError::InvalidValue("TEXT"))?,
        },
        Some(Some("forget")) => LessonsCommand::Forget {
            repo,
            which: if args.flag("--all") {
                LessonPick::All
            } else {
                LessonPick::Number(number(args)?)
            },
        },
        Some(_) => return Err(unknown("lessons", verb.unwrap_or_default())),
    })
}

fn number(args: &mut Args) -> Result<usize, CliError> {
    args.required_text("NUMBER")?
        .parse()
        .map_err(|_| CliError::InvalidValue("NUMBER"))
}
