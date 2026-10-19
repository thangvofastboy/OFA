//! `message`: ask the user to let one agent type a line into another's
//! pane. The app asks first; no command types anything by itself.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageCommand {
    Send { to: String, text: String },
}

pub(super) fn message(args: &mut Args) -> Result<MessageCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Err(CliError::MissingArgument {
            command: "message",
            what: "send",
        });
    };
    Ok(match verb.to_str() {
        Some("send") => {
            let to = args
                .option("--to")?
                .ok_or(CliError::MissingArgument {
                    command: "message",
                    what: "--to PANE",
                })
                .and_then(super::super::args::utf8)?;
            MessageCommand::Send {
                to,
                text: args.words()?.ok_or(CliError::InvalidValue("TEXT"))?,
            }
        }
        _ => return Err(unknown("message", verb)),
    })
}
