use super::*;
use control::{ControlCommand, ReviewCommand, ReviewShows};

fn parse(args: &[&str]) -> Result<ControlCommand, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn review_opens_against_a_revision_or_on_a_commit() {
    assert_eq!(
        parse(&["review", "--against", "main"]).unwrap(),
        ControlCommand::Review(ReviewCommand::Open(ReviewShows::Against("main".into())))
    );
    assert_eq!(
        parse(&["review", "open", "--commit", "HEAD~2"]).unwrap(),
        ControlCommand::Review(ReviewCommand::Open(ReviewShows::Commit("HEAD~2".into())))
    );
    for args in [
        &["review", "--against", "main", "--commit", "HEAD"][..],
        &["review", "--against", "a..b"],
        &["review", "--commit", "HEAD:lib.rs"],
        &[
            "review",
            "verdict",
            "approve",
            "--run",
            "r",
            "--against",
            "main",
        ],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}
