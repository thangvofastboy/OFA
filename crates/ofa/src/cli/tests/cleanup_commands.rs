use super::*;
use control::{CleanupCommand, ControlCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

#[test]
fn cleanup_reads_its_status_by_default() {
    let status = |wait| ControlCommand::Cleanup(CleanupCommand::Status { wait });
    assert_eq!(command(&["cleanup"]), status(0));
    assert_eq!(command(&["cleanup", "status"]), status(0));
    assert_eq!(command(&["cleanup", "--wait", "30"]), status(30));
    assert_eq!(
        command(&["cleanup", "status", "--wait", "600"]),
        status(600)
    );
    assert_eq!(command(&["cleanup", "--wait", "5", "status"]), status(5));
}

#[test]
fn cleanup_opens_and_takes_the_shared_options() {
    assert_eq!(
        parse(&["cleanup", "open", "--json", "--window", "3"]).unwrap(),
        Invocation {
            command: ControlCommand::Cleanup(CleanupCommand::Open),
            json: true,
            window: Some(3),
        }
    );
    assert_eq!(
        parse(&["cleanup", "--help"]).unwrap().command,
        ControlCommand::Help(Some("cleanup"))
    );
}

#[test]
fn cleanup_has_no_way_to_delete_or_confirm() {
    for verb in ["delete", "remove", "confirm", "clean", "scan", "tick"] {
        assert!(
            matches!(
                parse(&["cleanup", verb]),
                Err(CliError::UnknownCommand {
                    family: "cleanup",
                    ..
                })
            ),
            "{verb}"
        );
    }
}

#[test]
fn a_wait_must_be_a_number_within_the_bound_and_belongs_to_status() {
    for args in [
        &["cleanup", "--wait", "601"][..],
        &["cleanup", "--wait", "soon"],
        &["cleanup", "--wait"],
        &["cleanup", "--wait", "-1"],
        &["cleanup", "open", "--wait", "5"],
        &["cleanup", "status", "extra"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}

#[test]
fn cleanup_auto_reads_and_takes_the_shared_options() {
    let auto = ControlCommand::Cleanup(CleanupCommand::Auto);
    assert_eq!(command(&["cleanup", "auto"]), auto);
    assert_eq!(command(&["cleanup", "auto", "status"]), auto);
    assert_eq!(
        parse(&["cleanup", "auto", "status", "--json", "--window", "3"]).unwrap(),
        Invocation {
            command: auto,
            json: true,
            window: Some(3),
        }
    );
}

#[test]
fn cleanup_auto_cannot_turn_on_run_or_wait() {
    for args in [
        &["cleanup", "auto", "on"][..],
        &["cleanup", "auto", "run"],
        &["cleanup", "auto", "enable"],
        &["cleanup", "auto", "cancel"],
        &["cleanup", "auto", "--wait", "5"],
        &["cleanup", "auto", "status", "extra"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}
