//! The messages OFA sends a language server and the results it reads
//! back, as plain JSON: only the few shapes the editor uses are built or
//! read, so no full schema is carried. Offsets are bytes of the editor's
//! text; positions are a line and a character counted in the encoding the
//! server agreed to, UTF-16 unless it chose UTF-8. Everything read is
//! bounded, since a server's output is not trusted.
use serde_json::{Value, json};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Diagnostics kept for one file; the rest are dropped.
pub(crate) const MAX_DIAGNOSTICS: usize = 500;
/// Completions offered at once.
pub(crate) const MAX_COMPLETIONS: usize = 200;
/// Edits a formatting result may hold.
const MAX_EDITS: usize = 20_000;
/// Characters of a message or label kept.
const MAX_TEXT: usize = 2_000;

/// How a server counts characters within a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Encoding {
    #[default]
    Utf16,
    Utf8,
}

/// A text's line starts, to turn byte offsets into positions and back.
pub(crate) struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Self { text, starts }
    }

    fn line(&self, row: usize) -> &'a str {
        let start = self.starts[row];
        let end = self
            .starts
            .get(row + 1)
            .map_or(self.text.len(), |next| next - 1);
        &self.text[start..end.max(start)]
    }

    /// The position of byte `offset`.
    pub(crate) fn position(&self, offset: usize, encoding: Encoding) -> Value {
        let offset = offset.min(self.text.len());
        let row = self.starts.partition_point(|start| *start <= offset) - 1;
        let before = &self.text[self.starts[row]..offset];
        let character = match encoding {
            Encoding::Utf8 => before.len(),
            Encoding::Utf16 => before.encode_utf16().count(),
        };
        json!({"line": row, "character": character})
    }

    /// The byte offset of `position`, clamped to its line, or `None` when
    /// it is not a position at all. A line past the end is the end.
    pub(crate) fn offset(&self, position: &Value, encoding: Encoding) -> Option<usize> {
        let row = usize::try_from(position.get("line")?.as_u64()?).ok()?;
        let character = usize::try_from(position.get("character")?.as_u64()?).ok()?;
        if row >= self.starts.len() {
            return Some(self.text.len());
        }
        let line = self.line(row);
        let start = self.starts[row];
        let within = match encoding {
            Encoding::Utf8 => {
                let mut at = character.min(line.len());
                while !line.is_char_boundary(at) {
                    at -= 1;
                }
                at
            }
            Encoding::Utf16 => {
                let mut units = 0;
                line.char_indices()
                    .find(|(_, ch)| {
                        let past = units >= character;
                        units += ch.len_utf16();
                        past
                    })
                    .map_or(line.len(), |(at, _)| at)
            }
        };
        Some(start + within)
    }

    pub(crate) fn range(&self, range: &Value, encoding: Encoding) -> Option<Range<usize>> {
        let start = self.offset(range.get("start")?, encoding)?;
        let end = self.offset(range.get("end")?, encoding)?;
        Some(start.min(end)..end.max(start))
    }
}

/// `text` cut to `MAX_TEXT` characters.
fn bounded(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => format!("{}\u{2026}", &text[..at]),
        None => text.to_owned(),
    }
}

/// The `file://` URI of `path`, which must be absolute.
pub(crate) fn uri(path: &Path) -> Option<String> {
    url::Url::from_file_path(path).ok().map(String::from)
}

/// The local path a `file://` URI names.
pub(crate) fn path_of(uri: &str) -> Option<PathBuf> {
    url::Url::parse(uri).ok()?.to_file_path().ok()
}

