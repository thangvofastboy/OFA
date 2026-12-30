use super::*;
use crate::ledger::tasks::{
    Launch, Limits, MAX_NAME_BYTES, MAX_PATH_BYTES, MAX_TASKS_PER_ROOT, MAX_TEXT_BYTES, NewTask,
    PRUNE_BATCH, Placed, ProfileChange, Reason, ReasonChange, ReportStatus, TERMINAL_SQL, Task,
    TaskState,
};
use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;

mod board;
mod cancel_reason;
mod controls;
mod guards;
mod lookup;
mod placement;
mod profiles;
mod report;
mod schema;
mod states;

fn now() -> DateTime<Utc> {
    Utc::now()
}

fn new_task(kind: &str) -> NewTask {
    NewTask {
        repo: "/work/app".into(),
        title: "Add CSV export".into(),
        prompt: "Build it".into(),
        role: None,
        kind: kind.into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    }
}

fn limits(max_running: u32, max_total: u32, max_depth: u32) -> Limits {
    Limits {
        max_running,
        max_total,
        max_depth,
        allowed_kinds: vec!["claude".into(), "codex".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    }
}

fn open(dir: &tempfile::TempDir) -> Store {
    Store::open(&dir.path().join("ledger.sqlite3")).unwrap()
}

/// Moves `id` from `from` to `to`, keeping its reason.
fn move_to(store: &mut Store, id: i64, from: TaskState, to: TaskState) -> bool {
    store
        .transition(id, &[from], to, ReasonChange::Keep, now())
        .unwrap()
}

fn report(store: &mut Store, id: i64, from: TaskState, status: ReportStatus) -> bool {
    reported(store.close(id, &[from], status, "ok", true, now()))
}

/// Whether [`Store::close`] stored the report.
fn reported(closed: Result<Closed>) -> bool {
    matches!(closed.unwrap(), Closed::Reported(_))
}

/// A root whose supervisor is running, as children are spawned under.
fn running_root(store: &mut Store, limits: &Limits) -> i64 {
    let root = store
        .insert_root(&new_task("claude"), limits, None, now())
        .unwrap();
    assert!(move_to(
        store,
        root,
        TaskState::Starting,
        TaskState::Running
    ));
    root
}

fn child(store: &mut Store, parent: i64, kind: &str, after: Option<i64>) -> Placed {
    store
        .insert_child(parent, &new_task(kind), after, now())
        .unwrap()
}

fn task(store: &Store, id: i64) -> Task {
    store.task(id).unwrap().unwrap()
}

fn state(store: &Store, id: i64) -> TaskState {
    task(store, id).state
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .connection
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

fn tasks_error(error: &Error) -> &crate::ledger::tasks::Error {
    match error {
        Error::Tasks(error) => error,
        other => panic!("not a task error: {other:?}"),
    }
}
