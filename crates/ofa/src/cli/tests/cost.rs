use super::*;
use control::{ControlCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn cost_takes_optional_filters_in_any_order() {
    assert_eq!(
        parse(&["cost"]).unwrap().command,
        ControlCommand::Cost {
            run: None,
            repo: None,
            since: None,
        }
    );
    let invocation = parse(&[
        "cost",
        "--since",
        "2026-10-01",
        "--json",
        "--repo",
        "/work/app",
        "--run",
        "run-1",
    ])
    .unwrap();
    assert!(invocation.json);
    assert_eq!(
        invocation.command,
        ControlCommand::Cost {
            run: Some("run-1".into()),
            repo: Some("/work/app".into()),
            since: chrono::NaiveDate::from_ymd_opt(2026, 10, 1),
        }
    );
}

#[test]
fn cost_refuses_bad_dates_long_runs_and_extra_words() {
    for date in ["yesterday", "2026-13-01", "2026/10/01"] {
        assert_eq!(
            parse(&["cost", "--since", date]).unwrap_err(),
            CliError::InvalidValue("--since")
        );
    }
    let long = "r".repeat(crate::ledger::MAX_RUN_CHARS + 1);
    assert_eq!(
        parse(&["cost", "--run", &long]).unwrap_err(),
        CliError::InvalidValue("--run")
    );
    assert_eq!(
        parse(&["cost", "--run"]).unwrap_err(),
        CliError::MissingValue("--run")
    );
    assert!(matches!(
        parse(&["cost", "extra"]).unwrap_err(),
        CliError::Unexpected { .. }
    ));
}

#[test]
fn cost_help_documents_its_options() {
    assert_eq!(
        parse(&["cost", "--help"]).unwrap().command,
        ControlCommand::Help(Some("cost"))
    );
}
