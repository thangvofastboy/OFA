use super::*;
use control::{ClaudeCommand, ControlCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

fn status(pane: Option<&str>) -> ControlCommand {
    ControlCommand::Claude(ClaudeCommand::Status {
        pane: pane.map(str::to_owned),
    })
}

#[test]
fn claude_reads_its_status_by_default() {
    assert_eq!(command(&["claude"]), status(None));
    assert_eq!(command(&["claude", "status"]), status(None));
    assert_eq!(
        command(&["claude", "--pane", "w1:p2"]),
        status(Some("w1:p2"))
    );
    assert_eq!(
        command(&["claude", "status", "--pane", "w1:p2"]),
        status(Some("w1:p2"))
    );
}

#[test]
fn claude_activity_takes_a_pane_and_the_shared_options() {
    assert_eq!(
        command(&["claude", "activity"]),
        ControlCommand::Claude(ClaudeCommand::Activity { pane: None })
    );
    assert_eq!(
        parse(&["claude", "activity", "--pane", "w1:p2", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Claude(ClaudeCommand::Activity {
                pane: Some("w1:p2".into()),
            }),
            json: true,
            window: None,
        }
    );
    assert!(parse(&["claude", "activity", "extra"]).is_err());
}

#[test]
fn claude_opens_and_takes_the_shared_options() {
    assert_eq!(
        parse(&["claude", "open", "--json", "--window", "3"]).unwrap(),
        Invocation {
            command: ControlCommand::Claude(ClaudeCommand::Open),
            json: true,
            window: Some(3),
        }
    );
    assert!(parse(&["claude", "status", "--json"]).unwrap().json);
    assert_eq!(
        parse(&["claude", "--help"]).unwrap().command,
        ControlCommand::Help(Some("claude"))
    );
}

#[test]
fn claude_rejects_unknown_verbs_and_misplaced_options() {
    for args in [
        &["claude", "delete"][..],
        &["claude", "open", "--pane", "w1:p2"],
        &["claude", "--pane"],
        &["claude", "status", "extra"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
    assert!(matches!(
        parse(&["claude", "kill"]),
        Err(CliError::UnknownCommand {
            family: "claude",
            ..
        })
    ));
}
