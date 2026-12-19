//! `favorite`: the agents starred in the running app, which its agents
//! panel and the phone list first. `on` and `off` star or unstar the agent
//! in a pane; `status` lists the starred panes.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FavoriteCommand {
    /// Star (`true`) or unstar the agent in `pane`, default the caller's own
    /// (`HERDR_PANE_ID`).
    Set {
        favorite: bool,
        pane: Option<String>,
    },
    /// The panes starred on the window's host.
    Status,
}

pub(super) fn favorite(args: &mut Args) -> Result<FavoriteCommand, CliError> {
    // The option first, so its value is never taken for the verb.
    let pane = args.text_option("--pane")?;
    let verb = args.verb();
    let word = match &verb {
        None => "status",
        Some(verb) => verb.to_str().unwrap_or_default(),
    };
    Ok(match word {
        "on" | "off" => FavoriteCommand::Set {
            favorite: word == "on",
            pane,
        },
        "status" if pane.is_none() => FavoriteCommand::Status,
        "status" => {
            return Err(CliError::Unexpected {
                command: args.name(),
                argument: "--pane".into(),
            });
        }
        _ => return Err(unknown("favorite", verb.unwrap_or_default())),
    })
}
