use super::*;
use control::{ControlCommand, FavoriteCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

fn set(favorite: bool, pane: Option<&str>) -> ControlCommand {
    ControlCommand::Favorite(FavoriteCommand::Set {
        favorite,
        pane: pane.map(str::to_owned),
    })
}

#[test]
fn favorite_lists_by_default_and_stars_or_unstars_a_pane() {
    let status = ControlCommand::Favorite(FavoriteCommand::Status);
    assert_eq!(command(&["favorite"]), status);
    assert_eq!(command(&["favorite", "status"]), status);
    assert_eq!(command(&["favorite", "on"]), set(true, None));
    assert_eq!(command(&["favorite", "off"]), set(false, None));
    assert_eq!(
        command(&["favorite", "on", "--pane", "w1:p2"]),
        set(true, Some("w1:p2"))
    );
    assert_eq!(
        command(&["favorite", "--pane", "p3", "off"]),
        set(false, Some("p3"))
    );
}

#[test]
fn favorite_takes_the_shared_options() {
    assert_eq!(
        parse(&["favorite", "on", "--json", "--window", "3"]).unwrap(),
        Invocation {
            command: set(true, None),
            json: true,
            window: Some(3),
        }
    );
    assert_eq!(
        parse(&["favorite", "--help"]).unwrap().command,
        ControlCommand::Help(Some("favorite"))
    );
}

#[test]
fn favorite_rejects_unknown_verbs_and_misplaced_options() {
    for args in [
        &["favorite", "toggle"][..],
        &["favorite", "status", "--pane", "p1"],
        &["favorite", "on", "--pane"],
        &["favorite", "on", "extra"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
    assert!(matches!(
        parse(&["favorite", "star"]),
        Err(CliError::UnknownCommand {
            family: "favorite",
            ..
        })
    ));
}
