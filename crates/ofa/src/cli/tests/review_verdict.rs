use super::*;
use crate::policy::Verdict;
use control::{ControlCommand, Invocation, MAX_NOTE, ReviewCommand, ReviewShows};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn review_alone_still_opens_the_review() {
    for args in [&["review"][..], &["review", "open"]] {
        assert_eq!(
            parse(args).unwrap().command,
            ControlCommand::Review(ReviewCommand::Open {
                shows: ReviewShows::Kept,
                repo: None,
            })
        );
    }
    assert!(parse(&["review", "open", "--run", "r"]).is_err());
}

#[test]
fn a_verdict_takes_its_word_run_repo_and_note_in_any_order() {
    let invocation = parse(&[
        "review",
        "--json",
        "verdict",
        "approve",
        "--note",
        "LGTM",
        "--run",
        "run-1",
        "--repo",
        "/work/app",
    ])
    .unwrap();
    assert!(invocation.json);
    assert_eq!(
        invocation.command,
        ControlCommand::Review(ReviewCommand::Verdict {
            verdict: Verdict::Approve,
            run: "run-1".into(),
            repo: Some("/work/app".into()),
            note: Some("LGTM".into()),
        })
    );
    for (word, verdict) in [("changes", Verdict::Changes), ("ready", Verdict::Ready)] {
        assert_eq!(
            parse(&["review", "verdict", word, "--run", "r"])
                .unwrap()
                .command,
            ControlCommand::Review(ReviewCommand::Verdict {
                verdict,
                run: "r".into(),
                repo: None,
                note: None,
            })
        );
    }
}

#[test]
fn a_verdict_refuses_what_it_cannot_record() {
    assert!(matches!(
        parse(&["review", "verdict", "approve"]),
        Err(CliError::MissingValue("--run"))
    ));
    assert!(matches!(
        parse(&["review", "verdict", "maybe", "--run", "r"]),
        Err(CliError::InvalidValue(_))
    ));
    assert!(matches!(
        parse(&["review", "verdict", "--run", "r"]),
        Err(CliError::InvalidValue(_))
    ));
    let long_run = "r".repeat(crate::ledger::MAX_RUN_CHARS + 1);
    assert!(parse(&["review", "verdict", "approve", "--run", &long_run]).is_err());
    let long_note = "n".repeat(MAX_NOTE + 1);
    assert!(
        parse(&[
            "review", "verdict", "approve", "--run", "r", "--note", &long_note
        ])
        .is_err()
    );
    assert!(parse(&["review", "verdict", "approve", "--run", "r", "extra"]).is_err());
}

#[test]
fn budget_takes_status_or_nothing() {
    for args in [
        &["budget"][..],
        &["budget", "status"],
        &["budget", "--json"],
    ] {
        assert_eq!(parse(args).unwrap().command, ControlCommand::Budget);
    }
    assert!(parse(&["budget", "spend"]).is_err());
}
