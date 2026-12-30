//! What happened to a run, oldest first: the entries the app records and
//! the bounds every read and write keeps.
use crate::i18n::tr;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::fmt;
use uuid::Uuid;

/// The most bytes of one entry's JSON payload.
pub(crate) const MAX_PAYLOAD_BYTES: usize = 4096;
/// The longest actor name kept, in characters.
pub(crate) const MAX_ACTOR_CHARS: usize = 64;
/// The most entries one read returns.
pub(crate) const MAX_ROWS: usize = 200;
/// Entries kept per run; the oldest go as new ones arrive.
pub(crate) const KEEP_PER_RUN: usize = 1000;
/// Entries a run may hold past [`KEEP_PER_RUN`] before it is pruned back,
/// so an append walks the run's newest entries once per this many, not
/// every time.
pub(crate) const PRUNE_SLACK: usize = 64;
/// The longest run id a query names; real ones are 36-character UUIDs.
pub(crate) const MAX_RUN_CHARS: usize = 128;
/// The most characters of an entry's one-line summary.
pub(crate) const SUMMARY_CHARS: usize = 160;
/// The most characters of free text, such as a prompt, a payload quotes.
pub(crate) const EXCERPT_CHARS: usize = 200;

/// Who did it, for the entries the app records itself.
pub(crate) mod actor {
    /// OFA itself, on its own, such as a checkpoint after a turn.
    pub(crate) const APP: &str = "app";
    /// The person using OFA.
    pub(crate) const USER: &str = "user";
}

/// Generates the kind enum with its stored names, which are a storage
/// contract: renaming one strands the rows that hold it.
macro_rules! kinds {
    ($($variant:ident => $stored:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum TimelineKind {
            $($variant,)*
        }

        impl TimelineKind {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant,)*];

            pub(crate) fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $stored,)*
                }
            }
        }
    };
}

kinds! {
    Dispatched => "dispatched",
    Prompted => "prompted",
    Checkpoint => "checkpoint",
    ReviewNote => "review_note",
    ReviewVerdict => "review_verdict",
    Merged => "merged",
    Denied => "denied",
    BudgetWarn => "budget_warn",
    BudgetPause => "budget_pause",
    AutopilotOn => "autopilot_on",
    AutopilotOff => "autopilot_off",
    Stopped => "stopped",
    GateStarted => "gate_started",
    GatePassed => "gate_passed",
    GateFailed => "gate_failed",
    GateError => "gate_error",
    FixTaskCreated => "fix_task",
    AutopilotPlan => "autopilot_plan",
    AutopilotDecision => "autopilot_decision",
    TaskSpawned => "task_spawned",
    TaskReported => "task_reported",
    TaskApproved => "task_approved",
    TaskDenied => "task_denied",
    TaskEnded => "task_ended",
    TaskPaused => "task_paused",
    TaskResumed => "task_resumed",
    TaskLimitsChanged => "task_limits_changed",
    TaskWorktreeRemoved => "task_worktree_removed",
    TaskProfileChanged => "task_profile_changed",
}

impl TimelineKind {
    /// The kind's name, in the user's language.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Dispatched => tr("Dispatched"),
            Self::Prompted => tr("Prompted"),
            Self::Checkpoint => tr("Checkpoint taken"),
            Self::ReviewNote => tr("Review notes sent"),
            Self::ReviewVerdict => tr("Review verdict"),
            Self::Merged => tr("Merged"),
            Self::Denied => tr("Denied"),
            Self::BudgetWarn => tr("Budget warning"),
            Self::BudgetPause => tr("Paused for budget"),
            Self::AutopilotOn => tr("Autopilot on"),
            Self::AutopilotOff => tr("Autopilot off"),
            Self::Stopped => tr("Stopped"),
            Self::GateStarted => tr("Gate started"),
            Self::GatePassed => tr("Gate passed"),
            Self::GateFailed => tr("Gate failed"),
            Self::GateError => tr("Gate error"),
            Self::FixTaskCreated => tr("Fix task sent"),
            Self::AutopilotPlan => tr("Autopilot planned"),
            Self::AutopilotDecision => tr("Autopilot proposal decided"),
            Self::TaskSpawned => tr("Task requested"),
            Self::TaskReported => tr("Task reported"),
            Self::TaskApproved => tr("Task approved"),
            Self::TaskDenied => tr("Task denied"),
            Self::TaskEnded => tr("Task ended"),
            Self::TaskPaused => tr("Task tree paused"),
            Self::TaskResumed => tr("Task tree resumed"),
            Self::TaskLimitsChanged => tr("Task limits changed"),
            Self::TaskWorktreeRemoved => tr("Task worktree removed"),
            Self::TaskProfileChanged => tr("Agent profile changed"),
        }
    }

    pub(crate) fn parse(stored: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == stored)
    }
}

impl fmt::Display for TimelineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for TimelineKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Whose timeline an entry joins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    Run {
        repo: Uuid,
        run: String,
    },
    /// The run most recently dispatched on `branch` of `repo`; an entry for
    /// a branch no known run works on is dropped.
    Branch {
        repo: Uuid,
        branch: String,
    },
}

