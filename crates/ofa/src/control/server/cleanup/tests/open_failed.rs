//! `cleanup open` fails when the drawer it opened could not even scan.
use super::*;

#[test]
fn a_new_drawer_that_could_not_scan_is_a_failure_not_an_opening() {
    for (reason, said) in [
        (FailureKind::Busy, "another scan is still running"),
        (FailureKind::SpawnFailed, "the scan could not start"),
    ] {
        let failed = State::Failed {
            message: Some("no threads".into()),
            reason,
        };
        let Response::Error { code, message } = open_answer(false, failed) else {
            panic!("{reason:?} answered as opened");
        };
        assert_eq!(code, ErrorCode::Failed);
        assert!(
            message.contains(said) && message.ends_with(": no threads"),
            "{message}"
        );
    }
    // Scanning is what a new drawer should be doing.
    assert_eq!(
        open_answer(false, State::Scanning { step: None }),
        opened(false)
    );
    // A drawer that was open already is left alone, whatever it shows.
    let failed = State::Failed {
        message: None,
        reason: FailureKind::Busy,
    };
    assert_eq!(open_answer(true, failed), opened(true));
}
