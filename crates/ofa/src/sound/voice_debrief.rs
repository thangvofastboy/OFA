//! Reads a short summary of a pane's work aloud, from what OFA knows: the
//! pane's name, its checkout, and the files Git reports changed. It says no
//! more than that; test results are not known here, so they are not claimed.

use std::{io, path::Path, process::Command};

/// The most characters read aloud.
pub(crate) const MAX_CHARS: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DebriefSummary {
    pub(crate) task: String,
    /// The checkout's folder name.
    pub(crate) workspace: String,
    /// `None` when Git could not say.
    pub(crate) files_changed: Option<usize>,
}

impl DebriefSummary {
    pub(crate) fn new(task: impl Into<String>, checkout: &Path) -> Self {
        Self {
            task: task.into(),
            workspace: checkout
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            files_changed: None,
        }
    }
}

/// The sentences to read, in the order they are said.
pub(crate) fn script(summary: &DebriefSummary) -> String {
    let mut sentences = vec![format!("{} in {}.", summary.task, summary.workspace)];
    sentences.push(match summary.files_changed {
        None => String::new(),
        Some(0) => "No files are changed.".to_owned(),
        Some(1) => "One file is changed.".to_owned(),
        Some(count) => format!("{count} files are changed."),
    });
    sentences.retain(|sentence| !sentence.is_empty());
    sentences.join(" ")
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("Reading aloud is not available on this system")]
    Unsupported,
    #[error("Cannot start the speech program")]
    Spawn(#[source] io::Error),
}

/// Reads `text` aloud and returns once the speech program has finished. The
/// text is passed as an argument, never through a shell, after `--`.
pub(crate) fn speak(text: &str) -> Result<(), Error> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_CHARS)
        .collect();
    let program = if cfg!(target_os = "macos") {
        "say"
    } else if cfg!(target_os = "linux") {
        "spd-say"
    } else {
        return Err(Error::Unsupported);
    };
    Command::new(program)
        .arg("--")
        .arg(&text)
        .status()
        .map(|_| ())
        .map_err(Error::Spawn)
}
