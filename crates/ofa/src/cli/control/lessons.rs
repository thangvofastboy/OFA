//! `lessons`: what earlier runs learned about the repository.
use super::{Args, CliError, unknown};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LessonsCommand {
    Add {
        repo: Option<PathBuf>,
        kind: Option<String>,
        text: String,
    },
    Edit {
        repo: Option<PathBuf>,
        number: usize,
        kind: Option<String>,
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
            repo,
            kind: args.text_option("--kind")?,
            text: args.words()?.ok_or(CliError::InvalidValue("TEXT"))?,
        },
        Some(Some("edit")) => {
            let number = args
                .required_text("NUMBER")?
                .parse()
                .map_err(|_| CliError::InvalidValue("NUMBER"))?;
            let kind = args.text_option("--kind")?;
            let text = args.words()?.ok_or(CliError::InvalidValue("TEXT"))?;
            LessonsCommand::Edit {
                repo,
                number,
                kind,
                text,
            }
        }
        Some(Some("forget")) => LessonsCommand::Forget {
            repo,
            which: if args.flag("--all") {
                LessonPick::All
            } else {
                LessonPick::Number(
                    args.required_text("NUMBER")?
                        .parse()
                        .map_err(|_| CliError::InvalidValue("NUMBER"))?,
                )
            },
        },
        Some(_) => return Err(unknown("lessons", verb.unwrap_or_default())),
    })
}
