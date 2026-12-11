//! Bounded red/green tool diffs parsed from `Edit`, `MultiEdit`, and `Write`
//! `tool_use` inputs in Claude Code transcripts. Every line is stripped of
//! control/bidi characters and bounded so hostile or huge edits cannot freeze
//! chat rendering.

use crate::notifications::unsafe_char;
use serde_json::Value;

pub(crate) const MAX_DIFF_LINES: usize = 40;
pub(crate) const MAX_DIFF_BYTES: usize = 2048;
const MAX_PATH: usize = 160;
const MAX_LINE_CHARS: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineKind {
    Removed,
    Added,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diff {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub lines: Vec<DiffLine>,
    pub truncated: bool,
}

impl Diff {
    pub(crate) fn counts_label(&self) -> String {
        format!("+{} -{}", self.added, self.removed)
    }
}

fn clean_line(raw: &str, max: usize) -> String {
    let mut kept: String = raw
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !matches!(c, '\n' | '\r') && !unsafe_char(*c))
        .take(max + 1)
        .collect();
    if kept.chars().count() > max {
        kept = kept.chars().take(max).collect();
        kept.push('\u{2026}');
    }
    kept
}

fn push_change(
    old: &str,
    new: &str,
    lines: &mut Vec<DiffLine>,
    bytes: &mut usize,
    added: &mut usize,
    removed: &mut usize,
    truncated: &mut bool,
) {
    let old_lines: Vec<&str> = if old.is_empty() {
        Vec::new()
    } else {
        old.lines().collect()
    };
    let new_lines: Vec<&str> = if new.is_empty() {
        Vec::new()
    } else {
        new.lines().collect()
    };

    let prefix = old_lines
        .iter()
        .zip(new_lines.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut suffix = 0;
    while suffix + prefix < old_lines.len()
        && suffix + prefix < new_lines.len()
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_changed = &old_lines[prefix..old_lines.len() - suffix];
    let new_changed = &new_lines[prefix..new_lines.len() - suffix];
    *removed += old_changed.len();
    *added += new_changed.len();

    for (kind, chunk) in [
        (LineKind::Removed, old_changed),
        (LineKind::Added, new_changed),
    ] {
        for raw in chunk {
            if *truncated {
                return;
            }
            let text = clean_line(raw, MAX_LINE_CHARS);
            let next_bytes = *bytes + text.len();
            if lines.len() >= MAX_DIFF_LINES || next_bytes > MAX_DIFF_BYTES {
                *truncated = true;
                return;
            }
            *bytes = next_bytes;
            lines.push(DiffLine { kind, text });
        }
    }
}

pub(crate) fn from_tool(name: &str, input: &Value) -> Option<Diff> {
    let path = clean_line(
        input.get("file_path").and_then(Value::as_str).unwrap_or(""),
        MAX_PATH,
    );
    let mut lines = Vec::new();
    let mut bytes = 0usize;
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut truncated = false;

    match name {
        "Edit" => {
            let old = input.get("old_string").and_then(Value::as_str)?;
            let new = input.get("new_string").and_then(Value::as_str)?;
            push_change(
                old,
                new,
                &mut lines,
                &mut bytes,
                &mut added,
                &mut removed,
                &mut truncated,
            );
        }
        "MultiEdit" => {
            let edits = input.get("edits").and_then(Value::as_array)?;
            for edit in edits {
                let old = edit.get("old_string").and_then(Value::as_str).unwrap_or("");
                let new = edit.get("new_string").and_then(Value::as_str).unwrap_or("");
                push_change(
                    old,
                    new,
                    &mut lines,
                    &mut bytes,
                    &mut added,
                    &mut removed,
                    &mut truncated,
                );
            }
        }
        "Write" => {
            let content = input.get("content").and_then(Value::as_str)?;
            push_change(
                "",
                content,
                &mut lines,
                &mut bytes,
                &mut added,
                &mut removed,
                &mut truncated,
            );
        }
        _ => return None,
    }

    if added == 0 && removed == 0 {
        return None;
    }

    Some(Diff {
        path,
        added,
        removed,
        lines,
        truncated,
    })
}
