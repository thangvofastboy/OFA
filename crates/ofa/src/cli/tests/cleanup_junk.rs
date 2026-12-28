//! `cleanup junk`: reads, takes `--list` and the shared options, and can
//! neither turn anything on nor run.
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

fn junk(list: bool) -> ControlCommand {
    ControlCommand::Cleanup(CleanupCommand::Junk { list })
}

#[test]
fn cleanup_junk_reads_and_takes_list_and_the_shared_options() {
    assert_eq!(command(&["cleanup", "junk"]), junk(false));
    assert_eq!(command(&["cleanup", "junk", "status"]), junk(false));
    assert_eq!(command(&["cleanup", "junk", "--list"]), junk(true));
    assert_eq!(
        command(&["cleanup", "junk", "status", "--list"]),
        junk(true)
    );
    assert_eq!(
        parse(&["cleanup", "junk", "--list", "--json", "--window", "2"]).unwrap(),
        Invocation {
            command: junk(true),
            json: true,
            window: Some(2),
        }
    );
}

#[test]
fn cleanup_junk_cannot_turn_on_run_or_wait() {
    for args in [
        &["cleanup", "junk", "on"][..],
        &["cleanup", "junk", "run"],
        &["cleanup", "junk", "stop"],
        &["cleanup", "junk", "--wait", "5"],
        &["cleanup", "junk", "status", "extra"],
        &["cleanup", "status", "--list"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}
