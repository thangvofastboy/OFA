use super::*;
use control::{ControlCommand, DiscordCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

#[test]
fn discord_shows_status_by_default_and_takes_ids() {
    let discord = ControlCommand::Discord;
    assert_eq!(command(&["discord"]), discord(DiscordCommand::Status));
    assert_eq!(
        command(&["discord", "token"]),
        discord(DiscordCommand::Token)
    );
    assert_eq!(
        command(&["discord", "allow", "123456789012345678"]),
        discord(DiscordCommand::Allow {
            user: "123456789012345678".into()
        })
    );
    assert_eq!(
        command(&["discord", "link", "123456789012345678", "--json"]),
        discord(DiscordCommand::Link {
            channel: "123456789012345678".into()
        })
    );
    assert_eq!(
        command(&["discord", "unlink"]),
        discord(DiscordCommand::Unlink)
    );
}

#[test]
fn discord_needs_its_id_and_has_no_other_verbs() {
    assert!(matches!(
        parse(&["discord", "link"]),
        Err(CliError::MissingArgument { .. })
    ));
    assert!(matches!(
        parse(&["discord", "send"]),
        Err(CliError::UnknownCommand {
            family: "discord",
            ..
        })
    ));
}
