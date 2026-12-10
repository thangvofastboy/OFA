// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/menu/workspace/creations/tests.rs.
// Changes: OFA's fixture daemon; answers are placed in the mailbox's creation slot by hand.
use super::*;
use crate::menu::CreationPhase;
use serde_json::json;

/// Opens the New worktree dialog on `w3` and presses Create.
fn submit(daemon: &mut Daemon<'_>) {
    let view = daemon.view.clone();
    daemon.cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.menu.reset();
            view.open_workspace_menu("w3", Default::default(), window, cx);
            view.open_workspace_dialog(WorkspaceAction::NewWorktree, window, cx);
        })
    });
    daemon
        .cx
        .update(|window, cx| view.update(cx, |view, cx| view.submit_workspace_dialog(window, cx)));
}

/// The request waiting in the creation slot, with its answer if any.
fn slot(view: &HerdrWindow) -> Option<(String, bool)> {
    let inbox = view.endpoints[0].connection.inbox.lock().unwrap();
    inbox
        .creation_response
        .as_ref()
        .map(|(id, answer)| (id.clone(), answer.is_some()))
}

fn answer(view: &HerdrWindow, response: serde_json::Value) {
    let mut inbox = view.endpoints[0].connection.inbox.lock().unwrap();
    if let Some((_, answer)) = &mut inbox.creation_response {
        *answer = Some(Ok(response));
    }
}

fn phases(view: &HerdrWindow) -> Vec<CreationPhase> {
    let endpoint = view.endpoints[0].id.clone();
    view.creations
        .under(&endpoint, "w3")
        .map(|item| item.phase().clone())
        .collect()
}

fn created(workspace: &str) -> serde_json::Value {
    json!({"result": {"type": "worktree_created", "workspace": {"workspace_id": workspace}}})
}

/// Create closes the dialog at once, leaves Herdr's focus alone, and shows
/// the creation under the workspace it was asked from.
#[gpui::test]
fn create_closes_the_dialog_at_once_and_shows_a_row(cx: &mut gpui::TestAppContext) {
    let mut daemon = on_daemon(cx);
    submit(&mut daemon);
    let view = daemon.view.clone();
    daemon.cx.update(|_, cx| {
        let view = view.read(cx);
        assert!(view.menu.page.is_none());
        assert!(view.menu.error.is_none(), "{:?}", view.menu.error);
        assert_eq!(phases(view), [CreationPhase::Creating]);
        assert!(matches!(slot(view), Some((_, false))));
    });
    assert_eq!(daemon.created_request()["params"]["focus"], false);
    daemon.client.handle.disconnect();
}

/// The answer waits in the creation's own slot even when another dialog
/// asked the daemon meanwhile, and the window follows the new checkout
/// because the user is still where they asked from.
#[gpui::test]
fn the_answer_lands_after_another_dialog_and_follows_when_still_there(
    cx: &mut gpui::TestAppContext,
) {
    let mut daemon = on_daemon(cx);
    submit(&mut daemon);
    let view = daemon.view.clone();
    daemon.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.endpoints[0]
                .connection
                .inbox
                .lock()
                .unwrap()
                .dialog_response = Some(("other".into(), None));
            answer(view, created("w6"));
            view.poll_creations(cx);
            assert!(phases(view).is_empty());
            assert!(slot(view).is_none());
            assert_eq!(
                view.pending_navigation,
                Some(crate::NavigationTarget::Workspace("w6".into()))
            );
            let inbox = view.endpoints[0].connection.inbox.lock().unwrap();
            assert!(matches!(&inbox.dialog_response, Some((id, None)) if id == "other"));
        })
    });
    daemon.client.handle.disconnect();
}

/// Someone who moved to another tab is not pulled back to the new checkout.
#[gpui::test]
fn a_user_who_moved_on_is_left_where_they_are(cx: &mut gpui::TestAppContext) {
    let mut daemon = on_daemon(cx);
    submit(&mut daemon);
    let view = daemon.view.clone();
    daemon.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap()).focused_tab_id =
                Some("elsewhere".into());
            view.pending_navigation = None;
            answer(view, created("w6"));
            view.poll_creations(cx);
            assert!(phases(view).is_empty());
            assert!(view.pending_navigation.is_none());
        })
    });
    daemon.client.handle.disconnect();
}

/// One creation waits per device; a refusal stays on the row, and Retry
/// asks again with the same request.
#[gpui::test]
fn a_refusal_stays_with_retry_and_one_creation_waits_per_device(cx: &mut gpui::TestAppContext) {
    let mut daemon = on_daemon(cx);
    submit(&mut daemon);
    submit(&mut daemon);
    let view = daemon.view.clone();
    daemon.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            assert!(
                view.menu
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("already being created")),
                "{:?}",
                view.menu.error
            );
            assert_eq!(view.creations.under(&view.endpoints[0].id, "w3").count(), 1);
            let (first, _) = slot(view).unwrap();
            answer(
                view,
                json!({"error": {"code": "worktree_create_failed", "message": "branch exists"}}),
            );
            view.poll_creations(cx);
            assert_eq!(
                phases(view),
                [CreationPhase::Failed(
                    "worktree_create_failed: branch exists".into()
                )]
            );
            let key = view
                .creations
                .under(&view.endpoints[0].id, "w3")
                .next()
                .unwrap()
                .key();
            view.retry_creation(key, cx);
            assert_eq!(phases(view), [CreationPhase::Creating]);
            let (second, answered) = slot(view).unwrap();
            assert!(second != first && !answered);
        })
    });
    daemon.client.handle.disconnect();
}

/// A connection that goes away before Herdr answers fails the row rather
/// than leaving it waiting, and nothing is sent again on its own.
#[gpui::test]
fn a_lost_connection_fails_the_row(cx: &mut gpui::TestAppContext) {
    let mut daemon = on_daemon(cx);
    submit(&mut daemon);
    let view = daemon.view.clone();
    daemon.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            // A reconnect gives the bridge a new mailbox and drops the old one.
            view.endpoints[0].connection.inbox =
                std::sync::Arc::new(std::sync::Mutex::new(view.live.clone()));
            view.poll_creations(cx);
            assert!(matches!(
                phases(view).as_slice(),
                [CreationPhase::Failed(_)]
            ));
            assert!(slot(view).is_none());
            let key = view
                .creations
                .under(&view.endpoints[0].id, "w3")
                .next()
                .unwrap()
                .key();
            view.dismiss_creation(key, cx);
            assert!(phases(view).is_empty());
        })
    });
    daemon.client.handle.disconnect();
}