/// An entry on its way into the ledger.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NewEntry {
    pub(crate) at: DateTime<Utc>,
    pub(crate) kind: TimelineKind,
    pub(crate) actor: String,
    pub(crate) payload: serde_json::Value,
}

impl NewEntry {
    /// An entry happening now.
    pub(crate) fn now(kind: TimelineKind, actor: &str, payload: serde_json::Value) -> Self {
        Self {
            at: Utc::now(),
            kind,
            actor: actor.chars().take(MAX_ACTOR_CHARS).collect(),
            payload,
        }
    }
}

/// What a run is known by beyond the shared database: written when it is
/// dispatched. Fields later phases fill stay `None` for now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunMeta {
    pub(crate) branch: Option<String>,
    pub(crate) company: Option<String>,
    /// The SSH destination the run's agent works on; `None` for this
    /// machine.
    pub(crate) host: Option<String>,
    pub(crate) member_id: Option<String>,
    pub(crate) persona: Option<String>,
    pub(crate) routine: Option<String>,
    /// The run's checkout, which agent transcripts name as their working
    /// directory: a path on `host` when it is set, else on this machine.
    pub(crate) worktree: Option<String>,
}

/// One recorded entry. `seq` only grows, so it is a cursor for reading on.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Entry {
    pub(crate) seq: i64,
    pub(crate) repo: Uuid,
    pub(crate) run: String,
    pub(crate) at: DateTime<Utc>,
    pub(crate) kind: TimelineKind,
    pub(crate) actor: String,
    pub(crate) payload: serde_json::Value,
}

impl Entry {
    /// The one line the payload adds to the entry's kind, cleaned for a
    /// terminal or the window, at most [`SUMMARY_CHARS`].
    pub(crate) fn summary(&self) -> Option<String> {
        let payload = &self.payload;
        let text = match self.kind {
            TimelineKind::Dispatched => payload.get("branch")?.as_str()?.to_owned(),
            TimelineKind::Prompted => payload.get("text")?.as_str()?.to_owned(),
            TimelineKind::Checkpoint => payload.get("checkpoint")?.as_str()?.to_owned(),
            TimelineKind::Merged => format!("#{}", payload.get("number")?.as_u64()?),
            TimelineKind::ReviewNote => {
                let notes = payload.get("notes")?.as_u64()?;
                crate::i18n::trf("{} notes", &[&notes])
            }
            TimelineKind::ReviewVerdict => payload.get("verdict")?.as_str()?.to_owned(),
            TimelineKind::GateStarted
            | TimelineKind::GatePassed
            | TimelineKind::GateFailed
            | TimelineKind::FixTaskCreated => gate_summary(self.kind, payload)?,
            TimelineKind::TaskProfileChanged => {
                let from = payload.get("from")?.as_str().unwrap_or("-");
                let to = payload.get("to")?.as_str()?;
                format!("{from} → {to}")
            }
            _ => payload.get("reason")?.as_str()?.to_owned(),
        };
        let line: String = text
            .chars()
            .take(SUMMARY_CHARS * 4)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        Some(crate::notifications::safe_text(&line, SUMMARY_CHARS))
    }
}

/// A gate entry's line: which gate, its round, and what it found.
fn gate_summary(kind: TimelineKind, payload: &serde_json::Value) -> Option<String> {
    let gate = payload.get("gate")?.as_str()?;
    let round = payload.get("round")?.as_u64()?;
    let rounds = payload
        .get("max_rounds")
        .and_then(serde_json::Value::as_u64);
    let rounds = rounds.unwrap_or(round);
    let findings = payload.get("findings").and_then(serde_json::Value::as_u64);
    let findings = findings.unwrap_or_default();
    Some(match kind {
        TimelineKind::GateStarted => crate::i18n::trf("{} round {}/{}", &[&gate, &round, &rounds]),
        TimelineKind::GatePassed => crate::i18n::trf("{} passed in round {}", &[&gate, &round]),
        TimelineKind::GateFailed => {
            let line = crate::i18n::trf(
                "{}: {} findings in round {}/{}",
                &[&gate, &findings, &round, &rounds],
            );
            match failure_top(payload).first() {
                Some(first) => format!("{line} \u{2014} {first}"),
                None => line,
            }
        }
        _ => crate::i18n::trf("{}: fix task with {} findings", &[&gate, &findings]),
    })
}

/// The first findings a failed gate entry kept, if its payload has them.
pub(crate) fn failure_top(payload: &serde_json::Value) -> Vec<String> {
    payload
        .get("top")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Which entries a read returns: of one run, in one repository or any.
/// Without `after`, the newest `limit`; with it, the oldest `limit` after
/// that sequence number. Either way oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) repo: Option<Uuid>,
    pub(crate) run: String,
    pub(crate) after: Option<i64>,
    pub(crate) limit: usize,
}

/// At most [`EXCERPT_CHARS`] of `text`, for quoting in a payload.
pub(crate) fn excerpt(text: &str) -> String {
    match text.char_indices().nth(EXCERPT_CHARS) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]),
        None => text.to_owned(),
    }
}
