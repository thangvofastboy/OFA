//! `docs`: an outline of the repository's Markdown, and single sections.
use super::{Args, CliError, unknown};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocsCommand {
    Outline {
        files: Vec<PathBuf>,
        repo: Option<PathBuf>,
    },
    Section {
        file: PathBuf,
        title: String,
        repo: Option<PathBuf>,
    },
}

pub(super) fn docs(args: &mut Args) -> Result<DocsCommand, CliError> {
    let repo = args.option("--repo")?.map(PathBuf::from);
    let verb = args.verb();
    Ok(match verb.as_ref().map(|verb| verb.to_str()) {
        None | Some(Some("outline")) => {
            let mut files = Vec::new();
            while let Some(file) = args.optional_text()? {
                files.push(PathBuf::from(file));
            }
            DocsCommand::Outline { files, repo }
        }
        Some(Some("section")) => DocsCommand::Section {
            file: PathBuf::from(args.required_text("FILE")?),
            title: args.words()?.ok_or(CliError::InvalidValue("TITLE"))?,
            repo,
        },
        Some(_) => return Err(unknown("docs", verb.unwrap_or_default())),
    })
}
