//! What a debug session launches: the first configuration of the
//! project's `.vscode/launch.json` that names a known adapter, with
//! `${workspaceFolder}`, `${file}` and their kin filled in, or, without
//! one, the file being debugged: a Python script, a Go package, or the
//! Cargo project's binary of the same name as its folder.
use super::{
    Error,
    adapters::{self, Adapter},
};
use serde_json::{Value, json};
use std::path::Path;

/// Bytes of `launch.json` read at most.
const MAX_FILE: u64 = 1 << 20;

/// A session to start: the adapter, and the `launch` request's arguments.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Launch {
    pub(crate) adapter: Adapter,
    pub(crate) arguments: Value,
    /// What the session is called in the panel.
    pub(crate) name: String,
}

/// `text` without `//` and `/* */` comments outside strings, and without
/// trailing commas, as VS Code writes `launch.json`.
pub(crate) fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            match ch {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (ch, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(ch);
            }
            ('/', Some('/')) => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for next in chars.by_ref() {
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
            }
            _ => out.push(ch),
        }
    }
    // A comma before a closing bracket is dropped.
    let mut cleaned = String::with_capacity(out.len());
    let bytes: Vec<char> = out.chars().collect();
    let mut in_string = false;
    for (index, &ch) in bytes.iter().enumerate() {
        if ch == '"' && (index == 0 || bytes[index - 1] != '\\') {
            in_string = !in_string;
        }
        if ch == ',' && !in_string {
            let next = bytes[index + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some(']' | '}')) {
                continue;
            }
        }
        cleaned.push(ch);
    }
    cleaned
}

/// `value` with VS Code's variables filled in, in every string it holds.
fn substitute(value: &Value, root: &Path, file: &Path) -> Value {
    match value {
        Value::String(text) => {
            let name = file
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("");
            let folder = file.parent().unwrap_or(root);
            Value::String(
                text.replace("${workspaceFolder}", &root.to_string_lossy())
                    .replace("${workspaceRoot}", &root.to_string_lossy())
                    .replace("${fileDirname}", &folder.to_string_lossy())
                    .replace("${fileBasenameNoExtension}", name)
                    .replace("${file}", &file.to_string_lossy()),
            )
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| substitute(item, root, file))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), substitute(item, root, file)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The first known configuration of `launch.json`'s `text`.
pub(crate) fn from_file(text: &str, root: &Path, file: &Path) -> Result<Option<Launch>, Error> {
    let json: Value = serde_json::from_str(&strip_jsonc(text)).map_err(Error::LaunchFile)?;
    Ok(json
        .get("configurations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|config| config.get("request").and_then(Value::as_str) == Some("launch"))
        .find_map(|config| {
            let adapter = adapters::for_type(config.get("type")?.as_str()?)?;
            let name = config
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(adapter.kind)
                .chars()
                .take(80)
                .collect();
            Some(Launch {
                adapter,
                arguments: substitute(config, root, file),
                name,
            })
        }))
}

/// What debugging `file` runs when the project names nothing.
pub(crate) fn for_file(root: &Path, file: &Path) -> Result<Launch, Error> {
    let kind =
        adapters::type_of(file).ok_or_else(|| Error::NoAdapter(file.display().to_string()))?;
    let adapter = adapters::for_type(kind).ok_or_else(|| Error::NoAdapter(kind.to_owned()))?;
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let arguments = match kind {
        "python" => {
            json!({"program": file, "cwd": root, "console": "internalConsole", "justMyCode": true})
        }
        "go" => json!({"mode": "debug", "program": file.parent().unwrap_or(root)}),
        // A Cargo project's binary is named after its folder.
        _ => {
            let binary = root
                .join("target/debug")
                .join(root.file_name().unwrap_or_default());
            json!({"program": binary, "cwd": root})
        }
    };
    Ok(Launch {
        adapter,
        arguments,
        name,
    })
}

/// The launch for debugging `file` in the project at `root`. Blocking: it
/// reads `launch.json`.
pub(crate) fn find(root: &Path, file: &Path) -> Result<Launch, Error> {
    let path = root.join(".vscode/launch.json");
    let text = std::fs::metadata(&path)
        .ok()
        .filter(|metadata| metadata.is_file() && metadata.len() <= MAX_FILE)
        .and_then(|_| std::fs::read_to_string(&path).ok());
    if let Some(text) = text
        && let Some(launch) = from_file(&text, root, file)?
    {
        return Ok(launch);
    }
    for_file(root, file)
}

#[cfg(test)]
mod tests;
