//! Keep-awake failures, reported from the status bar.

use std::io;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not keep the display awake: {0}")]
    Hold(#[source] keepawake::Error),
    #[error("No agent is working, so there is nothing to stay awake for")]
    NoWorkingAgents,
    #[error("Could not start the keep-awake thread")]
    Thread(#[source] io::Error),
    #[error("The keep-awake thread stopped; the display may sleep")]
    WorkerStopped,
}
