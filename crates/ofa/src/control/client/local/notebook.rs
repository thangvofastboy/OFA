//! `notebook`, answered from the notebook folder: the app need not run.
use super::Output;
use crate::{
    cli::control::NotebookCommand,
    notebook::{Kind, Library, MAX_BODY, Note},
};
use serde_json::json;
use std::io::Read;

fn summary(note: &Note) -> serde_json::Value {
    json!({
        "id": note.id,
        "kind": note.kind.name(),
        "title": note.title,
        "pinned": note.pinned,
        "done": note.done,
        "updated": note.updated.to_rfc3339(),
    })
}

fn line(note: &Note) -> String {
    let mark = match (note.kind, note.done) {
        (Kind::Task, true) => "[x]",
        (Kind::Task, false) => "[ ]",
        _ => "   ",
    };
    let pin = if note.pinned { "*" } else { " " };
    format!(
        "{pin} {:<40} {:<6} {mark} {}",
        note.id,
        note.kind.name(),
        note.title
    )
}

pub(in crate::control::client) fn notebook(command: NotebookCommand) -> crate::Result<Output> {
    let library = Library::open()?;
    notebook_in(&library, command)
}

pub(super) fn notebook_in(library: &Library, command: NotebookCommand) -> crate::Result<Output> {
    match command {
        NotebookCommand::List { kind, find, all } => {
            let kind = kind.as_deref().map(Kind::parse).transpose()?;
            let notes: Vec<Note> = library
                .list()?
                .into_iter()
                .filter(|note| kind.is_none_or(|kind| note.kind == kind))
                .filter(|note| all || !(note.kind == Kind::Task && note.done))
                .filter(|note| find.as_deref().is_none_or(|find| note.matches(find)))
                .collect();
            let data: Vec<_> = notes.iter().map(summary).collect();
            let text = notes.iter().map(line).collect::<Vec<_>>().join("\n");
            let output = Output::data(text, &data)?;
            Ok(if notes.is_empty() {
                output.nothing()
            } else {
                output
            })
        }
        NotebookCommand::Show { id } => {
            let note = library.get(&id)?;
            let text = format!(
                "{} ({}{})\n\n{}",
                note.title,
                note.kind.name(),
                if note.done { ", done" } else { "" },
                note.body.trim_end()
            );
            let mut data = summary(&note);
            data["text"] = json!(note.body);
            Output::data(text, &data)
        }
        NotebookCommand::Add { kind, title, text } => {
            let kind = kind
                .as_deref()
                .map(Kind::parse)
                .transpose()?
                .unwrap_or_default();
            let text = match text {
                Some(text) => text,
                None => {
                    // Reads a little past the bound so a too-long text is refused.
                    let mut input = String::new();
                    std::io::stdin()
                        .take(MAX_BODY as u64 + 1)
                        .read_to_string(&mut input)
                        .map_err(crate::Error::from)?;
                    input
                }
            };
            let note = library.create(kind, title.as_deref().unwrap_or_default(), &text)?;
            Output::data(
                format!("Added {} {}.", note.kind.name(), note.id),
                &summary(&note),
            )
        }
        NotebookCommand::Done { id, done } => {
            let note = library.edit(&id, |note| note.done = done)?;
            Output::data(
                format!(
                    "{} is {}.",
                    note.id,
                    if done { "done" } else { "open again" }
                ),
                &summary(&note),
            )
        }
        NotebookCommand::Pin { id, pinned } => {
            let note = library.edit(&id, |note| note.pinned = pinned)?;
            Output::data(
                format!(
                    "{} is {}.",
                    note.id,
                    if pinned { "pinned" } else { "unpinned" }
                ),
                &summary(&note),
            )
        }
        NotebookCommand::Remove { id } => {
            library.delete(&id)?;
            Ok(Output::message(format!("Deleted {id}.")))
        }
        NotebookCommand::Path { id } => {
            let path = match id {
                Some(id) => library.path_of(&id)?,
                None => library.dir().to_owned(),
            };
            Output::data(path.display().to_string(), &json!({ "path": path }))
        }
    }
}

#[cfg(test)]
mod tests;
