use super::*;
use crate::pull_request::MergeMethod;
use control::{ControlCommand, Invocation, PrCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn pr(command: PrCommand) -> ControlCommand {
    ControlCommand::Pr(command)
}

#[test]
fn pr_merge_opens_the_dialog_with_the_method_named() {
    assert_eq!(
        parse(&["pr", "merge"]).unwrap().command,
        pr(PrCommand::Merge(None))
    );
    for (word, method) in [
        ("merge", MergeMethod::Merge),
        ("squash", MergeMethod::Squash),
        ("rebase", MergeMethod::Rebase),
    ] {
        assert_eq!(
            parse(&["pr", "merge", "--method", word]).unwrap().command,
            pr(PrCommand::Merge(Some(method)))
        );
    }
    assert_eq!(
        parse(&[
            "pr", "merge", "--method", "squash", "--json", "--window", "2"
        ])
        .unwrap(),
        Invocation {
            command: pr(PrCommand::Merge(Some(MergeMethod::Squash))),
            json: true,
            window: Some(2),
        }
    );
}

#[test]
fn pr_merge_refuses_an_unknown_or_missing_method() {
    assert!(matches!(
        parse(&["pr", "merge", "--method", "fast-forward"]),
        Err(CliError::InvalidValue("--method"))
    ));
    assert!(matches!(
        parse(&["pr", "merge", "--method"]),
        Err(CliError::MissingValue("--method"))
    ));
    assert!(parse(&["pr", "merge", "now"]).is_err());
}

#[test]
fn pr_queue_opens_the_merge_queue_confirmation() {
    assert_eq!(
        parse(&["pr", "queue"]).unwrap().command,
        pr(PrCommand::Queue)
    );
    assert!(parse(&["pr", "queue", "--method", "squash"]).is_err());
}
