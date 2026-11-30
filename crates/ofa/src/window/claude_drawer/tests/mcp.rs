//! Refresh checks the servers with an injected `claude mcp list`, once at a
//! time, and drops an answer for a pane the drawer no longer shows.
use super::*;
use crate::extensions::ServerStatus;

fn listed(_: Place<'_>) -> Result<String, crate::extensions::Error> {
    Ok("db: npx db - ✓ Connected\nweb: https://x - ✗ Failed to connect\n".into())
}

fn drawer_with(view: &Entity<HerdrWindow>, ambiguous: bool, cx: &mut VisualTestContext) {
    show(
        view,
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", ambiguous))),
        cx,
    );
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.claude_drawer.as_mut().unwrap().runner = listed
        })
    });
}

fn refresh(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| view.update(cx, |view, cx| view.refresh_claude_drawer(cx)));
}

#[gpui::test]
fn refresh_merges_the_live_status_onto_the_rows(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    drawer_with(&view, false, cx);
    refresh(&view, cx);
    assert!(view.read_with(cx, |view, _| view.claude_mcp_running()));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.claude_mcp_running());
        let drawer = view.claude_drawer.as_ref().unwrap();
        let rows: Vec<(&str, Option<ServerStatus>)> = drawer
            .connectors
            .iter()
            .map(|row| (row.name.as_str(), row.status))
            .collect();
        assert_eq!(
            rows,
            [
                ("db", Some(ServerStatus::Connected)),
                ("web", Some(ServerStatus::Failed))
            ]
        );
        assert_eq!(drawer.connectors[1].scope, Scope::Live);
    });
}

#[gpui::test]
fn an_answer_for_a_pane_left_is_dropped(cx: &mut TestAppContext) {
    let (view, cx) = drawer_with_switch(cx);
    view.read_with(cx, |view, _| {
        let drawer = view.claude_drawer.as_ref().unwrap();
        assert!(matches!(drawer.mcp, Mcp::Idle));
        assert!(!view.claude_mcp_running());
    });
}

fn drawer_with_switch(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    drawer_with(&view, false, cx);
    refresh(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let drawer = view.claude_drawer.as_mut().unwrap();
            drawer.retarget(Some(target("p2")));
            drawer.apply(
                resolved(target("p2"), Ok(gathered("/t/b.jsonl", false))),
                &mut view.claude_kept,
            );
        })
    });
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn one_run_at_a_time_even_across_a_reopened_drawer(cx: &mut TestAppContext) {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn counted(place: Place<'_>) -> Result<String, crate::extensions::Error> {
        RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        listed(place)
    }
    let (view, cx) = drawer_window(cx);
    drawer_with(&view, false, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.claude_drawer.as_mut().unwrap().runner = counted
        })
    });
    refresh(&view, cx);
    refresh(&view, cx);
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_claude_drawer(cx)));
    drawer_with(&view, false, cx);
    refresh(&view, cx);
    cx.run_until_parked();
    assert_eq!(RUNS.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[gpui::test]
fn an_unknown_profile_runs_nothing(cx: &mut TestAppContext) {
    fn never(_: Place<'_>) -> Result<String, crate::extensions::Error> {
        panic!("claude mcp list ran for an unknown profile")
    }
    let (view, cx) = drawer_window(cx);
    drawer_with(&view, true, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.claude_drawer.as_mut().unwrap().runner = never
        })
    });
    refresh(&view, cx);
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.claude_mcp_running()));
    assert!(cx.debug_bounds("claude-drawer-connectors").is_some());
}

#[gpui::test]
fn a_failed_check_is_kept_typed_and_shown(cx: &mut TestAppContext) {
    fn missing(_: Place<'_>) -> Result<String, crate::extensions::Error> {
        Err(crate::extensions::Error::Missing("claude"))
    }
    let (view, cx) = drawer_with_runner(cx, missing);
    view.read_with(cx, |view, _| {
        let drawer = view.claude_drawer.as_ref().unwrap();
        assert!(matches!(
            drawer.mcp,
            Mcp::Failed(crate::claude_session::Error::Extensions(_))
        ));
        // The configured rows stay, without a status.
        assert_eq!(drawer.connectors.len(), 1);
        assert_eq!(drawer.connectors[0].status, None);
    });
}

fn drawer_with_runner(
    cx: &mut TestAppContext,
    runner: Runner,
) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    drawer_with(&view, false, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.claude_drawer.as_mut().unwrap().runner = runner
        })
    });
    refresh(&view, cx);
    cx.run_until_parked();
    draw(cx);
    (view, cx)
}
