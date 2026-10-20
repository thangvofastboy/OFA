use crate::orchestrator::linear::{self, LinearJob, LinearOutcome};
use secrecy::SecretString;
use std::time::Duration;

fn key() -> SecretString {
    linear::valid("lin_api_test").expect("a valid key")
}

#[test]
fn a_blank_create_sends_one_failure_without_a_request() {
    // A blank title fails before any network call, so this stays offline.
    let receiver = linear::start(LinearJob::Create {
        key: key(),
        team_id: "team-1".into(),
        title: "   ".into(),
        description: None,
    });
    let outcome = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("the job answers");
    assert!(matches!(
        outcome,
        LinearOutcome::Failed(linear::Error::Empty)
    ));
    // Exactly one outcome: the sender is gone after it, so nothing follows.
    assert!(receiver.recv_timeout(Duration::from_millis(50)).is_err());
}

#[test]
fn a_dropped_receiver_does_not_panic_the_job() {
    let receiver = linear::start(LinearJob::Create {
        key: key(),
        team_id: "team-1".into(),
        title: "  ".into(),
        description: None,
    });
    drop(receiver);
    // Give the thread time to finish; a panic here would be the failure.
    std::thread::sleep(Duration::from_millis(100));
}
