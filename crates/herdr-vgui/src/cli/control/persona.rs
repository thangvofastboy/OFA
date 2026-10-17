//! `persona`: the bundled agent personas, answered here.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PersonaCommand {
    List,
    /// Print one persona's role text, by id.
    Show(String),
}

pub(super) fn persona(args: &mut Args) -> Result<PersonaCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(PersonaCommand::List);
    };
    Ok(match verb.to_str() {
        Some("list") => PersonaCommand::List,
        Some("show") => PersonaCommand::Show(args.required_text("ID")?),
        _ => return Err(unknown("persona", verb)),
    })
}
