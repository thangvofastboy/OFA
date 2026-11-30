//! What the refresh asks for, decided on the UI thread without a read.
use super::*;
use read::AskKind;

/// Herdr's protocol fixture: pane `w1:p1` in `/repo`, focused, in a linked
/// worktree on `main`.
pub(super) fn snapshot() -> herdr_client::protocol::ClientShellSnapshot {
    serde_json::from_str(include_str!(
        "../../../../../herdr-protocol/tests/fixtures/endpoint-snapshot-v1.json"
    ))
    .unwrap()
}

/// The drawer on the fixture's focused pane, as a local window opens it.
fn local_drawer(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Target {
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.live.snapshot = Some(std::sync::Arc::new(snapshot()));
            view.claude_drawer = Some(ClaudeDrawer::new(Shown::Loading));
            view.follow_focused_pane();
            view.claude_drawer.as_ref().unwrap().target.clone().unwrap()
        })
    })
}

fn ask(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<AskKind> {
    cx.update(|_, cx| view.update(cx, |view, _| view.claude_ask().map(|ask| ask.kind)))
}

#[gpui::test]
fn a_window_of_another_computer_asks_nothing(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click_item(&view, Item::Claude, cx);
    assert!(ask(&view, cx).is_none());
}

#[gpui::test]
fn a_new_pane_is_found_from_scratch_and_one_read_runs_at_a_time(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    local_drawer(&view, cx);
    assert!(matches!(ask(&view, cx), Some(AskKind::Resolve)));
    assert!(ask(&view, cx).is_none());
}

#[gpui::test]
fn a_shown_session_reads_its_tail_until_refresh(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let target = local_drawer(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let drawer = view.claude_drawer.as_mut().unwrap();
            // An unknown profile, so Refresh runs no `claude mcp list`.
            drawer.apply(
                resolved(target, Ok(gathered("/t/a.jsonl", true))),
                &mut view.claude_kept,
            );
        })
    });
    assert!(matches!(ask(&view, cx), Some(AskKind::Tail { .. })));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.claude_drawer.as_mut().unwrap().reading = None;
            view.refresh_claude_drawer(cx);
        })
    });
    assert!(matches!(ask(&view, cx), Some(AskKind::Resolve)));
}

#[gpui::test]
fn the_focused_pane_names_the_target_and_its_checkout(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let target = local_drawer(&view, cx);
    assert_eq!(
        target,
        Target {
            cwd: Some("/repo".into()),
            pane_id: "w1:p1".into(),
        }
    );
    view.read_with(cx, |view, _| {
        let environment = &view.claude_drawer.as_ref().unwrap().environment;
        assert_eq!(environment.branch.as_deref(), Some("main"));
        assert_eq!(environment.worktree.as_deref(), Some("main"));
    });
}

#[gpui::test]
fn a_late_read_from_a_closed_drawer_is_dropped(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let target = local_drawer(&view, cx);
    // The drawer's own read is in flight.
    assert!(ask(&view, cx).is_some());
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let own = view.claude_drawer.as_ref().unwrap().reading;
            let mut late = resolved(target.clone(), Ok(gathered("/t/old.jsonl", false)));
            late.serial = own.unwrap() + 100;
            view.apply_claude_read(late, cx);
            let drawer = view.claude_drawer.as_ref().unwrap();
            assert_eq!(drawer.reading, own);
            assert!(matches!(drawer.session, Shown::Loading));

            let mut answer = resolved(target, Ok(gathered("/t/a.jsonl", false)));
            answer.serial = own.unwrap();
            view.apply_claude_read(answer, cx);
            let drawer = view.claude_drawer.as_ref().unwrap();
            assert!(drawer.reading.is_none());
            assert!(matches!(drawer.session, Shown::Session(_)));
        })
    });
}

#[gpui::test]
fn a_pane_change_reads_nothing_while_the_app_is_behind(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let mut drawer = drawer_on("elsewhere");
            // As a local drawer's refresh would hold it.
            drawer._task = Some(Task::ready(()));
            view.claude_drawer = Some(drawer);
            view.live.snapshot = Some(std::sync::Arc::new(snapshot()));
            view.follow_claude_pane_when(false, cx);
            let drawer = view.claude_drawer.as_ref().unwrap();
            // It follows the pane, and leaves the read to the next tick.
            assert_eq!(drawer.target.as_ref().unwrap().pane_id, "w1:p1");
            assert!(drawer.reading.is_none());
        })
    });
}
