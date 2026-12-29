use super::*;
use control::{AutostartCommand, ControlCommand};

fn command(args: &[&str]) -> ControlCommand {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

#[test]
fn autostart_reads_by_default_and_turning_it_on_or_off_is_a_verb() {
    for (args, expected) in [
        (&["autostart"][..], AutostartCommand::Status),
        (&["autostart", "status"], AutostartCommand::Status),
        (&["autostart", "enable"], AutostartCommand::Enable),
        (
            &["autostart", "disable", "--json"],
            AutostartCommand::Disable,
        ),
    ] {
        assert_eq!(
            command(args),
            ControlCommand::Autostart(expected),
            "{args:?}"
        );
    }
    assert!(LaunchOptions::parse(["autostart", "now"]).is_err());
    assert!(matches!(
        command(&["autostart", "--help"]),
        ControlCommand::Help(Some("autostart"))
    ));
}
