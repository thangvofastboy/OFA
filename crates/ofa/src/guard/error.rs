//! Why installing, removing, or consulting a managed pre-push hook failed.
//! The variants keep their sources so the display boundary can show the
//! whole chain.
use std::{io, path::PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The company {slug:?} could not be read for the push guard")]
    Company {
        slug: String,
        #[source]
        source: Box<crate::company::Error>,
    },
    #[error("Git refused to {operation} in {}", worktree.display())]
    Config {
        worktree: PathBuf,
        operation: String,
    },
    #[error("Could not read the current directory")]
    CurrentDirectory(#[source] io::Error),
    #[error("Could not encode the push guard's settings")]
    EncodeSettings(#[source] serde_json::Error),
    #[error("{} exists but OFA did not make it; the push guard leaves it alone", path.display())]
    ForeignDirectory { path: PathBuf },
    #[error(
        "{} already has core.hooksPath set to {path}; OFA does not replace a hooks path you set, so this worktree has no push guard",
        worktree.display()
    )]
    ForeignHooksPath { worktree: PathBuf, path: String },
    #[error("Could not run git {operation} in {}", worktree.display())]
    Git {
        operation: String,
        worktree: PathBuf,
        #[source]
        source: Box<crate::Error>,
    },
    #[error("The push guard's ledger failed")]
    Ledger(#[from] crate::ledger::Error),
    #[error("{} is a repository's main worktree; the push guard covers only the linked worktrees of agent runs", worktree.display())]
    NotLinked { worktree: PathBuf },
    #[error("{} is not a Git worktree", worktree.display())]
    NotRepository { worktree: PathBuf },
    #[error("Could not read the refs Git is pushing")]
    ReadRefs(#[source] io::Error),
    #[error("Could not read the push guard's settings at {}", path.display())]
    ReadSettings {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{}", refusals_text(refusals))]
    Refused {
        refusals: Vec<super::check::Refusal>,
    },
    #[error("The push guard's settings at {} are not valid", path.display())]
    Settings {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error(
        "The repository of {} sets {key} in its shared configuration, which per-worktree settings would change; no push guard was installed",
        worktree.display()
    )]
    SharedCore {
        worktree: PathBuf,
        key: &'static str,
    },
    #[error("A push of more than {limit} refs is refused by OFA's push guard")]
    TooManyRefs { limit: usize },
    #[error("Could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    // keep-sorted end
}

fn refusals_text(refusals: &[super::check::Refusal]) -> String {
    let reasons: Vec<String> = refusals
        .iter()
        .map(|refusal| format!("{}: {}", refusal.branch, refusal.denied))
        .collect();
    format!("OFA's push guard refused this push. {}", reasons.join("; "))
}
