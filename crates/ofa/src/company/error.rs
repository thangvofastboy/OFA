//! Why a company file could not be read, checked, or changed. Variants keep
//! their sources and paths until the display boundary.
use std::{io, path::PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The assistant could not be asked")]
    Ask(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("The generated company is not a valid company file")]
    Draft(#[source] Problem),
    #[error("The generated company is not TOML")]
    DraftParse(#[source] toml_edit::TomlError),
    #[error("A company named {slug:?} already exists")]
    Exists { slug: String },
    #[error("{} is not a valid company file", path.display())]
    Invalid {
        path: PathBuf,
        #[source]
        problem: Problem,
    },
    #[error("OFA has no configuration directory for companies")]
    NoConfigDirectory,
    #[error("Describe the company to generate")]
    NoDescription,
    #[error("The assistant gave no company file")]
    NoDraft,
    #[error("There is no company template {id:?}; `ofa company templates` names them")]
    NoTemplate { id: String },
    #[error("No company named {slug:?}; `ofa company list` names them")]
    NotFound { slug: String },
    #[error("Could not parse {}", path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: toml_edit::TomlError,
    },
    #[error("Could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not change {}: it is not a table this edit understands", path.display())]
    Shape { path: PathBuf },
    #[error("{} is larger than {limit} bytes", path.display())]
    TooLarge { path: PathBuf, limit: u64 },
    #[error("Could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    // keep-sorted end
}

/// What is wrong with a company file's contents, without its path.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Problem {
    // keep-sorted start
    #[error("{field} is a negative or non-finite amount")]
    Amount { field: String },
    #[error("Handoff {from:?} to {to:?}: {reason}")]
    BadHandoff {
        from: String,
        to: String,
        reason: &'static str,
    },
    #[error("Member {member:?} is listed more than once")]
    DuplicateMember { member: String },
    #[error("Repository {repo:?} is listed more than once")]
    DuplicateRepo { repo: String },
    #[error("Role {role:?} is listed more than once")]
    DuplicateRole { role: String },
    #[error("Routine {routine:?} is listed more than once")]
    DuplicateRoutine { routine: String },
    #[error("{field} is empty")]
    Empty { field: String },
    #[error("The assistant names model {model:?}, which is not a model name an agent accepts")]
    InvalidAssistantModel { model: String },
    #[error("Routine {routine:?} has an invalid schedule")]
    InvalidCron {
        routine: String,
        #[source]
        source: crate::routines::CronError,
    },
    #[error("{id:?} is not a valid identifier: use lowercase letters, digits, and dashes")]
    InvalidId { id: String },
    #[error("Member {member:?} names model {model:?}, which is not a model name an agent accepts")]
    InvalidModel { member: String, model: String },
    #[error("Member {member:?} names {field} {value:?}, which is not a plain name")]
    InvalidName {
        member: String,
        field: &'static str,
        value: String,
    },
    #[error("The organization chart has a reporting cycle through {member:?}")]
    ReportingCycle { member: String },
    #[error("The soft budget is above the hard budget")]
    SoftAboveHard,
    #[error("{field} is too long; at most {limit} characters")]
    TooLong { field: String, limit: usize },
    #[error("{field} lists more than {limit} entries")]
    TooMany { field: &'static str, limit: usize },
    #[error("{field} has the wrong type; expected {expected}")]
    Type {
        field: String,
        expected: &'static str,
    },
    #[error("{permission:?} is not an action the permission matrix knows")]
    UnknownAction { permission: String },
    #[error("Member {member:?} names agent {kind:?}, which OFA does not know")]
    UnknownAgent { member: String, kind: String },
    #[error("{field} is not a setting companies have")]
    UnknownKey { field: String },
    #[error("Member {member:?} reports to {manager:?}, who is not a member")]
    UnknownManager { member: String, manager: String },
    #[error("Member {member:?} names persona {persona:?}, which is not bundled")]
    UnknownPersona { member: String, persona: String },
    #[error("Member {member:?} has role {role:?}, which is not defined")]
    UnknownRole { member: String, role: String },
    #[error("Routine {routine:?} names {field} {value:?}, which does not exist")]
    UnknownRoutineChoice {
        routine: String,
        field: &'static str,
        value: String,
    },
    #[error("{field} is {value:?}, expected one of {expected}")]
    UnknownValue {
        field: String,
        value: String,
        expected: &'static str,
    },
    // keep-sorted end
}
