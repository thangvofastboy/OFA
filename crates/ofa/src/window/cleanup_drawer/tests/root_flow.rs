use super::*;
use crate::cleanup::{
    Item, RemoveProgress, SystemEntry, Target,
    fixtures::{Package, Snap},
};
use crate::config::RightBarItem as BarItem;
use std::sync::atomic::Ordering;

/// A cache, then one of each system item: the apt cache, two packages, a
/// snap revision and the journal.
fn root_report() -> Report {
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report
        .caches
        .found
        .push(cache("/w/app", "target", CacheSize::Exact(2048)));
    report.system.found = vec![
        SystemEntry::AptCache(CacheSize::Exact(5 << 20)),
        SystemEntry::Package(Package {
            kernel: false,
            name: "libold1".into(),
        }),
        SystemEntry::Package(Package {
            kernel: false,
            name: "libold2".into(),
        }),
        SystemEntry::Snap(Snap {
            name: "core20".into(),
            revision: "1974".into(),
            size: Some(3 << 20),
        }),
        SystemEntry::Journal(7 << 20),
    ];
    report
}

/// Sets the running removal's progress to `item`, running `command`.
fn running(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    item: &Item,
    command: Option<&str>,
) {
    view.read_with(cx, |view, _| {
        let Some(Removal::Running { progress, .. }) =
            &view.cleanup_drawer.as_ref().unwrap().removal
        else {
            panic!("no removal running");
        };
        *progress.lock().unwrap() = Some(RemoveProgress {
            command: command.map(str::to_owned),
            done: 1,
            item: item.clone(),
            total: 6,
        });
    });
}

fn close(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    let closed = cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    draw(cx);
    assert_eq!(
        closed,
        view.read_with(cx, |view, _| view.cleanup_drawer.is_none())
    );
    closed
}

#[gpui::test]
fn the_drawer_cannot_close_while_a_command_runs_as_the_administrator(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let items = report.items();
    let system = &items[1];
    assert!(matches!(system.target(), Target::System(_)));
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));

    running(&view, cx, system, Some("pkexec /usr/bin/apt-get clean"));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-root-lock").is_some());
    assert!(!close(&view, cx));
    cx.update(|window, cx| view.update(cx, |view, cx| view.toggle_cleanup_drawer(window, cx)));
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_some()));
    assert!(!cancelled.load(Ordering::Acquire));

    // Between two commands it may close: the next one sees the flag.
    running(&view, cx, system, None);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-root-lock").is_none());
    assert!(close(&view, cx));
    assert!(cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn in_process_closing_cancels_as_before(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let items = report.items();
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    running(&view, cx, &items[0], Some("docker image rm x"));
    assert!(close(&view, cx));
    assert!(cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn the_orchestrator_waits_for_a_command_run_as_the_administrator(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let system = report.items()[1].clone();
    cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    running(&view, cx, &system, Some("pkexec /usr/bin/apt-get clean"));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_orchestrator_popup(0.5, window, cx, |_, _| {});
        })
    });
    view.read_with(cx, |view, _| {
        assert!(view.cleanup_drawer.is_some());
        assert!(view.orchestrator_popup.is_none());
        assert!(view.flash.is_some());
    });
}

#[cfg(target_os = "linux")] // only Linux has system groups
#[gpui::test]
fn the_confirmation_says_how_many_password_prompts_follow(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let count = report.items().len();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_report(&report, &[]);
            let Some(CleanupDrawer {
                scan: Scan::Done(listing),
                ..
            }) = &mut view.cleanup_drawer
            else {
                panic!("no listing");
            };
            for item in 0..count {
                if !listing.is_ticked(item) {
                    listing.toggle(item);
                }
            }
            view.ask_cleanup_removal(cx);
        })
    });
    draw(cx);
    // apt-get, one dpkg for both packages, the snap, journalctl.
    assert_eq!(
        view.read_with(cx, |view, _| view.cleanup_drawer.as_ref().unwrap().prompts),
        4
    );
    assert!(cx.debug_bounds("cleanup-confirm-prompts").is_some());
}

#[gpui::test]
fn no_prompt_count_without_a_system_item(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let mut report = root_report();
    report.system.found.clear();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_report(&report, &[]);
            view.ask_cleanup_removal(cx);
        })
    });
    draw(cx);
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().confirming
    }));
    assert!(cx.debug_bounds("cleanup-confirm-prompts").is_none());
}

#[gpui::test]
fn a_right_bar_item_refused_while_cleanup_runs_as_root_lights_nothing(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let system = report.items()[1].clone();
    cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    running(&view, cx, &system, Some("pkexec /usr/bin/apt-get clean"));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.right_bar_click(BarItem::Notes, window, cx);
        })
    });
    view.read_with(cx, |view, _| {
        assert!(view.orchestrator_popup.is_none());
        assert_eq!(view.drawer_item, None);
        assert_eq!(view.active_item(), Some(BarItem::Cleanup));
    });
}
