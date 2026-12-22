use super::*;
use control::{ControlCommand, DbCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn db_lists_by_default_and_opens_by_name() {
    assert_eq!(
        parse(&["db"]).unwrap().command,
        ControlCommand::Db(DbCommand::List)
    );
    assert_eq!(
        parse(&["db", "list", "--json"]).unwrap().command,
        ControlCommand::Db(DbCommand::List)
    );
    assert_eq!(
        parse(&["db", "open", "App", "(dev)"]).unwrap().command,
        ControlCommand::Db(DbCommand::Open {
            name: "App (dev)".into()
        })
    );
}

#[test]
fn db_open_needs_a_name_and_there_is_no_run_verb() {
    assert!(matches!(
        parse(&["db", "open"]),
        Err(CliError::MissingArgument {
            command: "db open",
            ..
        })
    ));
    assert!(matches!(
        parse(&["db", "run", "App", "q.sql"]),
        Err(CliError::UnknownCommand { .. })
    ));
}

#[test]
fn db_test_takes_a_name() {
    assert_eq!(
        parse(&["db", "test", "App"]).unwrap().command,
        ControlCommand::Db(DbCommand::Test { name: "App".into() })
    );
    assert!(matches!(
        parse(&["db", "test"]),
        Err(CliError::MissingArgument {
            command: "db test",
            ..
        })
    ));
}
