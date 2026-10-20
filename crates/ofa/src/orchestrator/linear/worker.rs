//! Runs one Linear action on its own thread and sends back exactly one
//! outcome. The UI thread never waits on the network: it starts a job, keeps
//! the receiver, and reads the result on a later tick. A job whose receiver
//! was dropped still finishes, and its outcome is discarded.

use super::{Created, Error, Item, create_issue, search, set_state};
use crate::orchestrator::SourceKey;
use secrecy::SecretString;
use std::sync::mpsc::{self, Receiver};

/// One Linear action. Writes are built only after the user confirms them.
#[derive(Debug)]
pub(crate) enum LinearJob {
    Search {
        key: SecretString,
        source: SourceKey,
        text: String,
        include_closed: bool,
    },
    Create {
        key: SecretString,
        team_id: String,
        title: String,
        description: Option<String>,
    },
    SetState {
        key: SecretString,
        issue_id: String,
        state_id: String,
    },
}

/// The one result a job sends.
#[derive(Debug)]
pub(crate) enum LinearOutcome {
    Found(Vec<Item>),
    Created(Created),
    StateChanged,
    Failed(Error),
}

/// Starts `job` on a new thread and returns the receiver for its outcome.
pub(crate) fn start(job: LinearJob) -> Receiver<LinearOutcome> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        // The send fails only when the receiver is gone; then nobody waits.
        let _ = sender.send(run(job));
    });
    receiver
}

fn run(job: LinearJob) -> LinearOutcome {
    match job {
        LinearJob::Search {
            key,
            source,
            text,
            include_closed,
        } => match search(&key, &source, &text, include_closed) {
            Ok(items) => LinearOutcome::Found(items),
            Err(error) => LinearOutcome::Failed(error),
        },
        LinearJob::Create {
            key,
            team_id,
            title,
            description,
        } => match create_issue(&key, &team_id, &title, description.as_deref()) {
            Ok(created) => LinearOutcome::Created(created),
            Err(error) => LinearOutcome::Failed(error),
        },
        LinearJob::SetState {
            key,
            issue_id,
            state_id,
        } => match set_state(&key, &issue_id, &state_id) {
            Ok(()) => LinearOutcome::StateChanged,
            Err(error) => LinearOutcome::Failed(error),
        },
    }
}
