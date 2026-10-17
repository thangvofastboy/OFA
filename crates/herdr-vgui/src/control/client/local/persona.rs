//! `persona`, answered by this process from the personas compiled into it.
use super::Output;
use crate::{
    cli::control::PersonaCommand,
    control::ErrorCode,
    i18n::tr,
    personas::{self, Persona},
};
use serde::Serialize;

/// A persona as `--json` prints it; `body` only for `show`.
#[derive(Debug, PartialEq, Serialize)]
pub(super) struct Shown {
    pub id: &'static str,
    pub name: &'static str,
    pub emoji: Option<&'static str>,
    pub description: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<&'static str>,
}

impl Shown {
    fn new(persona: &'static Persona, body: bool) -> Self {
        Self {
            id: persona.id,
            name: tr(persona.name),
            emoji: persona.emoji,
            description: tr(persona.description),
            body: body.then_some(persona.body),
        }
    }
}

pub(in crate::control::client) fn persona(command: &PersonaCommand) -> crate::Result<Output> {
    match command {
        PersonaCommand::List => list(),
        PersonaCommand::Show(id) => show(id),
    }
}

fn list() -> crate::Result<Output> {
    let shown: Vec<Shown> = personas::all()
        .iter()
        .map(|persona| Shown::new(persona, false))
        .collect();
    let text = shown
        .iter()
        .map(|persona| {
            format!(
                "{:<26}{:<26}{}",
                persona.id, persona.name, persona.description
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Output::data(text, &shown)
}

fn show(id: &str) -> crate::Result<Output> {
    let persona = personas::find(id).ok_or_else(|| crate::Error::ControlRejected {
        code: ErrorCode::NotFound,
        message: format!(
            "No persona {}; `herdr-vgui persona list` names them",
            crate::control::client::printable(id, 64)
        ),
    })?;
    Output::data(persona.body.trim_end(), &Shown::new(persona, true))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
