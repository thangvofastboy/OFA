use super::*;
use control::{ControlCommand, SyncCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn sync_shows_status_by_default_and_opens_the_window() {
    assert_eq!(
        parse(&["sync"]).unwrap().command,
        ControlCommand::Sync(SyncCommand::Status)
    );
    assert_eq!(
        parse(&["sync", "open"]).unwrap().command,
        ControlCommand::Sync(SyncCommand::Open)
    );
}

#[test]
fn sync_has_no_push_or_pull_verb() {
    for verb in ["push", "pull", "now", "enable"] {
        assert!(
            matches!(
                parse(&["sync", verb]),
                Err(CliError::UnknownCommand { family: "sync", .. })
            ),
            "{verb}"
        );
    }
}
