//! `favorite`: list or toggle favorite agent panes (`ofa favorite [status|on|off] [--pane ID]`).

use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FavoriteCommand {
    Status,
    Set {
        pane: Option<String>,
        favorite: bool,
    },
}

pub(super) fn favorite(args: &mut Args) -> Result<FavoriteCommand, CliError> {
    let pane = args.text_option("--pane")?;
    let verb = args.verb();
    let word = match &verb {
        None => "status",
        Some(verb) => verb.to_str().unwrap_or_default(),
    };
    Ok(match word {
        "status" if pane.is_none() => FavoriteCommand::Status,
        "status" => {
            return Err(CliError::Unexpected {
                command: args.name(),
                argument: "--pane".into(),
            });
        }
        "on" => FavoriteCommand::Set {
            pane,
            favorite: true,
        },
        "off" => FavoriteCommand::Set {
            pane,
            favorite: false,
        },
        _ => return Err(unknown("favorite", verb.unwrap_or_default())),
    })
}
