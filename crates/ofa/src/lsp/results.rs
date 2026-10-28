//! The requests and results of a language server's richer answers: hover
//! text, the places a symbol is used, a rename's edits across files, the
//! signature of the call being typed, and the code actions offered at the
//! caret. Like `protocol`, only the shapes the editor uses are read, and
//! everything is bounded: a server's output is not trusted.
use super::protocol::{Encoding, Lines, path_of};
use serde_json::{Value, json};
use std::{collections::BTreeMap, ops::Range, path::PathBuf};

/// Places a references result may name.
pub(crate) const MAX_LOCATIONS: usize = 2_000;
/// Files a workspace edit may touch, and edits in one file.
const MAX_FILES: usize = 500;
const MAX_FILE_EDITS: usize = 20_000;
/// Code actions offered at once.
const MAX_ACTIONS: usize = 50;
/// Characters of hover text kept.
const MAX_HOVER: usize = 8_000;
/// Characters of a title or label kept.
const MAX_LABEL: usize = 500;

fn bounded(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}\u{2026}", &text[..at]),
        None => text.to_owned(),
    }
}

/// Untrusted text without control characters but its line breaks.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| c == '\n' || !crate::notifications::unsafe_char(c))
        .collect()
}

pub(crate) fn references(uri: &str, position: Value) -> Value {
    json!({
        "textDocument": {"uri": uri},
        "position": position,
        "context": {"includeDeclaration": true}
    })
}

pub(crate) fn rename(uri: &str, position: Value, name: &str) -> Value {
    json!({"textDocument": {"uri": uri}, "position": position, "newName": name})
}

/// A code action request for `range`, with the diagnostics the server sent
/// that touch its lines, so quick fixes for them are offered.
pub(crate) fn code_action(uri: &str, range: Value, diagnostics: &[Value]) -> Value {
    json!({
        "textDocument": {"uri": uri},
        "range": range,
        "context": {"diagnostics": diagnostics, "triggerKind": 1}
    })
}

/// The diagnostics of a `publishDiagnostics` notification that touch lines
/// `first..=last`, as the server sent them.
pub(crate) fn diagnostics_on(params: &Value, first: u64, last: u64) -> Vec<Value> {
    params
        .get("diagnostics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| {
            let start = item.pointer("/range/start/line").and_then(Value::as_u64);
            let end = item.pointer("/range/end/line").and_then(Value::as_u64);
            matches!((start, end), (Some(start), Some(end)) if start <= last && end >= first)
        })
        .take(32)
        .cloned()
        .collect()
}

/// A hover result's text, as plain text: Markdown and code blocks keep
/// their words, without their fences.
pub(crate) fn hover(result: &Value) -> Option<String> {
    let contents = result.get("contents")?;
    let part = |value: &Value| -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Object(object) => object
                .get("value")
                .and_then(Value::as_str)
                .map(str::to_owned),
            _ => None,
        }
    };
    let text = match contents {
        Value::Array(parts) => parts
            .iter()
            .filter_map(part)
            .collect::<Vec<_>>()
            .join("\n\n"),
        other => part(other)?,
    };
    let text: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("```"))
        .collect();
    let text = clean(text.join("\n").trim());
    (!text.is_empty()).then(|| bounded(&text, MAX_HOVER))
}

/// A place a symbol is used: its file, 0-based line and character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Location {
    pub(crate) path: PathBuf,
    pub(crate) line: u32,
    pub(crate) character: u32,
}

/// The places a references result names, by file then line.
pub(crate) fn locations(result: &Value) -> Vec<Location> {
    let mut found: Vec<Location> = result
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_LOCATIONS)
        .filter_map(|item| {
            let (uri, range) = match item.get("targetUri") {
                Some(uri) => (uri, item.get("targetSelectionRange")?),
                None => (item.get("uri")?, item.get("range")?),
            };
            Some(Location {
                path: path_of(uri.as_str()?)?,
                line: u32::try_from(range.pointer("/start/line")?.as_u64()?).ok()?,
                character: u32::try_from(range.pointer("/start/character")?.as_u64()?).ok()?,
            })
        })
        .collect();
    found.sort_by(|a, b| (&a.path, a.line, a.character).cmp(&(&b.path, b.line, b.character)));
    found.dedup();
    found
}

/// One file's edits of a workspace edit, as the server gave them: ranges
/// are placed once the file's text is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FileEdits(pub(crate) Vec<(Value, String)>);

impl FileEdits {
    /// The edits placed in `lines`, last first, so applying them in order
    /// leaves earlier offsets valid.
    pub(crate) fn placed(&self, lines: &Lines, encoding: Encoding) -> Vec<(Range<usize>, String)> {
        let mut placed: Vec<(Range<usize>, String)> = self
            .0
            .iter()
            .filter_map(|(range, text)| Some((lines.range(range, encoding)?, text.clone())))
            .collect();
        placed.sort_by_key(|edit| std::cmp::Reverse(edit.0.start));
        placed
    }
}

