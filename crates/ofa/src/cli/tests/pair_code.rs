use super::*;
use control::{ControlCommand, RemoteCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn pair_code_is_a_remote_verb_with_the_shared_flags() {
    for args in [
        &["remote", "pair-code"][..],
        &["remote", "pair-code", "--json"],
        &["remote", "pair-code", "--window", "1"],
    ] {
        assert_eq!(
            parse(args).unwrap().command,
            ControlCommand::Remote(RemoteCommand::PairCode),
            "{args:?}"
        );
    }
    assert!(parse(&["remote", "pair-code", "extra"]).is_err());
}
