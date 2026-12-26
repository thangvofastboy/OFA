//! The Claude session drawer hides a clean up that runs, as the
//! orchestrator does, and the orchestrator closes the Claude drawer.
use super::*;
use crate::cleanup::{RemoveProgress, SystemEntry};
use std::sync::atomic::Ordering;

#[gpui::test]
fn the_claude_drawer_hides_a_command_run_as_the_administrator(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.system.found = vec![SystemEntry::Journal(7 << 20)];
    let system = report.items()[0].clone();
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    view.read_with(cx, |view, _| {
        let Some(Removal::Running { progress, .. }) =
            &view.cleanup_drawer.as_ref().unwrap().removal
        else {
            panic!("no removal running");
        };
        *progress.lock().unwrap() = Some(RemoveProgress {
            command: Some("pkexec /usr/bin/journalctl --vacuum-time=1s".into()),
            done: 0,
            item: system,
            total: 1,
        });
    });
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_claude_drawer(window, cx)));
    view.read_with(cx, |view, _| {
        assert!(view.cleanup_drawer.is_some());
        assert!(view.shown_cleanup_drawer().is_none());
        assert!(view.claude_drawer.is_some());
    });
    assert!(!cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn the_orchestrator_popup_closes_the_claude_drawer(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_claude_drawer(window, cx);
            view.open_orchestrator_popup(0.5, window, cx, |_, _| {});
        })
    });
    assert!(view.read_with(cx, |view, _| view.claude_drawer.is_none()));
}