/// A workspace edit's text edits, by file. Both `changes` and
/// `documentChanges` forms are read; creating, renaming or deleting files
/// is not done.
pub(crate) fn workspace_edit(edit: &Value) -> BTreeMap<PathBuf, FileEdits> {
    let mut files: BTreeMap<PathBuf, FileEdits> = BTreeMap::new();
    let mut add = |uri: &str, edits: &Value| {
        let Some(path) = path_of(uri) else {
            return;
        };
        if files.len() >= MAX_FILES && !files.contains_key(&path) {
            return;
        }
        let entry = files.entry(path).or_default();
        for item in edits.as_array().into_iter().flatten().take(MAX_FILE_EDITS) {
            if let (Some(range), Some(text)) = (
                item.get("range"),
                item.get("newText").and_then(Value::as_str),
            ) {
                entry.0.push((range.clone(), text.to_owned()));
            }
        }
    };
    if let Some(changes) = edit.get("changes").and_then(Value::as_object) {
        for (uri, edits) in changes {
            add(uri, edits);
        }
    }
    for change in edit
        .get("documentChanges")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let (Some(uri), Some(edits)) = (
            change.pointer("/textDocument/uri").and_then(Value::as_str),
            change.get("edits"),
        ) {
            add(uri, edits);
        }
    }
    files.retain(|_, edits| !edits.0.is_empty());
    files
}

/// The call being typed: its signature, and which part of the label is the
/// parameter the caret is on, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Signature {
    pub(crate) label: String,
    pub(crate) active: Option<Range<usize>>,
    pub(crate) documentation: Option<String>,
}

pub(crate) fn signature(result: &Value) -> Option<Signature> {
    let signatures = result.get("signatures")?.as_array()?;
    let chosen = result
        .get("activeSignature")
        .and_then(Value::as_u64)
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or(0);
    let signature = signatures.get(chosen).or_else(|| signatures.first())?;
    let label = bounded(&clean(signature.get("label")?.as_str()?), MAX_LABEL);
    let parameter = signature
        .get("activeParameter")
        .or_else(|| result.get("activeParameter"))
        .and_then(Value::as_u64)
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or(0);
    let active = signature
        .get("parameters")
        .and_then(Value::as_array)
        .and_then(|parameters| parameters.get(parameter))
        .and_then(|parameter| parameter.get("label"))
        .and_then(|found| match found {
            Value::String(name) => label.find(name.as_str()).map(|at| at..at + name.len()),
            // Offsets in UTF-16 units of the label.
            Value::Array(bounds) => {
                let unit = |index: usize| {
                    let units = usize::try_from(bounds.get(index)?.as_u64()?).ok()?;
                    Some(crate::code_view::buffer::from_utf16(&label, units))
                };
                Some(unit(0)?..unit(1)?)
            }
            _ => None,
        })
        .filter(|range| range.start <= range.end && range.end <= label.len());
    let documentation = signature.get("documentation").and_then(|docs| match docs {
        Value::String(text) => Some(text.clone()),
        Value::Object(object) => object
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_owned),
        _ => None,
    });
    Some(Signature {
        label,
        active,
        documentation: documentation
            .map(|text| bounded(&clean(text.trim()), MAX_LABEL))
            .filter(|text| !text.is_empty()),
    })
}

/// A code action the server offered: what it is called, and the edit it
/// makes or the command it runs, or both.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Action {
    pub(crate) title: String,
    pub(crate) edit: Option<Value>,
    pub(crate) command: Option<Value>,
    /// The server marked it the one to take.
    pub(crate) preferred: bool,
}

pub(crate) fn code_actions(result: &Value) -> Vec<Action> {
    let mut found: Vec<Action> = result
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_ACTIONS)
        .filter_map(|item| {
            let title = bounded(&clean(item.get("title")?.as_str()?), MAX_LABEL);
            // A bare Command has its name where an action has a command.
            let bare = item.get("command").is_some_and(Value::is_string);
            let command = match bare {
                true => Some(json!({
                    "command": item.get("command")?,
                    "arguments": item.get("arguments").cloned().unwrap_or(Value::Null),
                })),
                false => item.get("command").cloned(),
            };
            Some(Action {
                title,
                edit: item.get("edit").cloned(),
                command,
                preferred: item.get("isPreferred").and_then(Value::as_bool) == Some(true),
            })
        })
        .filter(|action| action.edit.is_some() || action.command.is_some())
        .collect();
    found.sort_by_key(|action| !action.preferred);
    found
}

/// The `workspace/executeCommand` parameters of an action's command.
pub(crate) fn execute(command: &Value) -> Option<Value> {
    let name = command.get("command")?.as_str()?;
    let arguments = command
        .get("arguments")
        .filter(|arguments| arguments.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    Some(json!({"command": name, "arguments": arguments}))
}

#[cfg(test)]
mod tests;
