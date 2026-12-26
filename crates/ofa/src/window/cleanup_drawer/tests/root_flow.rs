use super::*;
use crate::cleanup::{
    Item, RemoveProgress, SystemEntry, Target,
    fixtures::{Package, Snap},
};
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

/// Presses Stop, as the drawer's button does.
fn stop(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| view.update(cx, |view, cx| view.stop_cleanup(cx)));
    draw(cx);
}

fn hidden(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer.is_some() && view.shown_cleanup_drawer().is_none()
    })
}

#[gpui::test]
fn stop_waits_for_a_command_run_as_the_administrator(cx: &mut TestAppContext) {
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
    stop(&view, cx);
    assert!(!cancelled.load(Ordering::Acquire));
    assert!(view.read_with(cx, |view, _| view.flash.is_some()));

    // Between two commands it may stop: the next one sees the flag.
    running(&view, cx, system, None);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-root-lock").is_none());
    stop(&view, cx);
    assert!(cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn closing_during_a_command_run_as_the_administrator_hides(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let system = report.items()[1].clone();
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    running(&view, cx, &system, Some("pkexec /usr/bin/apt-get clean"));
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    draw(cx);
    assert!(hidden(&view, cx));
    assert!(cx.debug_bounds("cleanup-drawer").is_none());
    assert!(!cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn in_process_stop_cancels_as_before(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let items = report.items();
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    running(&view, cx, &items[0], Some("docker image rm x"));
    stop(&view, cx);
    assert!(cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn the_orchestrator_hides_a_command_run_as_the_administrator(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let report = root_report();
    let system = report.items()[1].clone();
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    running(&view, cx, &system, Some("pkexec /usr/bin/apt-get clean"));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_orchestrator_popup(0.5, window, cx, |_, _| {});
        })
    });
    assert!(hidden(&view, cx));
    assert!(!cancelled.load(Ordering::Acquire));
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
    // All system items combine into a single prompt.
    assert_eq!(
        view.read_with(cx, |view, _| view.cleanup_drawer.as_ref().unwrap().prompts),
        1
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
