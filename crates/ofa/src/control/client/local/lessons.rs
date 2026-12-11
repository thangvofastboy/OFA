//! `lessons`, answered from the lessons file of the repository the command
//! runs in (or `--repo`), whether or not OFA runs.
use super::Output;
use crate::{
    cli::control::{LessonPick, LessonsCommand},
    lessons::{self, Kind, Lessons},
    orchestrator::Repository,
};
use serde_json::json;
use std::path::Path;

pub(in crate::control::client) fn lessons(command: LessonsCommand) -> crate::Result<Output> {
    let (LessonsCommand::Add { repo, .. }
    | LessonsCommand::Edit { repo, .. }
    | LessonsCommand::Forget { repo, .. }
    | LessonsCommand::List { repo }
    | LessonsCommand::Search { repo, .. }) = &command;
    let folder = match repo {
        Some(repo) => repo.clone(),
        None => std::env::current_dir()?,
    };
    let id = repository_id(&folder)?;
    let mut found = lessons::load(id);
    match command {
        LessonsCommand::List { .. } => {}
        LessonsCommand::Search { query, .. } => return describe(&found, Some(&query)),
        LessonsCommand::Add { kind, text, .. } => {
            let kind = match kind {
                Some(raw) => Kind::parse(&raw)?,
                None => Kind::Fact,
            };
            found.add_with_kind(&text, kind)?;
            lessons::save(id, &found)?;
        }
        LessonsCommand::Edit {
            number, kind, text, ..
        } => {
            let kind = kind.as_deref().map(Kind::parse).transpose()?;
            found.edit(number, &text, kind)?;
            lessons::save(id, &found)?;
        }
        LessonsCommand::Forget { which, .. } => {
            match which {
                LessonPick::All => found.clear(),
                LessonPick::Number(number) => drop(found.forget(number)?),
            }
            lessons::save(id, &found)?;
        }
    }
    describe(&found, None)
}

fn repository_id(folder: &Path) -> crate::Result<uuid::Uuid> {
    let common = super::super::tabs::git_common_dir(folder)?;
    Ok(Repository::Local(common).id())
}

fn describe(found: &Lessons, query: Option<&str>) -> crate::Result<Output> {
    let rows = match query {
        Some(query) => found.search(query),
        None => found
            .items()
            .iter()
            .enumerate()
            .map(|(at, lesson)| (at + 1, lesson))
            .collect(),
    };
    let text = if rows.is_empty() {
        match query {
            Some(_) => "No lesson matches".to_owned(),
            None => "No lessons recorded for this repository".to_owned(),
        }
    } else {
        rows.iter()
            .map(|(number, lesson)| {
                let pin = if lesson.pinned { "*" } else { " " };
                format!(
                    "{pin}{number:>3}  {:>2}%  [{}]  {}",
                    lesson.confidence,
                    lesson.kind.as_str(),
                    lesson.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let data: Vec<_> = rows
        .iter()
        .map(|(number, lesson)| {
            json!({
                "number": number,
                "text": lesson.text,
                "kind": lesson.kind.as_str(),
                "pinned": lesson.pinned,
                "confidence": lesson.confidence,
                "seen": lesson.seen,
            })
        })
        .collect();
    Output::data(text, &data)
}
