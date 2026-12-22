use super::*;
use crate::assist::Task;
use control::{AssistCommand, ControlCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn every_task_parses_with_an_optional_company() {
    for &task in Task::ALL {
        assert_eq!(
            parse(&["assist", task.key()]).unwrap().command,
            ControlCommand::Assist(AssistCommand {
                task,
                company: None
            })
        );
    }
    assert_eq!(
        parse(&["assist", "--company", "shop", "condense", "--json"])
            .unwrap()
            .command,
        ControlCommand::Assist(AssistCommand {
            task: Task::Condense,
            company: Some("shop".into())
        })
    );
}

#[test]
fn a_missing_or_unknown_task_is_refused() {
    assert!(matches!(
        parse(&["assist"]),
        Err(CliError::MissingArgument {
            command: "assist",
            ..
        })
    ));
    assert!(matches!(
        parse(&["assist", "translate"]),
        Err(CliError::UnknownCommand {
            family: "assist",
            ..
        })
    ));
}
