use super::*;
use control::{ControlCommand, GuardCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn guard_status_is_the_default_and_takes_a_repository() {
    assert_eq!(
        parse(&["guard"]).unwrap().command,
        ControlCommand::Guard(GuardCommand::Status { repo: None })
    );
    assert_eq!(
        parse(&["guard", "status", "--repo", "/src/shop", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Guard(GuardCommand::Status {
                repo: Some("/src/shop".into()),
            }),
            json: true,
            window: None,
        }
    );
}

#[test]
fn guard_check_push_needs_the_hooks_settings() {
    assert_eq!(
        parse(&[
            "guard",
            "check-push",
            "--config",
            "/wt/.git/ofa-guard/guard.json"
        ])
        .unwrap()
        .command,
        ControlCommand::Guard(GuardCommand::CheckPush {
            config: "/wt/.git/ofa-guard/guard.json".into(),
        })
    );
    assert!(matches!(
        parse(&["guard", "check-push"]),
        Err(CliError::MissingValue("--config"))
    ));
    assert!(matches!(
        parse(&["guard", "check-push", "--config", "/c", "--repo", "/r"]),
        Err(CliError::UnknownOption(_))
    ));
    assert!(matches!(
        parse(&["guard", "status", "--config", "/c"]),
        Err(CliError::UnknownOption(_))
    ));
    assert!(matches!(
        parse(&["guard", "install"]),
        Err(CliError::UnknownCommand {
            family: "guard",
            ..
        })
    ));
}
