use super::*;
use crate::security::fetch::{checked, refused};
use std::time::Duration;

fn empty() -> Alerts {
    Alerts::Open {
        alerts: Vec::new(),
        total: 0,
    }
}

#[test]
fn a_refused_account_is_the_repository_s_state_and_its_pause_is_dropped() {
    for error in [
        crate::Error::GitHubForbidden,
        crate::Error::GitHubAuthentication,
        crate::Error::GitHubRepositoryHidden {
            repository: "a/b".into(),
            app_token: false,
        },
    ] {
        assert_eq!(refused(error, &mut None).unwrap(), Alerts::Hidden);
    }
    // GraphQL's FORBIDDEN comes back as its message; the pause `graphql`
    // set for it says it was a refusal.
    let mut pause = Some(Duration::from_secs(600));
    let read = refused(
        crate::Error::GitHubRejected("Resource not accessible".into()),
        &mut pause,
    );
    assert_eq!(read.unwrap(), Alerts::Hidden);
    assert_eq!(pause, None, "one repository's refusal pauses no other");
}

#[test]
fn a_spent_quota_fails_and_keeps_github_s_pause() {
    let mut pause = Some(Duration::from_secs(900));
    let read = refused(crate::Error::GitHubRateLimit { reset: None }, &mut pause);
    assert!(matches!(read, Err(crate::Error::GitHubRateLimit { .. })));
    assert_eq!(pause, Some(Duration::from_secs(900)));
    let other = refused(crate::Error::GitHubStatus(502), &mut None);
    assert!(matches!(other, Err(crate::Error::GitHubStatus(502))));
}

#[test]
fn an_empty_listing_stands_unless_rest_refuses_the_token() {
    assert_eq!(checked(empty(), Ok(())), empty());
    assert_eq!(
        checked(empty(), Err(crate::Error::GitHubForbidden)),
        Alerts::Hidden
    );
    assert_eq!(
        checked(empty(), Err(crate::Error::GitHubStatus(404))),
        Alerts::Hidden
    );
    assert_eq!(
        checked(empty(), Err(crate::Error::GitHubStatus(500))),
        empty()
    );
}
