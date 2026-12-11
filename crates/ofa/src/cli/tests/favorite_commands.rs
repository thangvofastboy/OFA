use super::*;
use control::{ControlCommand, FavoriteCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

#[test]
fn favorite_parses_status_on_and_off() {
    assert_eq!(
        command(&["favorite"]),
        ControlCommand::Favorite(FavoriteCommand::Status)
    );
    assert_eq!(
        command(&["favorite", "status"]),
        ControlCommand::Favorite(FavoriteCommand::Status)
    );
    assert_eq!(
        command(&["favorite", "on"]),
        ControlCommand::Favorite(FavoriteCommand::Set {
            pane: None,
            favorite: true
        })
    );
    assert_eq!(
        command(&["favorite", "off", "--pane", "w1:p2"]),
        ControlCommand::Favorite(FavoriteCommand::Set {
            pane: Some("w1:p2".into()),
            favorite: false
        })
    );
    assert!(parse(&["favorite", "--help"]).is_ok());
}

#[test]
fn favorite_rejects_bad_arguments() {
    for args in [
        &["favorite", "status", "--pane", "w1:p2"][..],
        &["favorite", "toggle"],
        &["favorite", "on", "--pane"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}
