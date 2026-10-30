#![allow(clippy::unwrap_used)]

use super::*;
use crate::processes::{Command, Entry};
use core::prelude::v1::test;
use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};

mod branch;
mod drawer;
mod filter;

fn row(pid: u32, depth: usize) -> Row {
    Row {
        entry: Entry {
            identity: Identity { pid, started: 1 },
            parent: None,
            name: format!("proc{pid}"),
            command: format!("proc{pid} --stdio"),
            cpu: Some(2.5),
            memory: 40 << 20,
        },
        depth,
        foreground: false,
    }
}

fn listing(pids: &[(u32, usize)]) -> Update {
    Update::Listing(Ok(Listing {
        rows: pids.iter().map(|(pid, depth)| row(*pid, *depth)).collect(),
        hidden: 0,
        cpu: 5.,
        memory: 80 << 20,
    }))
}

#[test]
fn each_outcome_reads_as_a_sentence() {
    assert_eq!(report(Outcome::Signalled), "Asked the process to quit.");
    assert_eq!(
        report(Outcome::Refused(Refusal::Exited)),
        "The process had already exited."
    );
    assert_eq!(
        report(Outcome::Refused(Refusal::Elsewhere)),
        "The process is no longer this app's, left running."
    );
    assert_eq!(
        report(Outcome::Failed),
        "The process could not be signalled."
    );
}

#[gpui::test]
fn a_started_process_ends_after_asking_and_the_app_itself_cannot(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        crate::sidebar::layout_tests::fixture_window(window, cx)
    });
    cx.simulate_resize(size(px(1000.), px(800.)));
    let (watch, updates, commands) = Watch::fake();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.show_app_processes(watch, window, cx));
        window.draw(cx).clear(cx);
    });
    updates.send(listing(&[(10, 0), (20, 1), (30, 1)])).unwrap();
    let tick = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| v.poll_app_processes(cx));
            window.draw(cx).clear(cx);
        })
    };
    tick(cx);
    // The drawer slides in on the clock; clicks land once it has.
    std::thread::sleep(std::time::Duration::from_millis(300));
    tick(cx);
    for selector in ["app-process-0", "app-process-1", "app-process-2"] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    assert!(cx.debug_bounds("app-processes-total").is_some());
    // The app's own row has no End button.
    assert!(cx.debug_bounds("app-process-end-0").is_some());
    let root = cx.debug_bounds("app-process-end-0").unwrap().center();
    cx.simulate_click(root, Modifiers::default());
    tick(cx);
    assert!(cx.debug_bounds("app-processes-confirm").is_none());

    // End asks first; Escape takes the question back.
    let end = cx.debug_bounds("app-process-end-1").unwrap().center();
    cx.simulate_click(end, Modifiers::default());
    tick(cx);
    assert!(cx.debug_bounds("app-processes-confirm").is_some());
    cx.simulate_keystrokes("escape");
    tick(cx);
    assert!(cx.debug_bounds("app-processes-confirm").is_none());
    assert_eq!(
        view.read_with(cx, |v, _| v.menu.page),
        Some(Page::AppProcesses)
    );
    assert!(commands.try_recv().is_err(), "nothing was signalled");

    // Confirmed, exactly that process is signalled.
    let end = cx.debug_bounds("app-process-end-2").unwrap().center();
    cx.simulate_click(end, Modifiers::default());
    tick(cx);
    let confirm = cx.debug_bounds("app-processes-end").unwrap().center();
    cx.simulate_click(confirm, Modifiers::default());
    assert_eq!(
        commands.try_recv().unwrap(),
        Command::Kill(vec![Identity {
            pid: 30,
            started: 1
        }])
    );
    updates
        .send(Update::Killed(vec![(
            Identity {
                pid: 30,
                started: 1,
            },
            Outcome::Signalled,
        )]))
        .unwrap();
    tick(cx);
    assert!(cx.debug_bounds("app-processes-confirm").is_none());
    assert!(cx.debug_bounds("app-processes-status").is_some());

    // Closing the dialog stops the worker.
    cx.simulate_keystrokes("escape");
    tick(cx);
    view.read_with(cx, |v, _| assert!(v.menu.app_processes.is_none()));
}
