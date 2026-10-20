//! The only way to a Linear write: a write job is held in a [`PendingWrite`]
//! until the user confirms it, and only [`confirm`] hands the job back to run.
//! A read (a search) needs no confirmation. Nothing here talks to Linear.

use super::LinearJob;

/// A write waiting for the user's yes. `summary` says what it will do, in the
/// words the confirmation dialog shows.
#[derive(Debug)]
pub(crate) struct PendingWrite {
    job: LinearJob,
    summary: String,
}

impl PendingWrite {
    pub(crate) fn summary(&self) -> &str {
        &self.summary
    }
}

/// What to do with a job: run it now, or ask first.
#[derive(Debug)]
pub(crate) enum Gate {
    Run(LinearJob),
    Ask(PendingWrite),
}

/// Sorts `job`: a search runs at once, a write waits for confirmation, with
/// `summary` as the text to confirm.
pub(crate) fn request(job: LinearJob, summary: String) -> Gate {
    match job {
        LinearJob::Search { .. } => Gate::Run(job),
        LinearJob::Create { .. } | LinearJob::SetState { .. } => {
            Gate::Ask(PendingWrite { job, summary })
        }
    }
}

/// The user said yes: the held write, ready to start.
pub(crate) fn confirm(pending: PendingWrite) -> LinearJob {
    pending.job
}
