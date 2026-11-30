//! The Claude session drawer waits for a command run as the administrator,
//! as the orchestrator does, and the orchestrator closes it.
use super::*;
use crate::cleanup::{RemoveProgress, SystemEntry};

#[gpui::test]
fn the_claude_drawer_waits_for_a_command_run_as_the_administrator(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.system.found = vec![SystemEntry::Journal(7 << 20)];
    let system = report.items()[0].clone();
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
    let opened =
        cx.update(|window, cx| view.update(cx, |view, cx| view.open_claude_drawer(window, cx)));
    assert_eq!(opened, crate::window::claude_drawer::Opened::CleanupBusy);
    view.read_with(cx, |view, _| {
        assert!(view.cleanup_drawer.is_some());
        assert!(view.claude_drawer.is_none());
        assert!(view.flash.is_some());
    });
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