pub(crate) fn initialize(root: &str, name: &str) -> Value {
    json!({
        "processId": std::process::id(),
        "clientInfo": {"name": "OFA", "version": crate::APP_VERSION},
        "rootUri": root,
        "workspaceFolders": [{"uri": root, "name": name}],
        "capabilities": {
            "general": {"positionEncodings": ["utf-8", "utf-16"]},
            "textDocument": {
                "synchronization": {"dynamicRegistration": false, "didSave": false},
                "publishDiagnostics": {"relatedInformation": false},
                "completion": {
                    "completionItem": {"snippetSupport": false, "insertReplaceSupport": true},
                    "contextSupport": true
                },
                "definition": {"linkSupport": true},
                "formatting": {"dynamicRegistration": false},
                "hover": {"contentFormat": ["markdown", "plaintext"]},
                "references": {"dynamicRegistration": false},
                "rename": {"prepareSupport": false},
                "signatureHelp": {
                    "signatureInformation": {"parameterInformation": {"labelOffsetSupport": true}}
                },
                "codeAction": {
                    "codeActionLiteralSupport": {
                        "codeActionKind": {"valueSet": ["", "quickfix", "refactor", "source"]}
                    }
                }
            },
            "workspace": {
                "workspaceFolders": true,
                "configuration": true,
                "applyEdit": true,
                "workspaceEdit": {"documentChanges": true}
            }
        }
    })
}

/// The encoding the server chose in its `initialize` result.
pub(crate) fn encoding(result: &Value) -> Encoding {
    match result
        .pointer("/capabilities/positionEncoding")
        .and_then(Value::as_str)
    {
        Some("utf-8") => Encoding::Utf8,
        _ => Encoding::Utf16,
    }
}

/// The characters that start a completion as they are typed, as the
/// server listed them.
pub(crate) fn trigger_characters(result: &Value) -> Vec<String> {
    result
        .pointer("/capabilities/completionProvider/triggerCharacters")
        .and_then(Value::as_array)
        .map(|chars| {
            chars
                .iter()
                .filter_map(Value::as_str)
                .filter(|text| !text.is_empty() && text.len() <= 4)
                .take(16)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn did_open(uri: &str, language: &str, version: i64, text: &str) -> Value {
    json!({"textDocument": {"uri": uri, "languageId": language, "version": version, "text": text}})
}

/// The whole new text: files are bounded, so sending all of it is simpler
/// than tracking each edit, and never drifts.
pub(crate) fn did_change(uri: &str, version: i64, text: &str) -> Value {
    json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]})
}

pub(crate) fn did_close(uri: &str) -> Value {
    json!({"textDocument": {"uri": uri}})
}

pub(crate) fn at(uri: &str, position: Value) -> Value {
    json!({"textDocument": {"uri": uri}, "position": position})
}

pub(crate) fn formatting(uri: &str, tab_size: usize, spaces: bool) -> Value {
    json!({"textDocument": {"uri": uri}, "options": {"tabSize": tab_size, "insertSpaces": spaces}})
}

/// How much a diagnostic matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Severity {
    Error,
    Warning,
    Information,
    Hint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub(crate) range: Range<usize>,
    pub(crate) severity: Severity,
    pub(crate) message: String,
}

/// The file a `publishDiagnostics` notification is for.
pub(crate) fn diagnostics_uri(params: &Value) -> Option<&str> {
    params.get("uri")?.as_str()
}

/// The diagnostics of `params`, placed in `lines`, worst first.
pub(crate) fn diagnostics(params: &Value, lines: &Lines, encoding: Encoding) -> Vec<Diagnostic> {
    let mut found: Vec<Diagnostic> = params
        .get("diagnostics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_DIAGNOSTICS)
        .filter_map(|item| {
            let range = lines.range(item.get("range")?, encoding)?;
            let severity = match item.get("severity").and_then(Value::as_u64) {
                Some(2) => Severity::Warning,
                Some(3) => Severity::Information,
                Some(4) => Severity::Hint,
                _ => Severity::Error,
            };
            let message = bounded(item.get("message")?.as_str()?);
            Some(Diagnostic {
                range,
                severity,
                message,
            })
        })
        .collect();
    found.sort_by_key(|diagnostic| (diagnostic.severity, diagnostic.range.start));
    found
}

/// Where a definition is: its file and its 1-based line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) path: PathBuf,
    pub(crate) line: u32,
}

