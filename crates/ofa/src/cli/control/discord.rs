//! `discord`: link an agent's tab to a Discord channel. Setup (token, who
//! may give orders, on or off) is answered here from the app's own files;
//! `link` and `unlink` are for the running app, from inside the agent's pane.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscordCommand {
    Allow {
        user: String,
    },
    Disable,
    Disallow {
        user: String,
    },
    Enable,
    /// Remove the saved bot token from the keyring.
    Forget,
    Link {
        channel: String,
    },
    Status,
    /// Save the bot token read from standard input.
    Token,
    Unlink,
}

pub(super) fn discord(args: &mut Args) -> Result<DiscordCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(DiscordCommand::Status);
    };
    Ok(match verb.to_str() {
        Some("status") => DiscordCommand::Status,
        Some("token") => DiscordCommand::Token,
        Some("forget") => DiscordCommand::Forget,
        Some("enable") => DiscordCommand::Enable,
        Some("disable") => DiscordCommand::Disable,
        Some("unlink") => DiscordCommand::Unlink,
        Some("allow") => DiscordCommand::Allow {
            user: args.required_text("USER_ID")?,
        },
        Some("disallow") => DiscordCommand::Disallow {
            user: args.required_text("USER_ID")?,
        },
        Some("link") => DiscordCommand::Link {
            channel: args.required_text("CHANNEL_ID")?,
        },
        _ => return Err(unknown("discord", verb)),
    })
}
