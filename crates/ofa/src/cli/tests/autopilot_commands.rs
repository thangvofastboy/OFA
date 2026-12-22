use super::*;
use control::{AutopilotCommand, ControlCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn autopilot_shows_status_by_default_and_takes_queue_and_stop() {
    assert_eq!(
        parse(&["autopilot"]).unwrap().command,
        ControlCommand::Autopilot(AutopilotCommand::Status)
    );
    assert_eq!(
        parse(&["autopilot", "status", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Autopilot(AutopilotCommand::Status),
            json: true,
            window: None,
        }
    );
    assert_eq!(
        parse(&["autopilot", "queue", "--window", "3"]).unwrap(),
        Invocation {
            command: ControlCommand::Autopilot(AutopilotCommand::Queue),
            json: false,
            window: Some(3),
        }
    );
    assert_eq!(
        parse(&["autopilot", "stop"]).unwrap().command,
        ControlCommand::Autopilot(AutopilotCommand::Stop)
    );
}

#[test]
fn autopilot_has_no_approve_or_start_verb() {
    for verb in ["approve", "start", "reject"] {
        assert!(
            matches!(
                parse(&["autopilot", verb]),
                Err(CliError::UnknownCommand {
                    family: "autopilot",
                    ..
                })
            ),
            "{verb}"
        );
    }
    assert_eq!(
        parse(&["autopilot", "--help"]).unwrap().command,
        ControlCommand::Help(Some("autopilot"))
    );
}
