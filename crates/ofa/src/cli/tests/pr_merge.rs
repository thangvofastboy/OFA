use super::*;
use crate::control::protocol::hosts::HostOp;
use control::{ControlCommand, PrCommand};

fn command(args: &[&str]) -> ControlCommand {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

#[test]
fn parses_pr_merge_and_queue_commands() {
    assert_eq!(
        command(&["pr", "merge"]),
        ControlCommand::Pr(PrCommand::Merge { method: None })
    );
    assert_eq!(
        command(&["pr", "merge", "--method", "squash"]),
        ControlCommand::Pr(PrCommand::Merge {
            method: Some("squash".into())
        })
    );
    assert_eq!(
        command(&["pr", "queue"]),
        ControlCommand::Pr(PrCommand::Queue)
    );
    assert!(LaunchOptions::parse(["pr", "merge", "--method", "fast-forward"]).is_err());
    assert!(LaunchOptions::parse(["pr", "queue", "extra"]).is_err());
}

#[test]
fn pr_merge_and_queue_protocol_round_trip() {
    for op in [
        HostOp::PrMerge {
            method: Some("rebase".into()),
        },
        HostOp::PrQueue,
    ] {
        let encoded = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<HostOp>(&encoded).unwrap(), op);
    }
}
