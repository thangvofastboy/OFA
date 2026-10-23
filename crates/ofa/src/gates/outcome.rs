//! What one gate run comes to: passed, failed with findings for a fix
//! task, or stopped by its environment, which no fix task can repair.
use crate::company::Severity;
use std::{io, path::PathBuf};

/// One thing a gate found: a failed test or a review comment. Every text
/// comes from the tool's report and is untrusted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Finding {
    /// The failed test's title, or the comment's category.
    pub(crate) title: String,
    /// The test's error message, or the comment itself.
    pub(crate) detail: String,
    /// The file a comment is about, for grouping.
    pub(crate) file: Option<String>,
    /// Lines of `file`, or the path of a failed test's `trace.md`.
    pub(crate) location: Option<String>,
    pub(crate) severity: Option<Severity>,
    /// Code a reviewer suggested; quoted only as untrusted context.
    pub(crate) suggestion: Option<String>,
}

#[derive(Debug)]
pub(crate) enum Outcome {
    /// The gate passed; `flaky` tests passed only on a retry.
    Pass { flaky: u64 },
    /// The work failed the gate; a fix task can address these.
    Fail(Vec<Finding>),
    /// The gate could not judge the work.
    EnvError(EnvError),
}

/// Why a gate could not judge the work: a tool, key, or setting is
/// missing or broken. The gate stops and tells the user rather than ask
/// the agent to fix what it cannot.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EnvError {
    // keep-sorted start
    #[error("The gate was cancelled")]
    Cancelled,
    #[error("The review stopped without a usable result: {status}")]
    CompletedWithErrors { status: String },
    #[error("The delegate review mode is not supported yet; set mode = \"api\"")]
    DelegateUnsupported,
    #[error("The policy refused the gate")]
    Denied(#[from] crate::policy::Denied),
    #[error("{}", e2e_meaning(*code))]
    E2e { code: i32, output: String },
    #[error("{tool} exited with code {code}")]
    Exit {
        tool: &'static str,
        code: i32,
        output: String,
    },
    #[error("{tool} was not found; install it on this machine")]
    Missing { tool: &'static str },
    #[error("Set app_url, or start_command with ready_url, in the company's [gates.e2e]")]
    NoAppUrl,
    #[error("The run's base commit could not be found in its worktree")]
    NoBase,
    #[error("The check command was not found; set command in the company's [gates.checks]")]
    NoChecksCommand,
    #[error("The application did not answer at {url} within {seconds} seconds")]
    NotReady { url: String, seconds: u64 },
    #[error("e2e is not set up in this repository yet")]
    NotSetUp,
    #[error("This run has no worktree on this machine to check")]
    NoWorktree,
    #[error(
        "Quality gates on another host are not supported yet: e2e and ocr run on this machine, and this run is on another host"
    )]
    Remote,
    #[error("Could not read the {tool} report {}", path.display())]
    Report {
        tool: &'static str,
        path: PathBuf,
        #[source]
        source: ReportError,
    },
    #[error("The risky check command was not run, because no restore point could be saved")]
    RestorePoint(#[source] Box<crate::Error>),
    #[error("The sandbox cannot mount this checkout: its path has a comma or a quote")]
    SandboxPath,
    #[error("{tool} was stopped by a signal")]
    Signal { tool: &'static str },
    #[error("Could not start {tool}")]
    Spawn {
        tool: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("{tool} ran longer than {minutes} minutes and was stopped")]
    Timeout { tool: &'static str, minutes: u64 },
    // keep-sorted end
}

impl EnvError {
    /// The end of the tool's error output, when it left some; bounded and
    /// cleaned, for the timeline.
    pub(crate) fn output(&self) -> Option<&str> {
        match self {
            Self::E2e { output, .. } | Self::Exit { output, .. } => {
                Some(output.as_str()).filter(|output| !output.trim().is_empty())
            }
            _ => None,
        }
    }
}

/// What e2e's exit codes 2 to 4 say went wrong around the tests.
fn e2e_meaning(code: i32) -> String {
    match code {
        2 => "e2e stopped on its configuration (exit 2); check its config and the app URL".into(),
        3 => "e2e has no usable model API key (exit 3); set the provider's key in your environment"
            .into(),
        4 => "e2e's model provider failed (exit 4); try again later or switch provider".into(),
        code => format!("e2e exited with code {code}"),
    }
}

/// Why a report could not be read.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReportError {
    // keep-sorted start
    #[error("it is not valid JSON")]
    Json(#[from] serde_json::Error),
    #[error("it is missing, or older than this run")]
    Missing,
    #[error("it could not be read")]
    Read(#[from] io::Error),
    #[error("its schema is {found:?}, not {expected:?}")]
    Schema {
        found: String,
        expected: &'static str,
    },
    #[error("it is larger than {limit} bytes")]
    TooLarge { limit: u64 },
    // keep-sorted end
}
