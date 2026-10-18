//! A run's review state and the only way it changes: the pure
//! [`transition`], `Running → NeedsReview → ChangesRequested ⇄ NeedsReview →
//! Approved → Merged`.
use super::TimelineKind;
use serde::Serialize;
use std::fmt;

/// Generates the state enum with its stored names, which are a storage
/// contract: renaming one strands the rows that hold it.
macro_rules! states {
    ($($variant:ident => $stored:literal,)*) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum ReviewState {
            #[default]
            $($variant,)*
        }

        impl ReviewState {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant,)*];

            pub(crate) fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $stored,)*
                }
            }
        }
    };
}

states! {
    Running => "running",
    NeedsReview => "needs_review",
    ChangesRequested => "changes_requested",
    Approved => "approved",
    Merged => "merged",
}

impl ReviewState {
    pub(crate) fn parse(stored: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|state| state.as_str() == stored)
    }
}

impl fmt::Display for ReviewState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for ReviewState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// What moves a run through review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReviewEvent {
    /// The run's work is ready for a reviewer.
    RequestReview,
    /// A reviewer asked for changes.
    RequestChanges,
    Approve,
    Merge,
}

impl ReviewEvent {
    #[cfg(test)]
    pub(crate) const ALL: &'static [Self] = &[
        Self::RequestReview,
        Self::RequestChanges,
        Self::Approve,
        Self::Merge,
    ];

    /// The event a timeline entry of `kind` with `payload` carries, if any.
    /// A verdict names itself in its payload's `verdict`.
    pub(crate) fn of(kind: TimelineKind, payload: &serde_json::Value) -> Option<Self> {
        match kind {
            TimelineKind::Merged => Some(Self::Merge),
            TimelineKind::ReviewNote => Some(Self::RequestChanges),
            TimelineKind::ReviewVerdict => match payload.get("verdict")?.as_str()? {
                "approve" => Some(Self::Approve),
                "changes" => Some(Self::RequestChanges),
                "review" => Some(Self::RequestReview),
                _ => None,
            },
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::RequestReview => "request review",
            Self::RequestChanges => "request changes",
            Self::Approve => "approve",
            Self::Merge => "merge",
        }
    }
}

impl fmt::Display for ReviewEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("A run whose review is {from} cannot {event}")]
    Transition {
        from: ReviewState,
        event: ReviewEvent,
    },
}

/// The state `event` moves a run in `from` to, or why it may not.
pub(crate) fn transition(from: ReviewState, event: ReviewEvent) -> Result<ReviewState, Error> {
    use ReviewEvent as E;
    use ReviewState as S;
    match (from, event) {
        (S::Running | S::ChangesRequested, E::RequestReview) => Ok(S::NeedsReview),
        (S::NeedsReview, E::RequestChanges) => Ok(S::ChangesRequested),
        (S::NeedsReview, E::Approve) => Ok(S::Approved),
        (S::Approved, E::Merge) => Ok(S::Merged),
        (from, event) => Err(Error::Transition { from, event }),
    }
}
