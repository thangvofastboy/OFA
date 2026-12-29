//! `lessons`, answered from the lessons file of the repository the command
//! runs in (or `--repo`), whether or not OFA runs.
use super::Output;
use crate::{
    cli::control::{LessonPick, LessonsCommand},
    lessons::{self, Lessons},
    orchestrator::Repository,
};
use serde_json::json;
use std::path::Path;

pub(in crate::control::client) fn lessons(
    command: LessonsCommand,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    let (LessonsCommand::Add { repo, .. }
    | LessonsCommand::Edit { repo, .. }
    | LessonsCommand::Forget { repo, .. }
    | LessonsCommand::List { repo }
    | LessonsCommand::Search { repo, .. }) = &command;
    let folder = match repo {
        Some(repo) => repo.clone(),
        None => context.base_dir()?,
    };
    let id = repository_id(&folder)?;
    let found = match command {
        LessonsCommand::List { .. } => lessons::read(id)?,
        LessonsCommand::Search { query, .. } => return describe(&lessons::read(id)?, Some(&query)),
        LessonsCommand::Add { kind, text, .. } => lessons::modify(id, |found| {
            found.add(&text, kind)?;
            Ok(())
        })?,
        LessonsCommand::Edit { number, text, .. } => lessons::modify(id, |found| {
            found.edit(number, &text)?;
            Ok(())
        })?,
        LessonsCommand::Forget { which, .. } => lessons::modify(id, |found| {
            match which {
                LessonPick::All => found.clear(),
                LessonPick::Number(number) => {
                    found.forget(number)?;
                }
            }
            Ok(())
        })?,
    };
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
                let pin = if lesson.pinned { "pinned  " } else { "" };
                format!(
                    "{number:>3}  {:>2}%  {:<10}  {pin}{}",
                    lesson.confidence, lesson.kind, lesson.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let data: Vec<_> = rows
        .iter()
        .map(|(number, lesson)| {
            json!({ "number": number, "text": lesson.text, "kind": lesson.kind, "pinned": lesson.pinned, "confidence": lesson.confidence, "seen": lesson.seen })
        })
        .collect();
    Output::data(text, &data)
}
