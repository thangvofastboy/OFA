//! How much of its context window a session's last reply held, and an
//! estimated split of it. Claude Code's transcripts record each reply's token
//! totals, not their categories, so only the total is exact. The split takes
//! the session's first reply as its baseline (system prompt, tools, memory
//! files and skills, plus the first prompt), and calls everything since
//! messages.
//!
//! The baseline is unusable when the transcript does not start at the
//! session's first turn. Checked on this machine's transcripts (Claude Code
//! 2.1.33x, 2026-11-29):
//! - A compaction writes a `{"type":"system","subtype":"compact_boundary"}`
//!   line (older versions: a user line with `"isCompactSummary":true`).
//! - A resume continues the same file, so it changes nothing here; a file
//!   that starts mid-conversation (older resumes, which also began with
//!   `{"type":"summary"}` lines) has a first message whose `parentUuid` names
//!   no line before it. Every other first message's `parentUuid` names an
//!   earlier line of the same file (an attachment or metadata line), so a set
//!   `parentUuid` alone means nothing. No such file was on this machine; the
//!   rule is the transcript's own linkage, not an observed sample.
//!
//! Only the bounded head and tail are read, so a compaction in between is
//! not seen: the split then rests on a baseline that still holds the system
//! prompt and tools, which a compaction keeps.
use super::{
    Result,
    locate::{self, Located},
    window_size::{self, Window},
};
use serde::Deserialize;
use std::collections::HashSet;

/// The end of a transcript read on every refresh, for its last reply.
pub(crate) const TAIL: u64 = 256 * 1024;
/// The start of a transcript read once per session, for its first reply.
/// Measured on this machine's transcripts: the first main-thread reply sat
/// past 256 KiB in a third of them, and at 650 KiB at most.
pub(crate) const HEAD: u64 = 1024 * 1024;

/// One reply's token counts, as the API reported them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    pub(crate) cache_creation: u64,
    pub(crate) cache_read: u64,
    pub(crate) input: u64,
    pub(crate) output: u64,
}

impl Usage {
    /// The context the reply was given: every input token, cached or not.
    pub(crate) fn context(&self) -> u64 {
        self.input
            .saturating_add(self.cache_creation)
            .saturating_add(self.cache_read)
    }
}

/// A main-thread reply: the model that wrote it and its usage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Turn {
    pub(crate) model: String,
    pub(crate) usage: Usage,
}

/// What the start of a transcript says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Head {
    pub(crate) compacted: bool,
    pub(crate) first: Option<Turn>,
    pub(crate) resumed: bool,
}

/// What the end of a transcript says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tail {
    pub(crate) compacted: bool,
    pub(crate) last: Option<Turn>,
}

#[derive(Deserialize)]
struct Line {
    #[serde(default, rename = "isCompactSummary")]
    compact_summary: bool,
    #[serde(default, rename = "isApiErrorMessage")]
    api_error: bool,
    #[serde(rename = "type")]
    kind: Option<String>,
    message: Option<Message>,
    #[serde(rename = "parentUuid")]
    parent: Option<String>,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    subtype: Option<String>,
    uuid: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    model: Option<String>,
    usage: Option<RawUsage>,
}

#[derive(Deserialize)]
struct RawUsage {
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

impl Line {
    fn is_compaction(&self) -> bool {
        self.compact_summary
            || (self.kind.as_deref() == Some("system")
                && self.subtype.as_deref() == Some("compact_boundary"))
    }

    /// A line of the conversation itself, as opposed to the metadata and
    /// attachment lines Claude Code writes around it.
    fn is_message(&self) -> bool {
        matches!(self.kind.as_deref(), Some("user" | "assistant" | "system"))
    }

    /// The reply's model and usage, if it is a main-thread reply the API
    /// wrote: not a sidechain's, nor a synthetic line for an API failure.
    fn turn(self) -> Option<Turn> {
        if self.kind.as_deref() != Some("assistant") || self.sidechain || self.api_error {
            return None;
        }
        let message = self.message?;
        // The model id is shown and compared: kept clean of control
        // characters (a terminal escape in a crafted transcript) and short.
        let model = message
            .model
            .filter(|model| model != "<synthetic>")
            .map(|model| super::connectors::clean(&model))?;
        let usage = message.usage?;
        Some(Turn {
            model,
            usage: Usage {
                cache_creation: usage.cache_creation_input_tokens.unwrap_or_default(),
                cache_read: usage.cache_read_input_tokens.unwrap_or_default(),
                input: usage.input_tokens.unwrap_or_default(),
                output: usage.output_tokens.unwrap_or_default(),
            },
        })
    }
}

fn lines(bytes: &[u8]) -> impl DoubleEndedIterator<Item = Line> + '_ {
    bytes
        .split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice::<Line>(line).ok())
}

