use super::*;
use control::{ControlCommand, MessageCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn message_send_takes_a_pane_and_the_words() {
    assert_eq!(
        parse(&["message", "send", "--to", "w_1:p2", "run", "the tests"])
            .unwrap()
            .command,
        ControlCommand::Message(MessageCommand::Send {
            to: "w_1:p2".into(),
            text: "run the tests".into(),
        })
    );
}

#[test]
fn message_needs_a_verb_a_pane_and_text() {
    assert!(parse(&["message"]).is_err());
    assert!(parse(&["message", "send", "hi"]).is_err());
    assert!(parse(&["message", "send", "--to", "p1"]).is_err());
    assert!(parse(&["message", "post"]).is_err());
}

#[test]
fn message_log_and_revoke_parse() {
    assert_eq!(
        parse(&["message", "log"]).unwrap().command,
        ControlCommand::Message(MessageCommand::Log { limit: None })
    );
    assert_eq!(
        parse(&["message", "log", "--limit", "5"]).unwrap().command,
        ControlCommand::Message(MessageCommand::Log { limit: Some(5) })
    );
    assert!(parse(&["message", "log", "--limit", "x"]).is_err());
    assert_eq!(
        parse(&["message", "revoke"]).unwrap().command,
        ControlCommand::Message(MessageCommand::Revoke)
    );
}
