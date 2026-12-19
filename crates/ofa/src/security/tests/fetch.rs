use super::*;
use crate::security::fetch::{BATCH, checked, query, refused};

fn empty() -> Alerts {
    Alerts::Open {
        alerts: Vec::new(),
        total: 0,
    }
}

#[test]
fn a_refused_account_is_the_repository_s_state() {
    for error in [
        crate::Error::GitHubForbidden,
        crate::Error::GitHubAuthentication,
        crate::Error::GitHubRepositoryHidden {
            repository: "a/b".into(),
            app_token: false,
        },
    ] {
        assert_eq!(refused(error, false).unwrap(), Alerts::Hidden);
    }
    // GraphQL's FORBIDDEN comes back as its message; the pause `graphql`
    // set for it says it was a refusal.
    let read = refused(
        crate::Error::GitHubRejected("Resource not accessible".into()),
        true,
    );
    assert_eq!(read.unwrap(), Alerts::Hidden);
}

#[test]
fn a_spent_quota_fails_even_when_paused() {
    let read = refused(crate::Error::GitHubRateLimit { reset: None }, true);
    assert!(matches!(read, Err(crate::Error::GitHubRateLimit { .. })));
    let other = refused(crate::Error::GitHubStatus(502), false);
    assert!(matches!(other, Err(crate::Error::GitHubStatus(502))));
}

#[test]
fn a_batch_reads_each_repository_under_its_own_alias_by_variables_only() {
    let names: Vec<String> = (0..BATCH).map(|n| format!("owner{n}/repo-{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (text, variables, aliases) = query(&names);
    assert_eq!(aliases.len(), names.len());
    for (index, name) in names.iter().enumerate() {
        let (owner, repo) = name.split_once('/').unwrap();
        assert_eq!(aliases[index], (format!("a{index}"), (*name).to_owned()));
        assert_eq!(variables[format!("o{index}")], owner);
        assert_eq!(variables[format!("r{index}")], repo);
        assert!(text.contains(&format!(
            "a{index}: repository(owner: $o{index}, name: $r{index})"
        )));
        assert!(!text.contains(owner), "names travel as variables only");
    }
    assert_eq!(
        text.matches("vulnerabilityAlerts(first: 100").count(),
        names.len()
    );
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
