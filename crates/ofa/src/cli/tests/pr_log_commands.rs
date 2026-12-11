use super::*;
use crate::control::protocol::{
    Response,
    hosts::{HostOp, Reply},
};
use control::{ControlCommand, PrCommand};

fn command(args: &[&str]) -> ControlCommand {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

#[test]
fn parses_pr_log_default_positional_and_flag() {
    assert_eq!(
        command(&["pr", "log"]),
        ControlCommand::Pr(PrCommand::Log { check: None })
    );
    assert_eq!(
        command(&["pr", "log", "ci / build"]),
        ControlCommand::Pr(PrCommand::Log {
            check: Some("ci / build".into())
        })
    );
    assert_eq!(
        command(&["pr", "log", "--check", "lint"]),
        ControlCommand::Pr(PrCommand::Log {
            check: Some("lint".into())
        })
    );
    assert!(LaunchOptions::parse(["pr", "log", "   "]).is_err());
    assert!(LaunchOptions::parse(["pr", "log", "--check", "a", "extra"]).is_err());
}

#[test]
fn pr_log_protocol_round_trip() {
    let op = HostOp::PrLog {
        check: Some("test".into()),
    };
    assert!(op.wait_seconds() > 0);
    let encoded = serde_json::to_string(&op).unwrap();
    assert_eq!(serde_json::from_str::<HostOp>(&encoded).unwrap(), op);

    let reply = Response::Host {
        reply: Reply::PrLog {
            check: "test".into(),
            excerpt: "error: failed".into(),
            truncated: true,
        },
    };
    let wire = serde_json::to_string(&reply).unwrap();
    let decoded: Response = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, reply);
}
