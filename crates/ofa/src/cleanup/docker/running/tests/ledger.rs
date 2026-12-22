//! (d) reads the task ledger read-only.
use super::*;
use crate::ledger::{Limits, NewTask, ReasonChange, Store, TaskLaunch, TaskState};

fn task() -> NewTask {
    NewTask {
        repo: "/w/app".into(),
        title: "Stack".into(),
        prompt: "Run it".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        retry_of: None,
        profile: None,
    }
}

fn limits() -> Limits {
    Limits {
        max_running: 4,
        max_total: 8,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        budget_micro_usd: None,
        allowed_profiles: Vec::new(),
    }
}

/// Records a root task on `worktree`, then moves it to `state`.
pub(super) fn root(store: &mut Store, worktree: &str, state: TaskState) {
    root_on(store, None, worktree, state);
}

/// [`root`] on an SSH `host`, or this machine for `None`.
fn root_on(store: &mut Store, host: Option<&str>, worktree: &str, state: TaskState) {
    let now = Utc::now();
    let id = store.insert_root(&task(), &limits(), None, now).unwrap();
    let launch = TaskLaunch {
        host: host.map(str::to_owned),
        worktree: Some(worktree.into()),
        ..TaskLaunch::default()
    };
    assert!(store.set_launch(id, &launch, now).unwrap());
    if state != TaskState::Starting {
        assert!(
            store
                .transition(id, &[TaskState::Starting], state, ReasonChange::Keep, now)
                .unwrap()
        );
    }
}

#[test]
fn the_ledger_gives_ended_and_active_worktrees() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let path = temp.path().join("ledger.sqlite3");
    let home = Path::new("/home/u");
    assert_eq!(
        TaskWorktrees::read(&path, Some(home)),
        TaskWorktrees::default()
    );
    let mut store = Store::open(&path).unwrap();
    root(&mut store, "/w/done", TaskState::Done);
    root(&mut store, "/w/shared", TaskState::Cancelled);
    root(&mut store, "/w/shared", TaskState::Running);
    root(&mut store, "relative/path", TaskState::Failed);
    // A task on another machine names a path there.
    root_on(&mut store, Some("box"), "/w/remote", TaskState::Done);
    // `$HOME` or an ancestor would end every stack in it.
    root(&mut store, "/home/u", TaskState::Done);
    root(&mut store, "/", TaskState::Done);
    drop(store);
    let tasks = TaskWorktrees::read(&path, Some(home));
    assert!(tasks.ended(Path::new("/w/done/stack")));
    assert!(!tasks.ended(Path::new("/w/shared/stack")));
    assert!(!tasks.ended(Path::new("/w/other")));
    assert!(!tasks.ended(Path::new("/w/remote/stack")));
    assert!(!tasks.ended(Path::new("/home/u/app")));
    assert_eq!(tasks.terminal.len(), 2, "{tasks:?}");
    // Without `$HOME` no task counts as ended.
    assert!(TaskWorktrees::read(&path, None).terminal.is_empty());
}

#[test]
fn a_ledger_that_does_not_read_ends_no_task() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let path = temp.path().join("ledger.sqlite3");
    std::fs::write(&path, "not a database").unwrap();
    assert_eq!(
        TaskWorktrees::read(&path, Some(Path::new("/home/u"))),
        TaskWorktrees::default()
    );
}
