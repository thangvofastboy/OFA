use super::*;
use crate::control::{Action, Class, classify};
use control::{ControlCommand, GitCommand, PrCommand, PrReviewKind};

fn parse(args: &[&str]) -> Result<ControlCommand, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn git_commit_and_push_parse_and_classify() {
    let commit = parse(&["git", "commit", "fix:", "typo"]).unwrap();
    assert_eq!(
        commit,
        ControlCommand::Git(GitCommand::Commit {
            message: "fix: typo".into(),
        })
    );
    // It runs the checkout's hooks: the terminal gate.
    assert_eq!(classify(&commit), Class::Terminal);

    let push = parse(&["git", "push"]).unwrap();
    assert_eq!(push, ControlCommand::Git(GitCommand::Push));
    assert_eq!(classify(&push), Class::RemoteConfirm(Action::Push));

    assert!(parse(&["git", "commit", "   "]).is_err());
    assert!(parse(&["git"]).is_err());
    assert!(parse(&["git", "force-push"]).is_err());
}

#[test]
fn pr_create_comment_review_and_queue_parse_and_classify() {
    let create = parse(&[
        "pr",
        "create",
        "--title",
        "Ship P4.E",
        "--body",
        "Details here",
    ])
    .unwrap();
    assert_eq!(
        create,
        ControlCommand::Pr(PrCommand::Create {
            title: Some("Ship P4.E".into()),
            body: "Details here".into(),
        })
    );
    assert_eq!(
        classify(&create),
        Class::RemoteConfirm(Action::PrCreate {
            title: Some("Ship P4.E".into()),
            body: "Details here".into(),
        })
    );

    let comment = parse(&["pr", "comment", "LGTM", "overall"]).unwrap();
    assert_eq!(
        comment,
        ControlCommand::Pr(PrCommand::Comment {
            body: "LGTM overall".into(),
        })
    );
    assert_eq!(
        classify(&comment),
        Class::RemoteConfirm(Action::PrComment {
            body: "LGTM overall".into(),
        })
    );

    let review = parse(&["pr", "review", "changes", "--body", "Please split"]).unwrap();
    assert_eq!(
        review,
        ControlCommand::Pr(PrCommand::Review {
            kind: PrReviewKind::Changes,
            body: "Please split".into(),
        })
    );
    assert_eq!(
        classify(&review),
        Class::RemoteConfirm(Action::PrReview {
            kind: PrReviewKind::Changes,
            body: "Please split".into(),
        })
    );

    let queue = parse(&["pr", "queue"]).unwrap();
    assert_eq!(classify(&queue), Class::RemoteConfirm(Action::PrQueue));

    assert!(parse(&["pr", "review", "bogus"]).is_err());
    assert!(parse(&["pr", "comment", "  "]).is_err());
    assert!(parse(&["pr", "status", "--title", "x"]).is_err());
}
