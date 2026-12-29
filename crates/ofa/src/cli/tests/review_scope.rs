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
        ControlCommand::Review(ReviewCommand::Open {
            shows: ReviewShows::Against("main".into()),
            repo: None,
        })
    );
    assert_eq!(
        parse(&["review", "open", "--commit", "HEAD~2"]).unwrap(),
        ControlCommand::Review(ReviewCommand::Open {
            shows: ReviewShows::Commit("HEAD~2".into()),
            repo: None,
        })
    );
    assert_eq!(
        parse(&["review", "open", "--against", "main", "--repo", "/src/app"]).unwrap(),
        ControlCommand::Review(ReviewCommand::Open {
            shows: ReviewShows::Against("main".into()),
            repo: Some("/src/app".into()),
        })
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
