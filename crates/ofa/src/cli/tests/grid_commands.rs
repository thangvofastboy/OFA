use super::*;
use control::{ControlCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn grid_opens_with_or_without_the_verb() {
    for args in [&["grid"][..], &["grid", "open"], &["grid", "--json"]] {
        assert_eq!(
            parse(args).unwrap().command,
            ControlCommand::Grid,
            "{args:?}"
        );
    }
    let invocation = parse(&["grid", "open", "--json", "--window", "2"]).unwrap();
    assert_eq!(invocation.command, ControlCommand::Grid);
    assert!(invocation.json);
    assert_eq!(invocation.window, Some(2));
}

#[test]
fn grid_refuses_other_verbs() {
    assert!(parse(&["grid", "close"]).is_err());
    assert!(parse(&["grid", "open", "extra"]).is_err());
}
