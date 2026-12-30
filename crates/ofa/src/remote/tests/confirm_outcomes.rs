//! A redeemed confirm says what really happened: queued with Herdr rather
//! than ran, and a failure while running apart from a changed target, with
//! whether part of it already happened.
use super::remote_confirm::{Phone, settings, ticket};
use crate::remote::confirmed::{Outcome, Unconfirmable};

#[test]
fn a_queued_action_is_not_answered_as_ran() {
    let phone = Phone::new(settings(true, true), true);
    let id = ticket(&phone.quit(None));
    *phone.stub.confirm_next.lock().unwrap() = Some(Ok(Outcome::Queued));
    let answer = phone.quit(Some(&id));
    assert_eq!(answer.0, 202, "{answer:?}");
    assert_eq!(answer.1["started"], id.as_str());
    assert_eq!(answer.1["ran"], false);
    assert_eq!(answer.1["queued"], true);
}

#[test]
fn a_failure_while_running_is_not_a_changed_target() {
    for (failure, partly) in [
        (Unconfirmable::Failed, false),
        (Unconfirmable::FailedPartway, true),
    ] {
        let phone = Phone::new(settings(true, true), true);
        let id = ticket(&phone.quit(None));
        *phone.stub.confirm_next.lock().unwrap() = Some(Err(failure));
        let answer = phone.quit(Some(&id));
        assert_eq!(answer.0, 502, "{answer:?}");
        assert_eq!(answer.1["error"], "run_failed");
        assert_eq!(answer.1["ran"], partly);
        assert_eq!(answer.1["message"], failure.to_string());
    }
}

#[test]
fn only_failures_while_running_say_whether_part_happened() {
    assert_eq!(Unconfirmable::Failed.failed(), Some(false));
    assert_eq!(Unconfirmable::FailedPartway.failed(), Some(true));
    assert_eq!(Unconfirmable::Changed.failed(), None);
    assert_eq!(Unconfirmable::NotLocal.failed(), None);
}
