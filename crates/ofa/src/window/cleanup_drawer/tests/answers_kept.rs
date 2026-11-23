//! A worktree the daemon said it removed counts as removed even once the
//! window's own answers moved on: it keeps only its latest few, and drops
//! them all when the connection or the cleanup resets.
use super::{
    worktrees::{accepted, probed, removing_w4},
    *,
};
use crate::{
    cleanup::Requested,
    merged_cleanup::{Answer, tests::answer},
};
use removal::{Removal, Wire};
use std::sync::Arc;

/// The worktree sent, and the answer the stage copied for it.
fn sent(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
) -> Option<(Requested, Option<Answer>)> {
    view.read_with(cx, |view, _| {
        match view
            .cleanup_drawer
            .as_ref()
            .and_then(|d| d.removal.as_ref())
        {
            Some(Removal::Worktrees(stage)) => stage
                .sent()
                .next()
                .map(|(requested, kept)| (requested.clone(), kept.cloned())),
            _ => None,
        }
    })
}

#[gpui::test]
fn a_removed_answer_the_window_dropped_still_frees_the_worktree(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    removing_w4(
        &view,
        Wire {
            probe: probed,
            send: accepted,
        },
        &SLOT,
        cx,
    );
    tick_until(cx, |cx| sent(&view, cx).is_some());
    let (requested, _) = sent(&view, cx).unwrap();
    cx.update(|_, cx| view.update(cx, |view, _| answer(view, &requested, Answer::Removed)));
    tick_until(cx, |cx| {
        sent(&view, cx).is_some_and(|(_, kept)| kept == Some(Answer::Removed))
    });

    // The window's answers are gone, as after a reconnect or 32 newer ones.
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.merged_cleanup = Default::default();
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            snapshot
                .workspaces
                .retain(|workspace| workspace.workspace_id != "w4");
            view.live.snapshot = Some(Arc::new(snapshot));
            cx.notify();
        })
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.summary.is_some())
        })
    });
    let (freed, waiting) = view.read_with(cx, |view, _| {
        let summary = view
            .cleanup_drawer
            .as_ref()
            .unwrap()
            .summary
            .as_ref()
            .unwrap();
        (summary.freed.text(), summary.requested.len())
    });
    assert_eq!(freed, "1.0 MiB");
    assert_eq!(waiting, 0);
}
