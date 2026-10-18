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

pub(in crate::control::client) fn lessons(command: LessonsCommand) -> crate::Result<Output> {
    let (LessonsCommand::Add { repo, .. }
    | LessonsCommand::Forget { repo, .. }
    | LessonsCommand::List { repo }) = &command;
    let folder = match repo {
        Some(repo) => repo.clone(),
        None => std::env::current_dir()?,
    };
    let id = repository_id(&folder)?;
    let mut found = lessons::load(id);
    match command {
        LessonsCommand::List { .. } => {}
        LessonsCommand::Add { text, .. } => {
            found.add(&text)?;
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
    describe(&found)
}

fn repository_id(folder: &Path) -> crate::Result<uuid::Uuid> {
    let common = super::super::tabs::git_common_dir(folder)?;
    Ok(Repository::Local(common).id())
}

fn describe(found: &Lessons) -> crate::Result<Output> {
    let text = if found.items().is_empty() {
        "No lessons recorded for this repository".to_owned()
    } else {
        found
            .items()
            .iter()
            .enumerate()
            .map(|(at, lesson)| {
                format!("{:>3}  {:>2}%  {}", at + 1, lesson.confidence, lesson.text)
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let data: Vec<_> = found
        .items()
        .iter()
        .map(|lesson| json!({ "text": lesson.text, "confidence": lesson.confidence, "seen": lesson.seen }))
        .collect();
    Output::data(text, &data)
}
