use super::*;
use crate::cleanup::{Reason, Refused, RemoveError};
use crate::sidebar::layout_tests::fixture_window;

/// Probe `w4` as `report` says and ask to send it.
fn send(
    view: &mut HerdrWindow,
    report: crate::Result<Report>,
) -> Result<crate::cleanup::Requested, Box<Refused>> {
    let probed = drawer_probe(view, 4, report);
    view.request_cleanup_removal(probed)
}

/// [`merged_window`] on this machine's daemon.
fn local_window(view: &mut HerdrWindow) -> Candidate {
    let candidate = merged_window(view);
    view.live.local_daemon_peer = true;
    candidate
}

#[gpui::test]
fn a_drawer_removal_is_decided_again_and_waits_for_any_other_removal(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let candidate = local_window(view);
            // Another removal waits on the daemon: nothing is sent over it.
            view.merged_cleanup.removing = Some((candidate.clone(), "auto".into()));
            let busy = send(view, Ok(clean()));
            // Handed back whole, to be probed and sent again later.
            assert!(matches!(
                busy,
                Err(refused) if matches!(refused.reason, Reason::Busy)
                    && refused.job.workspace() == "w4"
            ));
            assert!(view.cleanup_removal_waiting());
            assert_eq!(
                view.merged_cleanup
                    .removing
                    .as_ref()
                    .map(|(_, id)| id.as_str()),
                Some("auto")
            );
            view.merged_cleanup.removing = None;

            let archive = Report {
                archive: true,
                ..clean()
            };
            assert!(matches!(
                send(view, Ok(archive)),
                Err(refused) if matches!(refused.reason, Reason::Kept(Skip::ArchiveScript))
            ));
            assert!(matches!(
                send(view, Err(crate::Error::StaleWorkspace)),
                Err(refused) if matches!(refused.reason, Reason::Failed(RemoveError::Probe(_)))
            ));
            assert!(view.merged_cleanup.removing.is_none());

            // A clean checkout goes the automatic cleanup's way, which this
            // fixture cannot send; the automatic check of it is dropped.
            view.merged_cleanup.probe = Some(checked(&candidate));
            assert!(matches!(
                send(view, Ok(clean())),
                Err(refused) if matches!(refused.reason, Reason::Failed(RemoveError::Queue(_)))
            ));
            assert!(view.merged_cleanup.probe.is_none());
            assert!(view.merged_cleanup.removing.is_none());

            view.live.local_daemon_peer = false;
            assert!(matches!(
                send(view, Ok(clean())),
                Err(refused) if matches!(refused.reason, Reason::NotLocal)
            ));
        })
    });
}

#[test]
fn a_removal_is_never_forced_nor_trusts_the_repository() {
    assert_eq!(
        remove_params("w4"),
        serde_json::json!({"workspace_id": "w4", "force": false, "trust_repository": false})
    );
}

#[gpui::test]
fn a_drawer_removal_is_answered_while_the_automatic_cleanup_is_off(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let candidate = local_window(view);
            assert!(!view.config.remove_merged_worktrees);
            view.merged_cleanup.scope = view.cleanup_scope();
            view.merged_cleanup.removing = Some((candidate.clone(), "drawer".into()));
            view.update_merged_cleanup(window, cx);
            assert!(view.cleanup_removal_waiting());
            view.live.cleanup_response = Some((
                "drawer".into(),
                Some(Ok(serde_json::json!({"result": {
                    "type": "worktree_removed", "workspace_id": "w4"
                }}))),
            ));
            view.update_merged_cleanup(window, cx);
            assert!(!view.cleanup_removal_waiting());
            assert_eq!(
                view.flash.as_ref().map(|(flash, _)| flash),
                Some(&crate::window::Flash::success(
                    "Removed the worktree of merged pull request #8"
                ))
            );

            // A removal from an older connection is dropped, not waited on.
            view.merged_cleanup.scope = None;
            view.merged_cleanup.removing = Some((candidate, "old".into()));
            view.update_merged_cleanup(window, cx);
            assert!(!view.cleanup_removal_waiting());
        })
    });
}

/// A drawer removal of `w4` as sent on the fixture's connection, `id`.
fn sent(view: &mut HerdrWindow, id: &str) -> crate::cleanup::Requested {
    let candidate = local_window(view);
    view.merged_cleanup.scope = view.cleanup_scope();
    view.merged_cleanup.removing = Some((candidate, id.into()));
    let (epoch, generation, _) = view.cleanup_scope().unwrap();
    drawer_probe(view, 4, Ok(clean()))
        .job
        .requested((epoch, generation), id.into())
}

#[gpui::test]
fn the_daemons_answer_comes_before_the_snapshot_drops_the_workspace(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let requested = sent(view, "drawer");
            view.update_merged_cleanup(window, cx);
            assert_eq!(view.cleanup_removal_answer(&requested), None);
            view.live.cleanup_response = Some((
                "drawer".into(),
                Some(Ok(serde_json::json!({"result": {
                    "type": "worktree_removed", "workspace_id": "w4"
                }}))),
            ));
            view.update_merged_cleanup(window, cx);
            // Answered, while the snapshot still shows the workspace.
            assert_eq!(
                view.cleanup_removal_answer(&requested),
                Some(&Answer::Removed)
            );
            let snapshot = view.live.snapshot.clone().unwrap();
            assert_eq!(
                crate::cleanup::confirmed(&requested, &snapshot),
                Some(false)
            );
            // Kept across later updates with the automatic cleanup off.
            view.update_merged_cleanup(window, cx);
            assert_eq!(
                view.cleanup_removal_answer(&requested),
                Some(&Answer::Removed)
            );
            // Another connection's request with the same ID is not it.
            let mut other = requested.clone();
            other.connection.1 += 1;
            assert_eq!(view.cleanup_removal_answer(&other), None);
        })
    });
}

#[gpui::test]
fn a_refusal_is_told_apart_from_a_snapshot_that_lags(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let requested = sent(view, "drawer");
            view.live.cleanup_response = Some((
                "drawer".into(),
                Some(Ok(serde_json::json!({"error": {
                    "code": "dirty_worktree_requires_force",
                    "message": "modified or untracked files"
                }}))),
            ));
            view.update_merged_cleanup(window, cx);
            assert_eq!(
                view.cleanup_removal_answer(&requested),
                Some(&Answer::Refused {
                    code: Some("dirty_worktree_requires_force".into()),
                    message: "modified or untracked files".into(),
                })
            );
            assert!(!view.cleanup_removal_waiting());
        })
    });
}
