#![allow(clippy::unwrap_used)]

//! The checkpoint, process list and tunnel failures moved out of the root
//! `Error` into their modules' own enums. Each still reads and chains as it
//! did as a root variant.
use super::*;
use crate::{checkpoint::CheckpointError, listening_ports::TunnelError, processes::ProcessesError};

#[test]
fn moved_failures_keep_their_messages() {
    let cases: Vec<(Error, &str)> = vec![
        (
            CheckpointError::Branch.into(),
            "That checkpoint was taken on another branch. Check that branch out to restore it.",
        ),
        (
            CheckpointError::Busy.into(),
            "A merge, rebase, cherry-pick, or revert is in progress. Finish or abort it first.",
        ),
        (
            CheckpointError::Checkout.into(),
            "No checkout of this branch was found on its host.",
        ),
        (
            CheckpointError::Missing.into(),
            "That checkpoint no longer exists.",
        ),
        (
            CheckpointError::Output.into(),
            "Checkpoint output was not understood.",
        ),
        (
            CheckpointError::Script(herdr_client::Error::ScriptTimeout).into(),
            "Checkpoint Git commands failed",
        ),
        (
            CheckpointError::Thread(io::Error::other("spawn")).into(),
            "Could not start the checkpoint worker",
        ),
        (
            CheckpointError::Unborn.into(),
            "This checkout has no commit yet, so it has no checkpoints.",
        ),
        (
            CheckpointError::Worker.into(),
            "The checkpoint worker stopped.",
        ),
        (
            ProcessesError::Busy.into(),
            "Still ending the last processes. Try again in a moment.",
        ),
        (
            ProcessesError::Executable.into(),
            "The herdr executable's path is not valid UTF-8.",
        ),
        (
            ProcessesError::NoRoot.into(),
            "Herdr did not name a process for this pane.",
        ),
        (
            ProcessesError::Query(herdr_client::Error::ScriptTimeout).into(),
            "Could not ask Herdr which process the pane runs.",
        ),
        (
            ProcessesError::RootExited.into(),
            "The pane's process has exited.",
        ),
        (
            ProcessesError::Stopped.into(),
            "The process list stopped updating. Reopen it to try again.",
        ),
        (
            ProcessesError::Worker(io::Error::other("spawn")).into(),
            "Could not start watching the pane's processes.",
        ),
        (
            TunnelError::Port(io::Error::other("bind")).into(),
            "No free local port for an SSH tunnel.",
        ),
        (
            TunnelError::Start(io::Error::other("spawn")).into(),
            "Could not start ssh for a tunnel.",
        ),
        (
            TunnelError::Timeout.into(),
            "The SSH tunnel did not open in time.",
        ),
        (
            ProcessesError::Answer(answer_error()).into(),
            "Herdr's answer about the pane's process was not understood.",
        ),
    ];
    for (error, message) in cases {
        assert_eq!(error.to_string(), message);
    }
}

fn answer_error() -> serde_json::Error {
    serde_json::from_str::<u8>("not json").unwrap_err()
}

#[test]
fn moved_failures_keep_their_causes() {
    let caused: Vec<(Error, String)> = vec![
        (
            CheckpointError::Script(herdr_client::Error::ScriptTimeout).into(),
            herdr_client::Error::ScriptTimeout.to_string(),
        ),
        (
            CheckpointError::Thread(io::Error::other("spawn")).into(),
            "spawn".to_owned(),
        ),
        (
            ProcessesError::Answer(answer_error()).into(),
            answer_error().to_string(),
        ),
        (
            ProcessesError::Worker(io::Error::other("watch")).into(),
            "watch".to_owned(),
        ),
        (
            TunnelError::Port(io::Error::other("bind")).into(),
            "bind".to_owned(),
        ),
        (
            TunnelError::Start(io::Error::other("ssh")).into(),
            "ssh".to_owned(),
        ),
    ];
    for (error, cause) in caused {
        assert_eq!(error.source().map(ToString::to_string), Some(cause));
    }
    for bare in [
        Error::from(CheckpointError::Missing),
        ProcessesError::Stopped.into(),
        TunnelError::Timeout.into(),
    ] {
        assert!(bare.source().is_none(), "{bare}");
    }
}
