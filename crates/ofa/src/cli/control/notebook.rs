//! `notebook`: the notes, prompts for an AI, and tasks kept as Markdown files
//! in the notebook folder. Every verb is answered from those files, so the
//! app need not run; the Notes tab shows the same folder.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotebookCommand {
    /// A new note; its text is the words given, else standard input.
    Add {
        kind: Option<String>,
        title: Option<String>,
        text: Option<String>,
    },
    /// Finish a task, or reopen it.
    Done {
        id: String,
        done: bool,
    },
    List {
        kind: Option<String>,
        find: Option<String>,
        /// Also the tasks already done.
        all: bool,
    },
    /// The notebook folder, or one note's file.
    Path {
        id: Option<String>,
    },
    Pin {
        id: String,
        pinned: bool,
    },
    Remove {
        id: String,
    },
    Show {
        id: String,
    },
}

pub(super) fn notebook(args: &mut Args) -> Result<NotebookCommand, CliError> {
    let Some(verb) = args.verb() else {
        return list(args);
    };
    Ok(match verb.to_str() {
        Some("list") => list(args)?,
        Some("show") => NotebookCommand::Show {
            id: args.required_text("ID")?,
        },
        Some("add") => NotebookCommand::Add {
            kind: args.text_option("--kind")?,
            title: args.text_option("--title")?,
            text: args.words()?,
        },
        Some(verb @ ("done" | "reopen")) => NotebookCommand::Done {
            id: args.required_text("ID")?,
            done: verb == "done",
        },
        Some(verb @ ("pin" | "unpin")) => NotebookCommand::Pin {
            id: args.required_text("ID")?,
            pinned: verb == "pin",
        },
        Some("rm") => NotebookCommand::Remove {
            id: args.required_text("ID")?,
        },
        Some("path") => NotebookCommand::Path {
            id: args.optional_text()?,
        },
        _ => return Err(unknown("notebook", verb)),
    })
}

fn list(args: &mut Args) -> Result<NotebookCommand, CliError> {
    Ok(NotebookCommand::List {
        kind: args.text_option("--kind")?,
        find: args.text_option("--find")?,
        all: args.flag("--all"),
    })
}
