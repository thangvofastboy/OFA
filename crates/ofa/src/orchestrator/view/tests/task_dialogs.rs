//! The Tasks tab's Edit limits and Clean up worktrees dialogs, headless:
//! the limits are saved into a ledger in a temporary directory, and the
//! clean up scans a tree there that has no worktree, so neither Git nor
//! `herdr` is reached. Rows the scan would judge are handed to the dialog.
#![allow(clippy::expect_used)]
use super::task_actions::{limits, show, shows, two_trees, wide};
use crate::ledger::{Limits, NewTask, Store};
use crate::merged_cleanup::Skip;
use crate::orchestrator::view::{
    OrchestratorView,
    tasks::{limits::changes, tidy, tree},
};
use crate::tasks::tidy::{Kept, Removed, Tidy, Verdict};
use chrono::Utc;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use std::{collections::HashSet, path::Path};

/// A ledger with one open root task under `limits()`; its id.
fn ledger(path: &Path) -> i64 {
    let mut store = Store::open(path).unwrap();
    let new = NewTask {
        repo: "/repo/.git".into(),
        title: "Ship it".into(),
        prompt: "Ship it".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    store
        .insert_root(&new, &limits(), None, Utc::now())
        .unwrap()
}

/// Points the view at the ledger at `path` and shows root `root`'s tree
/// with the limits the ledger has now.
fn show_ledger(
    view: &Entity<OrchestratorView>,
    cx: &mut VisualTestContext,
    path: &Path,
    root: i64,
) {
    let store = Store::open(path).unwrap();
    let tree = tree::Tree {
        limits: store.limits(root).unwrap(),
        tasks: store.tasks_of_root(root).unwrap(),
    };
    view.update(cx, |view, _| {
        view.tasks.config = Some(crate::config::Tasks::default());
        view.tasks.ledger = Some(path.to_owned());
    });
    show(view, cx, vec![tree]);
}

#[test]
fn the_dialog_lists_each_changed_limit_and_kinds_as_a_set() {
    let was = limits();
    assert!(changes(&was, &was).is_empty());
    let mut new = was.clone();
    new.allowed_kinds = vec!["Claude".into(), "claude".into()];
    assert!(changes(&was, &new).is_empty(), "the same kinds");
    new.max_running = 4;
    new.allowed_kinds.push("codex".into());
    let changed = changes(&was, &new);
    let texts: Vec<&str> = changed.iter().map(|(_, text)| text.as_str()).collect();
    assert!(texts.contains(&"2 \u{2192} 4"), "{texts:?}");
    assert!(
        texts.contains(&"claude \u{2192} claude, codex"),
        "{texts:?}"
    );
    assert!(new.raises(&was));
}

#[gpui::test]
fn edit_limits_saves_and_reopens_on_a_change_made_meanwhile(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let root = ledger(&path);
    let (view, cx) = wide(cx);
    show_ledger(&view, cx, &path, root);
    let button = cx
        .debug_bounds(format!("task-limits-{root}").leak())
        .expect("an open tree's Edit limits");
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(shows(cx, "task-limits-card".into()));
    view.update(cx, |view, cx| {
        let dialog = view.tasks.limits.as_mut().expect("the dialog");
        assert_eq!(dialog.was, limits());
        dialog.new.max_running = 3;
        view.save_task_limits(cx);
    });
    cx.run_until_parked();
    let saved = Store::open(&path).unwrap().limits(root).unwrap();
    assert_eq!(saved.as_ref().map(|limits| limits.max_running), Some(3));
    view.update(cx, |view, _| {
        assert!(view.tasks.limits.is_none(), "closed once saved");
        let outcome = view.tasks.outcome.clone().expect("an outcome");
        assert!(outcome.expect("saved").contains("Raised"));
    });
    // The phone lowers the limits while the dialog shows the old ones.
    show_ledger(&view, cx, &path, root);
    view.update(cx, |view, cx| view.open_task_limits(root, cx));
    let mut store = Store::open(&path).unwrap();
    let now = store.limits(root).unwrap().expect("its limits");
    let phone = Limits {
        max_running: 1,
        ..now.clone()
    };
    assert!(store.set_limits(root, &now, &phone, Utc::now()).unwrap());
    view.update(cx, |view, cx| {
        let dialog = view.tasks.limits.as_mut().expect("the dialog");
        assert_eq!(dialog.was, now);
        dialog.new.max_total = 20;
        view.save_task_limits(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        Store::open(&path).unwrap().limits(root).unwrap(),
        Some(phone.clone()),
        "the phone's change stays"
    );
    view.update(cx, |view, _| {
        let dialog = view.tasks.limits.as_ref().expect("still open");
        assert!(!dialog.saving);
        assert_eq!(dialog.was, phone, "now on the tree's limits");
        assert_eq!(dialog.new, phone);
        assert!(dialog.problem.is_some());
    });
}

#[gpui::test]
fn the_tree_header_offers_edit_limits_while_open_and_clean_up_always(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    show(&view, cx, two_trees());
    assert!(shows(cx, "task-limits-5".into()));
    assert!(shows(cx, "task-tidy-5".into()));
    view.update(cx, |view, cx| {
        view.tasks.root = Some(1);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!shows(cx, "task-limits-1".into()), "an ended tree");
    assert!(shows(cx, "task-tidy-1".into()));
}

fn row(id: i64, verdict: Verdict) -> Tidy {
    Tidy {
        branch: Some(format!("ofa/t{id}")),
        id,
        verdict,
        worktree: format!("/work/repo-t{id}"),
    }
}

#[gpui::test]
fn clean_up_scans_lists_every_row_and_removes_nothing_until_remove(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let root = ledger(&path);
    let (view, cx) = wide(cx);
    show_ledger(&view, cx, &path, root);
    let button = cx
        .debug_bounds(format!("task-tidy-{root}").leak())
        .expect("the tree's Clean up worktrees");
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        let dialog = view.tasks.tidy.as_mut().expect("the dialog");
        assert_eq!(dialog.root, root);
        assert_eq!(
            dialog.rows.as_deref(),
            Some(&[][..]),
            "a tree without worktrees"
        );
        assert!(dialog.problem.is_none());
        assert_eq!(view.tasks.removable.get(&root), Some(&0));
        // What a scan of worktrees would bring.
        let dialog = view.tasks.tidy.as_mut().expect("the dialog");
        dialog.rows = Some(vec![
            row(
                2,
                Verdict::Removable {
                    head: "1a2b3c4".into(),
                },
            ),
            row(3, Verdict::Kept(Kept::OnHost)),
            row(4, Verdict::Kept(Kept::Needed { by: 9 })),
        ]);
        cx.notify();
    });
    cx.run_until_parked();
    for id in [2, 3, 4] {
        assert!(shows(cx, format!("task-tidy-row-{id}")), "row #{id}");
    }
    assert!(shows(cx, "task-tidy-remove".into()));
    view.update(cx, |view, _| {
        let dialog = view.tasks.tidy.as_ref().expect("the dialog");
        assert!(
            dialog.removed.is_none() && !dialog.removing,
            "opening removes nothing"
        );
        let rows = dialog.rows.as_deref().unwrap_or_default();
        assert_eq!(tidy::removable(rows), 1);
    });
    // With nothing removable there is no Remove at all.
    view.update(cx, |view, cx| {
        if let Some(dialog) = &mut view.tasks.tidy {
            dialog.rows = Some(vec![row(3, Verdict::Kept(Kept::NotMerged))]);
        }
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!shows(cx, "task-tidy-remove".into()));
}

#[gpui::test]
fn the_phone_opens_clean_up_only_when_no_other_dialog_is(cx: &mut TestAppContext) {
    let (view, cx) = super::tasks::view(cx);
    show(&view, cx, two_trees());
    view.update(cx, |view, cx| {
        view.tasks.config = Some(crate::config::Tasks::default());
        view.tasks.confirm_cancel = Some(6);
        assert!(!view.open_task_tidy_by_id(5, cx), "a confirm is open");
        assert!(view.tasks.tidy.is_none());
        view.tasks.confirm_cancel = None;
        assert!(view.open_task_tidy_by_id(5, cx));
        assert_eq!(view.tasks.tidy.as_ref().map(|dialog| dialog.root), Some(5));
        assert!(view.has_dialog());
    });
}

#[test]
fn every_reason_a_worktree_stays_and_every_removal_has_its_own_words() {
    let kept = [
        Kept::CheckFailed,
        Kept::Needed { by: 9 },
        Kept::NotMerged,
        Kept::OnHost,
        Kept::Skipped(Skip::AgentBusy),
        Kept::Skipped(Skip::ArchiveScript),
        Kept::Skipped(Skip::Dirty),
        Kept::Skipped(Skip::HeadMoved),
        Kept::Skipped(Skip::IgnoredFiles),
        Kept::WorkspaceClosed,
        Kept::WorkspaceMoved,
    ];
    let labels: Vec<String> = kept.iter().map(|&kept| tidy::kept_label(kept)).collect();
    let unique: HashSet<&String> = labels.iter().collect();
    assert_eq!(unique.len(), labels.len(), "{labels:?}");
    assert!(labels[1].contains('9'), "names the task that needs it");
    let removed = [
        Removed::Failed(crate::tasks::Error::NotFound { id: 4 }),
        Removed::Gone,
        Removed::Kept(Kept::WorkspaceMoved),
        Removed::Ok,
    ];
    let words: Vec<String> = removed.iter().map(tidy::removed_label).collect();
    let unique: HashSet<&String> = words.iter().collect();
    assert_eq!(unique.len(), words.len(), "{words:?}");
    assert!(words.iter().all(|word| !word.is_empty()));
}
