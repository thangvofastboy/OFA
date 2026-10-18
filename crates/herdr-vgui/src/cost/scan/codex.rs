//! Codex rollout lines. `session_meta` and `turn_context` name the session,
//! its working directory, and the model; `event_msg` lines of type
//! `token_count` report the session's running totals, often repeated
//! unchanged, so a sample is the growth since the previous total.
use super::{Line, LineState, Usage, mentions, timestamp};
use crate::ledger::Tokens;
use serde::{Deserialize, Serialize};

/// The name samples take when no `turn_context` named the model.
const UNKNOWN_MODEL: &str = "unknown";

/// Codex's counts: `input_tokens` includes `cached_input_tokens`, and
/// `output_tokens` includes reasoning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Counts {
    #[serde(default)]
    pub(crate) input_tokens: u64,
    #[serde(default)]
    pub(crate) cached_input_tokens: u64,
    #[serde(default)]
    pub(crate) output_tokens: u64,
    #[serde(default)]
    pub(crate) total_tokens: u64,
}

impl Counts {
    fn since(&self, earlier: &Self) -> Self {
        Self {
            input_tokens: self.input_tokens.saturating_sub(earlier.input_tokens),
            cached_input_tokens: self
                .cached_input_tokens
                .saturating_sub(earlier.cached_input_tokens),
            output_tokens: self.output_tokens.saturating_sub(earlier.output_tokens),
            total_tokens: self.total_tokens.saturating_sub(earlier.total_tokens),
        }
    }

    fn tokens(&self) -> Tokens {
        let cached = self.cached_input_tokens.min(self.input_tokens);
        Tokens {
            input: self.input_tokens - cached,
            output: self.output_tokens,
            cache_read: cached,
            cache_write: 0,
        }
    }
}

#[derive(Deserialize)]
struct Record {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    payload: serde_json::Value,
}

#[derive(Deserialize)]
struct Context {
    id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
}

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    info: Option<Info>,
}

#[derive(Deserialize)]
struct Info {
    total_token_usage: Option<Counts>,
    last_token_usage: Option<Counts>,
}

pub(super) fn line(line: &[u8], state: &mut LineState) -> Line {
    let interesting = [
        &b"\"session_meta\""[..],
        b"\"turn_context\"",
        b"\"token_count\"",
    ];
    if !interesting.iter().any(|needle| mentions(line, needle)) {
        return Line::Other;
    }
    let Ok(record) = serde_json::from_slice::<Record>(line) else {
        return Line::Invalid;
    };
    match record.kind.as_str() {
        "session_meta" | "turn_context" => {
            let Ok(context) = serde_json::from_value::<Context>(record.payload) else {
                return Line::Invalid;
            };
            if record.kind == "session_meta"
                && let Some(id) = context.id
            {
                state.session = Some(id);
            }
            if let Some(cwd) = context.cwd.filter(|cwd| !cwd.is_empty()) {
                state.cwd = Some(cwd);
            }
            if let Some(model) = context.model.filter(|model| !model.is_empty()) {
                state.model = Some(model);
            }
            Line::Other
        }
        "event_msg" => {
            let Ok(event) = serde_json::from_value::<Event>(record.payload) else {
                return Line::Invalid;
            };
            if event.kind != "token_count" {
                return Line::Other;
            }
            let Some(info) = event.info else {
                return Line::Other;
            };
            let (grown, dedupe_key) = match (info.total_token_usage, info.last_token_usage) {
                (Some(total), last) => {
                    let grown = match state.totals {
                        Some(previous) if previous == total => return Line::Other,
                        // Totals that went down started over: count the last turn.
                        Some(previous) if total.total_tokens < previous.total_tokens => {
                            last.unwrap_or(total)
                        }
                        Some(previous) => total.since(&previous),
                        None => total,
                    };
                    state.totals = Some(total);
                    let key = state
                        .session
                        .as_ref()
                        .map(|session| format!("codex:{session}:{}", total.total_tokens))
                        .unwrap_or_default();
                    (grown, key)
                }
                (None, Some(last)) => (last, String::new()),
                (None, None) => return Line::Other,
            };
            let tokens = grown.tokens();
            if tokens.total() == 0 {
                return Line::Other;
            }
            Line::Usage(Usage {
                dedupe_key,
                at: timestamp(record.timestamp.as_deref()),
                model: state.model.clone().unwrap_or_else(|| UNKNOWN_MODEL.into()),
                cwd: state.cwd.clone(),
                tokens,
            })
        }
        _ => Line::Other,
    }
}
