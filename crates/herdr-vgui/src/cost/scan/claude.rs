//! Claude Code transcript lines. An assistant line carries the response's
//! `message.usage`; one response is written as several lines, one per
//! content block, sharing `message.id` and `requestId`, which therefore name
//! it for de-duplication.
use super::{Line, LineState, Usage, mentions, timestamp};
use crate::ledger::Tokens;
use serde::Deserialize;

/// The model Claude Code names its own placeholder responses, which no
/// service billed.
const SYNTHETIC: &str = "<synthetic>";

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: Option<String>,
    cwd: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Counts>,
}

#[derive(Deserialize)]
struct Counts {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

pub(super) fn line(line: &[u8], state: &mut LineState) -> Line {
    if !mentions(line, b"\"usage\"") {
        return Line::Other;
    }
    let Ok(record) = serde_json::from_slice::<Record>(line) else {
        return Line::Invalid;
    };
    if let Some(cwd) = record.cwd.as_ref().filter(|cwd| !cwd.is_empty()) {
        state.cwd = Some(cwd.clone());
    }
    if record.kind.as_deref() != Some("assistant") {
        return Line::Other;
    }
    let Some(message) = record.message else {
        return Line::Invalid;
    };
    let (Some(counts), Some(model)) = (message.usage, message.model) else {
        return Line::Other;
    };
    if model == SYNTHETIC {
        return Line::Other;
    }
    let tokens = Tokens {
        input: counts.input_tokens,
        output: counts.output_tokens,
        cache_read: counts.cache_read_input_tokens,
        cache_write: counts.cache_creation_input_tokens,
    };
    if tokens.total() == 0 {
        return Line::Other;
    }
    let dedupe_key = match (message.id, record.request_id) {
        (Some(id), Some(request)) => format!("claude:{id}:{request}"),
        (Some(id), None) => format!("claude:{id}"),
        // The reader names it by its place in the file.
        _ => String::new(),
    };
    Line::Usage(Usage {
        dedupe_key,
        at: timestamp(record.timestamp.as_deref()),
        model,
        cwd: state.cwd.clone(),
        tokens,
    })
}