/// The first main-thread reply in `bytes`, the start of a transcript, and
/// whether that start is the session's own (see the module comment).
pub(crate) fn parse_head(bytes: &[u8]) -> Head {
    let mut head = Head::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut first_message = true;
    for line in lines(bytes) {
        head.compacted |= line.is_compaction();
        if line.kind.as_deref() == Some("summary") {
            head.resumed = true;
        }
        if line.is_message() && first_message {
            first_message = false;
            head.resumed |= line
                .parent
                .as_ref()
                .is_some_and(|parent| !seen.contains(parent));
        }
        if let Some(uuid) = &line.uuid {
            seen.insert(uuid.clone());
        }
        if head.first.is_none() {
            head.first = line.turn();
        }
    }
    head
}

/// The last main-thread reply in `bytes`, the end of a transcript, and
/// whether a compaction shows there.
pub(crate) fn parse_tail(bytes: &[u8]) -> Tail {
    let mut tail = Tail::default();
    for line in lines(bytes).rev() {
        tail.compacted |= line.is_compaction();
        if tail.last.is_none() {
            tail.last = line.turn();
        }
    }
    tail
}

/// Reads the start of `located`'s transcript; once per session.
pub(crate) fn read_head(located: &Located) -> Result<Head> {
    Ok(parse_head(&locate::head(&located.transcript, HEAD)?))
}

/// Reads the end of `located`'s transcript; on every refresh.
pub(crate) fn read_tail(located: &Located) -> Result<Tail> {
    Ok(parse_tail(&locate::tail(&located.transcript, TAIL)?))
}

/// A token count derived from file sizes or the baseline, never recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Estimated(pub(crate) u64);

/// Why the split is not shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Unusable {
    /// The first reply's input is larger than the last one's.
    AboveTotal,
    Compacted,
    /// The transcript's start has no main-thread reply within the bound.
    NoFirstTurn,
    /// The first reply was another model's, whose tokens count differently.
    OtherModel,
    Resumed,
}

/// The context the last reply held, split when the baseline allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Breakdown {
    Split {
        memory: Estimated,
        messages: Estimated,
        skills: Estimated,
        /// The system prompt and tool definitions, MCP tools among them.
        system_and_tools: Estimated,
    },
    /// One "session so far" row for the whole total.
    Whole(Unusable),
}

/// Splits `total`, the last reply's context, by the head's baseline.
/// Memory is capped at the baseline and skills at what is left, so no row is
/// negative and the rows sum to `total`.
pub(crate) fn breakdown(head: &Head, tail: &Tail, memory: u64, skills: u64) -> Breakdown {
    let Some(last) = &tail.last else {
        return Breakdown::Whole(Unusable::NoFirstTurn);
    };
    if head.resumed {
        return Breakdown::Whole(Unusable::Resumed);
    }
    if head.compacted || tail.compacted {
        return Breakdown::Whole(Unusable::Compacted);
    }
    let Some(first) = &head.first else {
        return Breakdown::Whole(Unusable::NoFirstTurn);
    };
    if first.model != last.model {
        return Breakdown::Whole(Unusable::OtherModel);
    }
    let total = last.usage.context();
    let baseline = first.usage.context();
    if baseline > total {
        return Breakdown::Whole(Unusable::AboveTotal);
    }
    let memory = memory.min(baseline);
    let skills = skills.min(baseline - memory);
    Breakdown::Split {
        memory: Estimated(memory),
        messages: Estimated(total - baseline),
        skills: Estimated(skills),
        system_and_tools: Estimated(baseline - memory - skills),
    }
}

/// The context section: the last reply's total against its window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Context {
    /// The autocompact buffer, when the window is known.
    pub(crate) buffer: Option<Estimated>,
    pub(crate) breakdown: Breakdown,
    /// What is left once the buffer is set aside, when the window is known.
    pub(crate) free: Option<Estimated>,
    pub(crate) model: String,
    pub(crate) used: u64,
    pub(crate) window: Option<Window>,
}

/// The context section from a session's head and tail. `seen` is the model
/// and largest window shown for this session before, kept so a compaction
/// that drops the total below the default window does not shrink it; it
/// counts only while the model stays the same. `None` when the tail holds no
/// reply.
pub(crate) fn context(
    head: &Head,
    tail: &Tail,
    memory: u64,
    skills: u64,
    seen: Option<(&str, Window)>,
) -> Option<Context> {
    let last = tail.last.as_ref()?;
    let used = last.usage.context();
    let window = window_size::largest(
        seen,
        &last.model,
        window_size::window_size(&last.model, used),
    );
    Some(Context {
        buffer: window.map(|_| Estimated(window_size::AUTOCOMPACT_BUFFER)),
        breakdown: breakdown(head, tail, memory, skills),
        free: window.map(|window| Estimated(window_size::free(window, used))),
        model: last.model.clone(),
        used,
        window,
    })
}
