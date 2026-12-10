use super::*;

mod fetch;
mod last;
mod parse;
mod prompt;

/// A GraphQL answer recorded from GitHub, with hostile text added.
const ANSWER: &str = include_str!("tests/alerts.json");

fn alert(number: u64, severity: Severity) -> Alert {
    Alert {
        number,
        severity,
        package: "lodash".into(),
        ecosystem: "npm".into(),
        vulnerable: "< 4.17.21".into(),
        patched: Some("4.17.21".into()),
        manifest: "package.json".into(),
        advisory: "GHSA-35jh-r3h4-6jhm".into(),
        summary: "Command Injection in lodash".into(),
        created_at: None,
    }
}
