//! `logs`, answered by this process from the app's log files.
use super::Output;
use crate::diagnostics::{Record, Tail, log_file, previous_log_file};
use std::{path::Path, sync::Arc};

const MAX_RELAY_LINES: usize = 200;
const MAX_RELAY_BYTES: usize = 64 * 1024;

pub(crate) fn logs(
    path: bool,
    lines: usize,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    let current = log_file().ok_or(crate::Error::MissingStateRoot)?;
    let previous = previous_log_file(&current);
    if path {
        return Output::data(
            current.display().to_string(),
            &serde_json::json!({
                "path": current.display().to_string(),
                "previous": previous.display().to_string(),
            }),
        );
    }
    let relayed = context.is_relayed();
    let cap = if relayed {
        lines.min(MAX_RELAY_LINES)
    } else {
        lines
    };
    let records = tail(&previous, &current, cap)?;
    if records.is_empty() {
        return Ok(Output::message("No log yet").nothing());
    }
    let records: Vec<&Record> = records.iter().map(Arc::as_ref).collect();
    let raw = lines_of(&records);
    if relayed {
        let redacted = bound_utf8(&super::diagnostics::redact_text(&raw), MAX_RELAY_BYTES);
        let lines_out: Vec<&str> = redacted.lines().collect();
        return Output::data(
            redacted.clone(),
            &serde_json::json!({ "lines": lines_out, "redacted": true }),
        );
    }
    Output::data(raw, &records)
}

pub(super) fn bound_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut start = text.len() - max_bytes;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

/// The newest `lines` records, oldest first, reaching into the rotated file
/// only when the current one was read whole and has fewer: a reader keeps
/// the end of a long file, and older records must never stand in for the
/// newer ones it skipped.
pub(super) fn tail(
    previous: &Path,
    current: &Path,
    lines: usize,
) -> crate::Result<Vec<Arc<Record>>> {
    let mut records = read(current)?;
    let whole = std::fs::metadata(current).map_or(true, |metadata| {
        metadata.len() <= crate::diagnostics::TAIL_BYTES
    });
    if records.len() < lines && records.len() < crate::diagnostics::TAIL_RECORDS && whole {
        let mut older = read(previous)?;
        older.append(&mut records);
        records = older;
    }
    let skip = records.len().saturating_sub(lines);
    records.drain(..skip);
    Ok(records)
}

fn read(path: &Path) -> crate::Result<Vec<Arc<Record>>> {
    let mut tail = Tail::new(path);
    tail.read().map_err(|source| crate::Error::LogRead {
        path: path.to_owned(),
        source,
    })?;
    Ok(tail.records())
}

pub(super) fn lines_of(records: &[&Record]) -> String {
    records
        .iter()
        .map(|record| record.line())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests;
