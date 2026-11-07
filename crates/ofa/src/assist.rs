//! The assistant: a small helper model, Haiku by default, that works for the
//! main agent. It filters raw data down to what matters, classifies priority
//! and risk, picks among candidates, and summarizes results, so the main
//! model starts from less and cleaner input (docs/multi-agent.md).
//!
//! It runs through the user's own `claude` command, so OFA holds no API key
//! and adds no HTTP client. What it reads reaches the model's provider, so it
//! is off unless a company file sets `[assistant] enabled = true`, and
//! [`sanitize`] first strips terminal escapes and masks secrets. Terminal
//! output and daemon text are untrusted: the prompt marks the input as data,
//! the model gets no tools, and its answer is shown or stored, never run.
//!
//! - `sanitize`: bounding and masking what is sent.
//! - `prompt`: what each [`Task`] asks.
//! - `run`: the bounded child process.

pub(crate) mod context_compressor;
mod prompt;
mod run;
mod sanitize;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use run::run;
pub(crate) use sanitize::sanitize;

use crate::company::Company;
use serde::Serialize;
use std::time::Duration;

/// The most input bytes sent to the helper, after sanitizing.
pub(crate) const MAX_INPUT: usize = 48 * 1024;
/// The most answer bytes kept.
pub(crate) const MAX_OUTPUT: usize = 8 * 1024;
/// How long the helper may take before it is stopped.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(60);

/// What the helper is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    /// Rate how important and how risky the item is.
    Classify,
    /// Say what code, or an SQL query, does, its likely bugs and risks, and
    /// one improvement.
    Code,
    /// Cut raw text down to the lines and facts that matter.
    Condense,
    /// Pick the best of the listed candidates.
    Decide,
    /// Say what terminal output shows, the likely cause of an error, and the
    /// next command to try.
    Explain,
    /// Say what a run or gate result means, and what to do next.
    Summarize,
}

impl Task {
    pub const ALL: &[Self] = &[
        Self::Classify,
        Self::Code,
        Self::Condense,
        Self::Decide,
        Self::Explain,
        Self::Summarize,
    ];

    /// The name the command line and JSON use.
    pub fn key(self) -> &'static str {
        match self {
            Self::Classify => "classify",
            Self::Code => "code",
            Self::Condense => "condense",
            Self::Decide => "decide",
            Self::Explain => "explain",
            Self::Summarize => "summarize",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|task| task.key() == text)
    }
}

/// What the helper answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub model: String,
    pub task: Task,
    pub text: String,
    /// Whether the input was cut to [`MAX_INPUT`] before it was sent.
    pub truncated: bool,
}

/// Why the helper did not answer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The assistant is off for company {company:?}; set `enabled = true` under [assistant]")]
    Disabled { company: String },
    #[error("The assistant's model failed: {detail}")]
    Failed { detail: String },
    #[error("The assistant returned no answer")]
    NoAnswer,
    #[error("There is nothing to send the assistant")]
    NoInput,
    #[error("Cannot talk to the assistant's process")]
    Pipe(#[source] std::io::Error),
    #[error("Cannot run `claude` for the assistant; is it installed and signed in?")]
    Spawn(#[source] std::io::Error),
    #[error("The assistant did not answer within {} seconds", TIMEOUT.as_secs())]
    TimedOut,
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

/// Asks the company's helper model to do `task` on `input`. Blocks for up
/// to [`TIMEOUT`]: call it off the UI thread.
pub(crate) fn ask(company: &Company, task: Task, input: &str) -> Result<Answer> {
    if !company.assistant.enabled {
        return Err(Error::Disabled {
            company: company.slug.clone(),
        });
    }
    let clean = sanitize(input, MAX_INPUT);
    if clean.text.trim().is_empty() {
        return Err(Error::NoInput);
    }
    let model = company.assistant.model();
    let text = run(
        model,
        &prompt::system(task, company),
        &prompt::user(task, &clean.text),
    )?;
    Ok(Answer {
        model: model.to_owned(),
        task,
        text,
        truncated: clean.truncated,
    })
}
