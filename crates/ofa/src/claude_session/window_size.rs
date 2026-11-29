//! A model's context window, and the share of it Claude Code keeps back.
//!
//! Transcripts name the model but not its window (checked 2026-11-29: lines
//! say `claude-opus-5-5`, requests carry no `context-1m` beta, settings hold
//! no flag), so the window is the model's default from the table below.
//! Every current model's default is its 1M maximum, so there is no opt-in
//! flag to look for. When a reply holds more than the default (a model the
//! table puts at 200K run on a 1M tier), the 1M tier applies and is marked
//! inferred, shown as "≥".

/// The window of a model past its default.
const NEXT_TIER: u64 = 1_000_000;

/// Each model's default context window, by id prefix. From the Claude API
/// models overview (platform.claude.com/docs/en/about-claude/models/overview,
/// as the claude-api skill cached it on 2026-11-03): every model below is
/// 1M but Claude Haiku 4.5, which is 200K. Ids the page gives no window for
/// (Claude Opus 4.5, Claude Sonnet 4.5) and retired ones are left out, so
/// they show "Used N" with no percentage.
const WINDOWS: &[(&str, u64)] = &[
    // keep-sorted start
    ("claude-fable-5", 1_000_000),
    ("claude-fable-5-1", 1_000_000),
    ("claude-fable-5-2", 1_000_000),
    ("claude-haiku-4-5", 200_000),
    ("claude-haiku-5-5", 1_000_000),
    ("claude-mythos-5", 1_000_000),
    ("claude-mythos-5-1", 1_000_000),
    ("claude-mythos-5-2", 1_000_000),
    ("claude-opus-4-6", 1_000_000),
    ("claude-opus-4-7", 1_000_000),
    ("claude-opus-4-8", 1_000_000),
    ("claude-opus-5", 1_000_000),
    ("claude-opus-5-5", 1_000_000),
    ("claude-sonnet-4-6", 1_000_000),
    ("claude-sonnet-5", 1_000_000),
    ("claude-sonnet-5-5", 1_000_000),
    // keep-sorted end
];

/// The tokens Claude Code sets aside below the window, which the
/// autocompact threshold leaves free. Claude Code 2.1.332's `/context`
/// (read from its shipped bundle; the docs give no figure) shows the buffer
/// as window − threshold, where the threshold is window − min(max output
/// tokens, 20,000) − 13,000: 33,000 for every model above, whose max output
/// is at least 64K. A real auto-compaction on a 1M session here fired at
/// 966,995 tokens, matching 1M − 33k. An estimate: overrides such as
/// `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` move it.
pub(crate) const AUTOCOMPACT_BUFFER: u64 = 33_000;

/// A context window, and whether it was inferred from usage rather than
/// known from the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub(crate) inferred: bool,
    pub(crate) tokens: u64,
}

/// `model`'s window given a reply that held `used` tokens. `None` for a model
/// the table does not know, unless its id says `[1m]`.
pub(crate) fn window_size(model: &str, used: u64) -> Option<Window> {
    if model.ends_with("[1m]") {
        return Some(Window {
            inferred: false,
            tokens: NEXT_TIER,
        });
    }
    let tokens = default_window(model)?;
    Some(if used > tokens {
        Window {
            inferred: true,
            tokens: NEXT_TIER.max(used),
        }
    } else {
        Window {
            inferred: false,
            tokens,
        }
    })
}

/// The table's window for the longest id prefix of `model` that ends at a
/// segment: `claude-opus-5-5-…` is Opus 5.5, `claude-opus-5-20…` Opus 5. A
/// provider prefix such as Bedrock's `us.anthropic.` is skipped.
fn default_window(model: &str) -> Option<u64> {
    let model = model.find("claude-").map_or(model, |at| &model[at..]);
    WINDOWS
        .iter()
        .filter(|(id, _)| {
            model
                .strip_prefix(id)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '@', '[']))
        })
        .max_by_key(|(id, _)| id.len())
        .map(|(_, tokens)| *tokens)
}

/// The larger of two windows, so a session keeps the largest it has shown
/// for one model. `seen` is the model and window shown before: a reply on
/// another model starts again from its own window, and a model with no
/// window has none whatever was seen. A known window wins over an inferred
/// one of the same size.
pub(crate) fn largest(
    seen: Option<(&str, Window)>,
    model: &str,
    now: Option<Window>,
) -> Option<Window> {
    let now = now?;
    let Some((_, seen)) = seen.filter(|(seen, _)| *seen == model) else {
        return Some(now);
    };
    Some(if seen.tokens > now.tokens {
        seen
    } else if seen.tokens == now.tokens {
        Window {
            inferred: seen.inferred && now.inferred,
            tokens: now.tokens,
        }
    } else {
        now
    })
}

/// What is left of `window` after `used` and the autocompact buffer.
pub(crate) fn free(window: Window, used: u64) -> u64 {
    window
        .tokens
        .saturating_sub(used)
        .saturating_sub(AUTOCOMPACT_BUFFER)
}
