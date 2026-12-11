use super::*;
use crate::control::protocol::{
    Response,
    security::{Reply, SecurityOp, SecurityRepoInfo},
};
use control::{ControlCommand, SecurityCommand};

fn command(args: &[&str]) -> ControlCommand {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

#[test]
fn parses_security_list_and_filters() {
    assert_eq!(
        command(&["security"]),
        ControlCommand::Security(SecurityCommand::List {
            repo: None,
            min_severity: None,
        })
    );
    assert_eq!(
        command(&[
            "security",
            "list",
            "--repo",
            "penso/app",
            "--min-severity",
            "HIGH"
        ]),
        ControlCommand::Security(SecurityCommand::List {
            repo: Some("penso/app".into()),
            min_severity: Some("HIGH".into()),
        })
    );
    assert!(LaunchOptions::parse(["security", "dismiss"]).is_err());
    assert!(LaunchOptions::parse(["security", "--min-severity", "extreme"]).is_err());
}

#[test]
fn security_protocol_round_trip() {
    let op = SecurityOp::List {
        repo: Some("owner/repo".into()),
        min_severity: Some("high".into()),
    };
    let wire = serde_json::to_string(&op).unwrap();
    assert_eq!(serde_json::from_str::<SecurityOp>(&wire).unwrap(), op);

    let reply = Response::Security {
        reply: Reply::Alerts {
            repos: vec![SecurityRepoInfo {
                name: "owner/repo".into(),
                status: "open".into(),
                error: None,
                total: 0,
                alerts: Vec::new(),
            }],
            updated_at: Some("2026-01-01T00:00:00Z".into()),
        },
    };
    let encoded = serde_json::to_string(&reply).unwrap();
    assert_eq!(serde_json::from_str::<Response>(&encoded).unwrap(), reply);
}
