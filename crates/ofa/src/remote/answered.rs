//! The fence on a phone's answers to an agent's menu. A second answer is
//! refused on the pane screen the first went to, as the first one's keys may
//! not have reached the agent yet and would otherwise be pressed twice, the
//! second time on a question never shown. A redraw that only moves the
//! highlight gives the screen a new revision while the question stays the
//! same, so the same question is also refused for a short while after an
//! answer, whatever the revision: its Enter would land on the next question.

use std::time::{Duration, Instant};

/// How long after an answer the same question's lines are refused.
const SAME_QUESTION: Duration = Duration::from_secs(5);

/// The last answer a phone sent, if any.
#[derive(Clone, Debug, Default)]
pub(super) struct Answered(Option<Last>);

#[derive(Clone, Debug)]
struct Last {
    at: Instant,
    boot: String,
    pane: String,
    question: Vec<String>,
    revision: u64,
}

impl gpui::Global for Answered {}

/// The pane screen an answer goes to.
pub(super) struct Seen<'a> {
    pub(super) boot: &'a str,
    pub(super) pane: &'a str,
    pub(super) revision: u64,
}

impl Answered {
    /// Records an answer to `question` on `screen` at `at`.
    pub(super) fn record(screen: &Seen<'_>, question: Vec<String>, at: Instant) -> Self {
        Self(Some(Last {
            at,
            boot: screen.boot.to_owned(),
            pane: screen.pane.to_owned(),
            question,
            revision: screen.revision,
        }))
    }

    /// Whether an answer to `question` on `screen` at `now` is refused.
    pub(super) fn refuses(&self, screen: &Seen<'_>, question: &[String], now: Instant) -> bool {
        let Some(last) = &self.0 else {
            return false;
        };
        if last.boot != screen.boot || last.pane != screen.pane {
            return false;
        }
        last.revision == screen.revision
            || (last.question == question && now.saturating_duration_since(last.at) < SAME_QUESTION)
    }
}
