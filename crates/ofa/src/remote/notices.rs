//! Bounded feed of recent PC / agent notifications for connected phones.
//!
//! Populated from incoming `ServerMessage::SemanticNotification` notices in
//! `state.rs` (never `client_local` UI feedback or update notices), served over
//! `GET /api/notifications` and pushed on change in the `/api/stream` SSE feed.

use crate::notifications::{Notice, safe_text};
use herdr_client::protocol::SemanticNotificationKind;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_ITEMS: usize = 32;
const MAX_AGENT: usize = 32;
const MAX_ID: usize = 64;
const MAX_TITLE: usize = 160;
const MAX_BODY: usize = 320;
const DEDUP_WINDOW: Duration = Duration::from_secs(60);
const PANE_REPEAT_WINDOW: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    id: u64,
    kind: &'static str,
    title: String,
    body: Option<String>,
    agent: Option<String>,
    pane_id: Option<String>,
    tab_id: Option<String>,
    workspace_id: Option<String>,
    /// The agent task hub's task the notice is about.
    task_id: Option<i64>,
    created_epoch: i64,
    recorded_at: Instant,
}

impl Entry {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "title": self.title,
            "body": self.body,
            "agent": self.agent,
            "pane_id": self.pane_id,
            "tab_id": self.tab_id,
            "workspace_id": self.workspace_id,
            "task_id": self.task_id,
            "created_epoch": self.created_epoch,
        })
    }
}

#[derive(Default)]
struct Ring {
    next_id: u64,
    items: VecDeque<Entry>,
}

static STORE: OnceLock<Mutex<Ring>> = OnceLock::new();
static SEQ: AtomicU64 = AtomicU64::new(0);

fn store() -> &'static Mutex<Ring> {
    STORE.get_or_init(|| Mutex::new(Ring::default()))
}

/// Lock-free generation counter bumped whenever a new notice is recorded.
pub(crate) fn seq() -> u64 {
    SEQ.load(Ordering::Acquire)
}

fn kind_name(kind: SemanticNotificationKind) -> Option<&'static str> {
    match kind {
        SemanticNotificationKind::NeedsAttention => Some("needs_attention"),
        SemanticNotificationKind::Finished => Some("finished"),
        SemanticNotificationKind::Custom => Some("custom"),
        SemanticNotificationKind::UpdateInstalled => None,
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn clean_opt(value: Option<&str>, limit: usize) -> Option<String> {
    value
        .map(|s| safe_text(s, limit).trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Records an incoming daemon notification for paired mobile devices.
pub(crate) fn record(notice: &Notice, agent: Option<&str>) {
    record_at(notice, agent, Instant::now(), unix_now());
}

pub(crate) fn record_at(notice: &Notice, agent: Option<&str>, now: Instant, unix: i64) {
    if notice.is_local_feedback() {
        return;
    }
    let Some(kind) = kind_name(notice.kind) else {
        return;
    };
    let title = safe_text(&notice.title, MAX_TITLE).trim().to_owned();
    if title.is_empty() {
        return;
    }
    let entry = Entry {
        id: 0,
        kind,
        title,
        body: clean_opt(notice.body.as_deref(), MAX_BODY),
        agent: clean_opt(agent, MAX_AGENT),
        pane_id: clean_opt(notice.pane_id.as_deref(), MAX_ID),
        tab_id: clean_opt(notice.tab_id.as_deref(), MAX_ID),
        workspace_id: clean_opt(notice.workspace_id.as_deref(), MAX_ID),
        task_id: None,
        created_epoch: unix,
        recorded_at: now,
    };
    push(entry, now);
}

/// Records a task hub notice, whose text names only the task's id and
/// state: never its title or report, which come from agents.
pub(crate) fn record_task(notice: &super::tasks::TaskNotice, now: Instant, unix: i64) {
    push(
        Entry {
            id: 0,
            kind: notice.kind,
            title: safe_text(&notice.title, MAX_TITLE),
            body: clean_opt(notice.body.as_deref(), MAX_BODY),
            agent: None,
            pane_id: None,
            tab_id: None,
            workspace_id: None,
            task_id: Some(notice.task_id),
            created_epoch: unix,
            recorded_at: now,
        },
        now,
    );
}

/// Records the outcome of a remote-confirmed action (`ran`, `target_changed`,
/// `ticket_expired`, `ticket_mismatch`). Never stores secrets, tickets, or
/// terminal output.
pub(crate) fn record_confirm(device: &str, action: &str, outcome: &str, now: Instant, unix: i64) {
    let device = safe_text(device, MAX_AGENT);
    let action = safe_text(action, MAX_AGENT);
    let outcome = safe_text(outcome, MAX_AGENT);
    push(
        Entry {
            id: 0,
            kind: "remote_confirm",
            title: safe_text(&format!("{device}: {action}"), MAX_TITLE),
            body: Some(outcome),
            agent: None,
            pane_id: None,
            tab_id: None,
            workspace_id: None,
            task_id: None,
            created_epoch: unix,
            recorded_at: now,
        },
        now,
    );
}

fn push(entry: Entry, now: Instant) {
    let mut ring = store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let duplicate_recent = ring.items.iter().any(|prev| {
        now.saturating_duration_since(prev.recorded_at) < DEDUP_WINDOW
            && prev.pane_id == entry.pane_id
            && prev.kind == entry.kind
            && prev.title == entry.title
            && prev.body == entry.body
    });
    let repeated_same_pane = entry.pane_id.is_some()
        && ring
            .items
            .iter()
            .rev()
            .find(|prev| prev.pane_id == entry.pane_id)
            .is_some_and(|prev| {
                now.saturating_duration_since(prev.recorded_at) < PANE_REPEAT_WINDOW
                    && prev.kind == entry.kind
                    && prev.title == entry.title
                    && prev.body == entry.body
            });
    if duplicate_recent || repeated_same_pane {
        return;
    }
    ring.next_id += 1;
    let id = ring.next_id;
    let mut stored = entry;
    stored.id = id;
    if ring.items.len() >= MAX_ITEMS {
        ring.items.pop_front();
    }
    ring.items.push_back(stored);
    SEQ.fetch_add(1, Ordering::Release);
}

/// Current notifications snapshot (`{ "seq": u64, "items": [...] }`).
pub(crate) fn snapshot() -> Value {
    let ring = store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let items: Vec<Value> = ring.items.iter().map(Entry::to_json).collect();
    json!({
        "seq": ring.next_id,
        "items": items,
    })
}

#[cfg(test)]
pub(crate) fn clear_for_test() {
    let mut ring = store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ring.items.clear();
    SEQ.fetch_add(1, Ordering::Release);
}
