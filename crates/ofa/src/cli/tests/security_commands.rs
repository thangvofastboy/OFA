use super::*;
use crate::security::Severity;
use control::{ControlCommand, SecurityCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn security_lists_by_default_with_a_repository_and_a_floor() {
    let all = ControlCommand::Security(SecurityCommand::List {
        repo: None,
        min_severity: None,
    });
    assert_eq!(parse(&["security"]).unwrap().command, all);
    assert_eq!(parse(&["security", "list"]).unwrap().command, all);
    let narrowed = parse(&[
        "security",
        "list",
        "--repo",
        "/src/app",
        "--min-severity",
        "high",
        "--json",
        "--window",
        "3",
    ])
    .unwrap();
    assert_eq!(
        narrowed.command,
        ControlCommand::Security(SecurityCommand::List {
            repo: Some("/src/app".into()),
            min_severity: Some(Severity::High),
        })
    );
    assert!(narrowed.json);
    assert_eq!(narrowed.window, Some(3));
}

#[test]
fn security_refuses_unknown_verbs_and_severities() {
    assert!(parse(&["security", "dismiss"]).is_err());
    assert!(parse(&["security", "--min-severity", "urgent"]).is_err());
    assert!(parse(&["security", "--min-severity"]).is_err());
    assert!(parse(&["security", "list", "extra"]).is_err());
}

#[test]
fn security_has_usage() {
    assert_eq!(
        parse(&["security", "--help"]).unwrap().command,
        ControlCommand::Help(Some("security"))
    );
}
