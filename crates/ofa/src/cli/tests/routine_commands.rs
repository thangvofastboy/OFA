use super::*;
use control::{ControlCommand, Invocation, RoutineCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn routine_lists_by_default_and_runs_by_name() {
    assert_eq!(
        parse(&["routine"]).unwrap().command,
        ControlCommand::Routine(RoutineCommand::List { company: None })
    );
    assert_eq!(
        parse(&["routine", "list", "--company", "shop", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Routine(RoutineCommand::List {
                company: Some("shop".into()),
            }),
            json: true,
            window: None,
        }
    );
    assert_eq!(
        parse(&["routine", "run", "nightly", "triage", "--window", "2"]).unwrap(),
        Invocation {
            command: ControlCommand::Routine(RoutineCommand::Run {
                name: "nightly triage".into(),
                company: None,
            }),
            json: false,
            window: Some(2),
        }
    );
    assert_eq!(
        parse(&["routine", "run", "--company", "shop", "nightly"])
            .unwrap()
            .command,
        ControlCommand::Routine(RoutineCommand::Run {
            name: "nightly".into(),
            company: Some("shop".into()),
        })
    );
}

#[test]
fn routine_refuses_a_missing_name_or_an_unknown_verb() {
    assert!(matches!(
        parse(&["routine", "run"]),
        Err(CliError::MissingArgument {
            command: "routine run",
            what: "NAME"
        })
    ));
    assert!(matches!(
        parse(&["routine", "start", "nightly"]),
        Err(CliError::UnknownCommand {
            family: "routine",
            ..
        })
    ));
    assert_eq!(
        parse(&["routine", "--help"]).unwrap().command,
        ControlCommand::Help(Some("routine"))
    );
}
