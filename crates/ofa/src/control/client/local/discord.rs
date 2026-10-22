//! `discord`: setup is answered here from the settings file and the keyring,
//! whether or not OFA runs. `link` and `unlink` ask the running app, which
//! knows which tab the caller's pane is in. The token is read from standard
//! input and never printed.
use super::Output;
use crate::{
    cli::control::DiscordCommand,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
    discord::{self, Settings},
};
use serde::Serialize;
use std::io::Read;

#[derive(Serialize)]
struct Report {
    allowed_users: usize,
    enabled: bool,
    token_saved: bool,
}

pub(in crate::control::client) fn discord(
    command: DiscordCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        DiscordCommand::Status => status(),
        DiscordCommand::Token => {
            let mut input = String::new();
            std::io::stdin()
                .take(1024)
                .read_to_string(&mut input)
                .map_err(crate::Error::from)?;
            discord::save_token(&input)?;
            Ok(Output::message(
                "Saved the bot token in the system keyring.",
            ))
        }
        DiscordCommand::Forget => {
            discord::clear_token()?;
            Ok(Output::message(
                "Removed the bot token from the system keyring.",
            ))
        }
        DiscordCommand::Enable => edit(|settings| {
            settings.enabled = true;
            Ok(())
        }),
        DiscordCommand::Disable => edit(|settings| {
            settings.enabled = false;
            Ok(())
        }),
        DiscordCommand::Allow { user } => edit(|settings| settings.allow(&user)),
        DiscordCommand::Disallow { user } => edit(|settings| {
            settings.disallow(&user);
            Ok(())
        }),
        DiscordCommand::Link { channel } => {
            context.act(Request::Work, WorkOp::DiscordLink { channel })
        }
        DiscordCommand::Unlink => context.act(Request::Work, WorkOp::DiscordUnlink),
    }
}

fn path() -> crate::Result<std::path::PathBuf> {
    Ok(Settings::path()?)
}

fn status() -> crate::Result<Output> {
    let settings = Settings::load(&path()?)?;
    let report = Report {
        allowed_users: settings.allowed_users.len(),
        enabled: settings.enabled,
        token_saved: matches!(discord::load_token(), Ok(Some(_))),
    };
    let text = format!(
        "Discord link: {}\nBot token in the keyring: {}\nUsers allowed to give orders: {}",
        if report.enabled {
            "on (read at start)"
        } else {
            "off"
        },
        if report.token_saved {
            "saved"
        } else {
            "not saved (`ofa discord token`)"
        },
        report.allowed_users,
    );
    Output::data(text, &report)
}

fn edit(change: impl FnOnce(&mut Settings) -> Result<(), discord::Error>) -> crate::Result<Output> {
    let path = path()?;
    let mut settings = Settings::load(&path)?;
    change(&mut settings)?;
    settings.save(&path)?;
    Ok(Output::message("Saved. OFA reads this when it starts."))
}
