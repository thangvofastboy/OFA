#![allow(clippy::unwrap_used)]
use super::*;
use crate::security::Alert;
use std::sync::Arc;

fn alert(number: u64, severity: Severity, summary: &str) -> Alert {
    Alert {
        number,
        severity,
        package: "lodash".into(),
        ecosystem: "npm".into(),
        vulnerable: "< 4.17.21".into(),
        patched: Some("4.17.21".into()),
        manifest: "package.json".into(),
        advisory: "GHSA-35jh-r3h4-6jhm".into(),
        summary: summary.into(),
        created_at: None,
    }
}

fn open(name: &str, alerts: Vec<Alert>) -> Repo {
    Repo {
        name: name.into(),
        alerts: Ok(Alerts::Open {
            total: alerts.len() as u64 + 3,
            alerts,
        }),
    }
}

#[test]
fn each_state_and_the_severity_floor_reach_the_answer() {
    let repos = [
        open(
            "octo/a",
            vec![
                alert(1, Severity::Critical, ""),
                alert(2, Severity::Low, ""),
            ],
        ),
        Repo {
            name: "octo/b".into(),
            alerts: Ok(Alerts::Off),
        },
        Repo {
            name: "octo/c".into(),
            alerts: Ok(Alerts::Hidden),
        },
        Repo {
            name: "octo/d".into(),
            alerts: Err(Arc::new(crate::Error::GitHubStatus(502))),
        },
    ];
    let (listed, cut) = within(&repos, Some(Severity::High), BUDGET);
    assert!(!cut);
    let states: Vec<State> = listed.iter().map(|repo| repo.state).collect();
    assert_eq!(
        states,
        [State::Open, State::Off, State::Hidden, State::Failed]
    );
    assert_eq!(
        listed[0].alerts.len(),
        1,
        "the low alert is below the floor"
    );
    assert_eq!(listed[0].total, 5, "GitHub's count stays whole");
    assert!(listed[3].error.is_some());
    assert_eq!(
        listed[0].url,
        "https://github.com/octo/a/security/dependabot"
    );
}

#[test]
fn the_answer_stays_within_its_byte_budget_and_says_it_was_cut() {
    // Characters JSON escapes to six bytes, at the parser's length bound.
    let wide = "\u{1}".repeat(512);
    let alerts: Vec<Alert> = (0..50)
        .map(|number| alert(number, Severity::High, &wide))
        .collect();
    let repos = [open("octo/a", alerts.clone()), open("octo/b", alerts)];
    let budget = 64 * 1024;
    let (listed, cut) = within(&repos, None, budget);
    assert!(cut);
    let size = serde_json::to_vec(&listed).unwrap().len();
    assert!(size <= budget, "{size} > {budget}");
}

#[test]
fn at_most_the_alert_cap_is_listed() {
    let alerts: Vec<Alert> = (0..150)
        .map(|number| alert(number, Severity::Moderate, ""))
        .collect();
    let repos = [open("octo/a", alerts.clone()), open("octo/b", alerts)];
    let (listed, cut) = within(&repos, None, BUDGET);
    assert!(cut);
    let count: usize = listed.iter().map(|repo| repo.alerts.len()).sum();
    assert_eq!(count, MAX_ALERTS);
}
