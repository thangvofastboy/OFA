//! `cleanup auto` answers with the status, and with a failure when the
//! state file has nowhere to be.
use super::*;
use crate::control::server::cleanup::auto::answer as auto_answer;
use crate::{config::Cleanup, housekeeping::state};
use chrono::Utc;

#[test]
fn it_answers_with_the_status_read() {
    let read = state::Read {
        found: state::Found::Missing,
        state: state::State::default(),
    };
    let response = auto_answer(
        Ok(read),
        &Cleanup::default(),
        None,
        Utc::now(),
        Duration::MAX,
    );
    let Response::Cleanup {
        reply: Reply::Auto { status },
    } = response
    else {
        panic!("{response:?}");
    };
    assert_eq!(status.state_file, state::Found::Missing);
    assert!(status.history.is_empty() && status.running.is_none());
}

#[test]
fn no_state_directory_is_a_failure() {
    let response = auto_answer(
        Err(crate::Error::MissingStateRoot),
        &Cleanup::default(),
        None,
        Utc::now(),
        Duration::MAX,
    );
    assert_eq!(code(&response), Some(ErrorCode::Failed));
}
