use super::*;
use control::{ControlCommand, RemoteCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn peers_is_a_remote_verb_with_the_shared_flags() {
    for args in [
        &["remote", "peers"][..],
        &["remote", "peers", "--json"],
        &["remote", "peers", "--window", "1"],
    ] {
        let invocation = parse(args).unwrap();
        assert_eq!(
            invocation.command,
            ControlCommand::Remote(RemoteCommand::Peers),
            "{args:?}"
        );
    }
    assert!(parse(&["remote", "peers", "extra"]).is_err());
}
