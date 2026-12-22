use super::*;
use control::{ControlCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn timeline_takes_a_run_and_its_options_in_any_order() {
    let invocation = parse(&[
        "timeline",
        "--repo",
        "/work/app",
        "run-1",
        "--after",
        "7",
        "--json",
    ])
    .unwrap();
    assert!(invocation.json);
    assert_eq!(
        invocation.command,
        ControlCommand::Timeline {
            run: "run-1".into(),
            repo: Some("/work/app".into()),
            after: Some(7),
            limit: 50,
            find: None,
        }
    );
    assert_eq!(
        parse(&["timeline", "run-1", "--limit", "3"])
            .unwrap()
            .command,
        ControlCommand::Timeline {
            run: "run-1".into(),
            repo: None,
            after: None,
            limit: 3,
            find: None,
        }
    );
}

#[test]
fn timeline_refuses_a_missing_or_unbounded_request() {
    assert_eq!(
        parse(&["timeline"]).unwrap_err(),
        CliError::MissingArgument {
            command: "timeline",
            what: "RUN"
        }
    );
    let long = "r".repeat(crate::ledger::MAX_RUN_CHARS + 1);
    assert_eq!(
        parse(&["timeline", &long]).unwrap_err(),
        CliError::InvalidValue("RUN")
    );
    let too_many = (crate::ledger::MAX_ROWS + 1).to_string();
    assert_eq!(
        parse(&["timeline", "r", "--limit", &too_many]).unwrap_err(),
        CliError::InvalidValue("--limit")
    );
    assert_eq!(
        parse(&["timeline", "r", "--after", "soon"]).unwrap_err(),
        CliError::InvalidValue("--after")
    );
    assert!(matches!(
        parse(&["timeline", "r", "extra"]).unwrap_err(),
        CliError::Unexpected { .. }
    ));
}

#[test]
fn timeline_help_documents_its_options() {
    assert_eq!(
        parse(&["timeline", "--help"]).unwrap().command,
        ControlCommand::Help(Some("timeline"))
    );
}

#[test]
fn timeline_find_keeps_text_to_search_for() {
    assert_eq!(
        parse(&["timeline", "run-1", "--find", "denied"])
            .unwrap()
            .command,
        ControlCommand::Timeline {
            run: "run-1".into(),
            repo: None,
            after: None,
            limit: 50,
            find: Some("denied".into()),
        }
    );
}

#[test]
fn retry_takes_a_run_and_a_repository() {
    assert_eq!(
        parse(&["retry", "run-1", "--repo", "/work/app"])
            .unwrap()
            .command,
        ControlCommand::Retry {
            run: "run-1".into(),
            repo: Some("/work/app".into()),
        }
    );
    assert!(parse(&["retry"]).is_err());
}
