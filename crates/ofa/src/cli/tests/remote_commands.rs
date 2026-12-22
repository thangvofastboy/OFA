use super::*;
use control::{ControlCommand, RemoteCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn remote_shows_status_by_default_and_opens_the_window() {
    assert_eq!(
        parse(&["remote"]).unwrap().command,
        ControlCommand::Remote(RemoteCommand::Status)
    );
    assert_eq!(
        parse(&["remote", "status", "--json"]).unwrap().command,
        ControlCommand::Remote(RemoteCommand::Status)
    );
    assert_eq!(
        parse(&["remote", "open"]).unwrap().command,
        ControlCommand::Remote(RemoteCommand::Open)
    );
}

#[test]
fn remote_has_no_pair_enable_or_approve_verb() {
    for verb in ["pair", "enable", "on", "approve", "token"] {
        assert!(
            matches!(
                parse(&["remote", verb]),
                Err(CliError::UnknownCommand {
                    family: "remote",
                    ..
                })
            ),
            "{verb}"
        );
    }
}
