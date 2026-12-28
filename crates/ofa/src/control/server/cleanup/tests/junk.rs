//! `cleanup junk` answers with the status, the listing only when asked,
//! and a failure when the state file has nowhere to be.
use super::*;
use crate::control::protocol::cleanup::Listing;
use crate::control::server::cleanup::junk::{answer as junk_answer, listing};
use crate::{config::Cleanup, housekeeping::state, junk::Sample};
use chrono::Utc;

fn missing() -> state::Read {
    state::Read {
        found: state::Found::Missing,
        state: state::State::default(),
    }
}

#[test]
fn it_answers_with_the_status_and_no_listing_unasked() {
    let response = junk_answer(
        Ok(missing()),
        &Cleanup::default(),
        None,
        (Utc::now(), Duration::MAX),
        None,
    );
    let Response::Cleanup {
        reply: Reply::Junk { status },
    } = response
    else {
        panic!("{response:?}");
    };
    assert_eq!(status.state_file, state::Found::Missing);
    assert!(status.list.is_none() && status.history.is_empty());
}

#[test]
fn a_listing_rides_along_when_asked() {
    let list = listing(Ok(Ok(Sample::default())));
    let response = junk_answer(
        Ok(missing()),
        &Cleanup::default(),
        None,
        (Utc::now(), Duration::MAX),
        Some(list),
    );
    let Response::Cleanup {
        reply: Reply::Junk { status },
    } = response
    else {
        panic!("{response:?}");
    };
    assert_eq!(
        status.list,
        Some(Listing::Listed {
            sample: Sample::default()
        })
    );
}

#[test]
fn a_look_refused_or_failed_says_so() {
    assert_eq!(
        listing(Err(state::SkipReason::NoLocalPeer)),
        Listing::Skipped {
            reason: state::SkipReason::NoLocalPeer
        }
    );
    let failed = listing(Ok(Err(crate::junk::Error::Unsupported)));
    assert!(matches!(failed, Listing::Failed { error } if !error.is_empty()));
}

#[test]
fn no_state_directory_is_a_failure() {
    let response = junk_answer(
        Err(crate::Error::MissingStateRoot),
        &Cleanup::default(),
        None,
        (Utc::now(), Duration::MAX),
        None,
    );
    assert_eq!(code(&response), Some(ErrorCode::Failed));
}