/// The first place a definition result names. A position in another file
/// cannot be placed without reading it, so only its line is kept, which
/// both encodings agree on.
pub(crate) fn definition(result: &Value) -> Option<Target> {
    let first = match result {
        Value::Array(items) => items.first()?,
        Value::Object(_) => result,
        _ => return None,
    };
    let (uri, range) = match first.get("targetUri") {
        Some(uri) => (uri, first.get("targetSelectionRange")?),
        None => (first.get("uri")?, first.get("range")?),
    };
    let line = range.pointer("/start/line")?.as_u64()?;
    Some(Target {
        path: path_of(uri.as_str()?)?,
        line: u32::try_from(line).ok()?.saturating_add(1),
    })
}

/// One completion offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Completion {
    pub(crate) label: String,
    pub(crate) detail: Option<String>,
    /// What the list is narrowed by as the word grows.
    pub(crate) filter: String,
    pub(crate) text: String,
    /// The text it replaces, when the server said; else the word before
    /// the caret.
    pub(crate) range: Option<Range<usize>>,
}

/// A snippet's plain text: placeholders keep their default, tab stops go.
fn plain(snippet: &str) -> String {
    let mut out = String::with_capacity(snippet.len());
    let mut chars = snippet.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.extend(chars.next()),
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    chars.next();
                }
            }
            '$' if chars.peek() == Some(&'{') => {
                chars.next();
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    chars.next();
                }
                if chars.peek() == Some(&':') {
                    chars.next();
                }
                // Only `${` opens a nested placeholder; a bare brace is text.
                let mut depth = 1;
                while let Some(inner) = chars.next() {
                    match inner {
                        '\\' => out.extend(chars.next()),
                        '$' if chars.peek() == Some(&'{') => {
                            chars.next();
                            while chars
                                .peek()
                                .is_some_and(|c| c.is_ascii_digit() || *c == ':')
                            {
                                chars.next();
                            }
                            depth += 1;
                        }
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => out.push(inner),
                    }
                }
            }
            _ => out.push(ch),
        }
    }
    out
}

/// The completions of `result`, in the server's order of preference.
pub(crate) fn completions(result: &Value, lines: &Lines, encoding: Encoding) -> Vec<Completion> {
    let items = match result {
        Value::Array(items) => items,
        Value::Object(list) => match list.get("items").and_then(Value::as_array) {
            Some(items) => items,
            None => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut found: Vec<(String, Completion)> = items
        .iter()
        .take(MAX_COMPLETIONS * 10)
        .filter_map(|item| {
            let label = bounded(item.get("label")?.as_str()?);
            let snippet = item.get("insertTextFormat").and_then(Value::as_u64) == Some(2);
            let edit = item.get("textEdit");
            let (text, range) = match edit {
                Some(edit) => {
                    let range = edit.get("range").or_else(|| edit.get("insert"))?;
                    (
                        edit.get("newText")?.as_str()?.to_owned(),
                        lines.range(range, encoding),
                    )
                }
                None => (
                    item.get("insertText")
                        .and_then(Value::as_str)
                        .unwrap_or(&label)
                        .to_owned(),
                    None,
                ),
            };
            let text = if snippet { plain(&text) } else { text };
            let sort = item
                .get("sortText")
                .and_then(Value::as_str)
                .unwrap_or(&label)
                .to_owned();
            let filter = item
                .get("filterText")
                .and_then(Value::as_str)
                .unwrap_or(&label)
                .to_owned();
            let detail = item.get("detail").and_then(Value::as_str).map(bounded);
            Some((
                sort,
                Completion {
                    label,
                    detail,
                    filter,
                    text,
                    range,
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
        .into_iter()
        .take(MAX_COMPLETIONS)
        .map(|(_, completion)| completion)
        .collect()
}

/// The edits of a formatting result, placed in `lines`, last first, so
/// applying them in order leaves the earlier offsets valid.
pub(crate) fn edits(
    result: &Value,
    lines: &Lines,
    encoding: Encoding,
) -> Vec<(Range<usize>, String)> {
    let mut found: Vec<(Range<usize>, String)> = result
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_EDITS)
        .filter_map(|edit| {
            Some((
                lines.range(edit.get("range")?, encoding)?,
                edit.get("newText")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    found.sort_by_key(|edit| std::cmp::Reverse(edit.0.start));
    found
}

#[cfg(test)]
mod tests;
