// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/mcp/tools.rs.
// Changes: OFA's checkpoint id check; the hints and table are OFA's.
//! The tools `ofa mcp` offers, each declared once: its description,
//! schema, hints, and the command it becomes. A tool is a typed
//! [`ControlCommand`], so it runs the same code, with the same targeting,
//! bounds, and dialogs, as the `ofa` command it is named after. The list
//! is closed: no tool reaches settings, autopilot, gates, or companies, and
//! none answers a confirmation.

mod act;
mod read;
mod tasks;

use super::{
    Error,
    arguments::Arguments,
    tool::{Annotations, Tool},
};
use crate::cli::control::ControlCommand;
use serde_json::{Map, Value, json};

/// What a tool does to the app or the world, for clients deciding whether
/// to ask the person first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Effect {
    /// Reads only.
    Reads,
    /// Shows something or keeps something, and can be undone or redone.
    Changes,
    /// Removes something, or opens a dialog where the person may.
    Removes,
}

pub(super) struct Spec {
    pub(super) name: &'static str,
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    pub(super) effect: Effect,
    /// The arguments' JSON Schema properties, besides `window`.
    pub(super) properties: fn() -> Value,
    pub(super) required: &'static [&'static str],
    pub(super) build: fn(&mut Arguments) -> Result<ControlCommand, Error>,
}

/// Every tool, read-only ones first.
pub(super) fn all() -> impl Iterator<Item = &'static Spec> {
    read::TOOLS
        .iter()
        .chain(tasks::READ)
        .chain(act::TOOLS)
        .chain(tasks::ACT)
}

pub(super) fn find(name: &str) -> Option<&'static Spec> {
    all().find(|spec| spec.name == name)
}

impl Spec {
    pub(super) fn tool(&self) -> Tool {
        let mut properties = match (self.properties)() {
            Value::Object(properties) => properties,
            _ => Map::new(),
        };
        properties.insert(
            "window".into(),
            json!({
                "type": "integer",
                "minimum": 0,
                "description": "The window to act in, by the id window_list reports. Absent: the window showing the caller's workspace, or the frontmost one.",
            }),
        );
        Tool {
            name: self.name.into(),
            title: Some(self.title.into()),
            description: self.description.into(),
            input_schema: json!({
                "type": "object",
                "properties": properties,
                "required": self.required,
                "additionalProperties": false,
            }),
            annotations: Some(Annotations {
                read_only_hint: self.effect == Effect::Reads,
                destructive_hint: self.effect == Effect::Removes,
                idempotent_hint: self.effect == Effect::Reads,
                // Pages and pull requests reach beyond this computer.
                open_world_hint: true,
            }),
        }
    }
}

/// A tool taking no arguments.
fn none() -> Value {
    json!({})
}

fn integer(description: &str, min: u64, max: u64) -> Value {
    json!({ "type": "integer", "minimum": min, "maximum": max, "description": description })
}

fn string(description: &str, max: usize) -> Value {
    json!({ "type": "string", "maxLength": max, "description": description })
}

/// The longest checkpoint id, as `checkpoint list` prints them.
const CHECKPOINT_ID: usize = 32;

/// A checkpoint id, absent or null as `None`: digits, as the CLI and the
/// app accept them.
fn checkpoint(arguments: &mut Arguments, name: &'static str) -> Result<Option<String>, Error> {
    let id = arguments.text(name, CHECKPOINT_ID)?;
    if id
        .as_deref()
        .is_some_and(|id| id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(Error::Type {
            name,
            expected: "a checkpoint id as checkpoint_list gives it",
        });
    }
    Ok(id)
}
