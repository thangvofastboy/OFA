#![allow(clippy::unwrap_used)]
use super::*;
use crate::security::{Alert, Severity};
use chrono::TimeZone;

fn repository(name: &str, state: State, alerts: Vec<Alert>) -> Repository {
    Repository {
        name: name.into(),
        url: format!("https://github.com/{name}/security/dependabot"),
        state,
        total: alerts.len() as u64,
        error: (state == State::Failed).then(|| "GitHub returned HTTP 502.".into()),
        alerts,
    }
}

#[test]
fn before_the_first_read_the_text_says_where_to_read() {
    assert!(text(None, &[], false).contains("Security tab"));
}

#[test]
fn each_repository_shows_its_state_then_its_alerts() {
    let at = Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).unwrap();
    let alert = Alert {
        number: 12,
        severity: Severity::Critical,
        package: "lodash".into(),
        ecosystem: "npm".into(),
        vulnerable: "< 4.17.21".into(),
        patched: Some("4.17.21".into()),
        manifest: "package.json".into(),
        advisory: "GHSA-35jh-r3h4-6jhm".into(),
        summary: String::new(),
        created_at: None,
    };
    let repositories = [
        repository("octo/a", State::Open, vec![alert]),
        repository("octo/b", State::Off, Vec::new()),
        repository("octo/c", State::Hidden, Vec::new()),
        repository("octo/d", State::Failed, Vec::new()),
    ];
    assert_eq!(
        text(Some(at), &repositories, true),
        "octo/a: 1 open alerts\n  critical  lodash  < 4.17.21 -> 4.17.21  package.json  GHSA-35jh-r3h4-6jhm\nocto/b: Dependabot alerts are off\nocto/c: alerts are not available for this token\nocto/d: GitHub returned HTTP 502.\nSome alerts were left out; GitHub's page lists them all"
    );
    assert!(text(Some(at), &[], false).starts_with("No repository read matches"));
}
