//! The App Updates dialog's Run in background button, the status bar chips,
//! and the toast for a backgrounded run. No test starts a real run: the
//! updater's state is set by hand.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::sidebar::layout_tests::{fixture_window, full_draw};
use core::prelude::v1::test;
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

fn downloading() -> State {
    State::Downloading {
        received: 42,
        total: 100,
    }
}

fn available() -> State {
    State::Available {
        version: "2.0.0".into(),
        notes: String::new(),
    }
}

fn window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        fixture_window(window, cx)
    });
    cx.simulate_resize(size(px(1400.), px(700.)));
    (view, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
}

fn toasts(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<(String, Option<String>)> {
    view.read_with(cx, |view, _| {
        view.endpoints[0]
            .toasts
            .entries
            .iter()
            .map(|(_, notice)| (notice.title.clone(), notice.body.clone()))
            .collect()
    })
}

#[test]
fn the_app_chip_shows_work_under_way_and_a_check_only_when_sent_away() {
    let (label, progress) = app_chip(&downloading(), false).unwrap();
    assert_eq!(label, "Updating OFA 42%");
    assert!(matches!(progress, Progress::Fraction(f) if (f - 0.42).abs() < 1e-6));
    let unknown = State::Downloading {
        received: 5,
        total: 0,
    };
    assert_eq!(app_chip(&unknown, false).unwrap().0, "Updating OFA...");
    for state in [
        State::Installing,
        State::Upgrading {
            detail: "==> Upgrading".into(),
        },
    ] {
        assert_eq!(app_chip(&state, false).unwrap().0, "Installing OFA...");
    }
    assert!(app_chip(&State::Checking, false).is_none());
    assert_eq!(
        app_chip(&State::Checking, true).unwrap().0,
        "Checking for updates..."
    );
    for state in [
        State::Idle,
        State::Current,
        available(),
        State::Ready {
            version: "2.0.0".into(),
        },
        State::Restart {
            version: "2.0.0".into(),
        },
        State::Restarting,
        State::Cancelling,
        State::Error("offline".into()),
        State::Disabled("no key".into()),
    ] {
        assert!(app_chip(&state, true).is_none(), "{state:?}");
    }
}

#[test]
fn every_notice_has_its_own_text() {
    let texts = [
        UpdateNotice::Available("2.0.0".into()),
        UpdateNotice::Failed("offline".into()),
        UpdateNotice::Homebrew,
        UpdateNotice::Ready,
        UpdateNotice::Restart,
        UpdateNotice::UpToDate,
    ]
    .iter()
    .map(notice_text)
    .collect::<Vec<_>>();
    assert_eq!(texts[0], "Update available: 2.0.0");
    assert_eq!(texts[1], "Update failed: offline");
    let unique = texts.iter().collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), texts.len());
}

#[gpui::test]
fn run_in_background_shows_while_a_run_is_going_and_closes_the_dialog(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.updater.set_state(downloading());
            view.open_app_update(false, window, cx);
        })
    });
    draw(cx);
    // The dialog is open, so no chip repeats it.
    assert!(cx.debug_bounds("status-update-app").is_none());
    let button = cx.debug_bounds("app-update-background").unwrap();
    cx.simulate_click(button.center(), Default::default());
    view.read_with(cx, |view, _| {
        assert_eq!(view.menu.page, None);
        assert!(view.update_background);
        assert_eq!(view.updater.state(), &downloading());
    });
    draw(cx);
    assert!(cx.debug_bounds("status-update-app-progress").is_some());
    // The chip reopens the dialog, which takes the run back.
    let chip = cx.debug_bounds("status-update-app").unwrap();
    cx.simulate_click(chip.center(), Default::default());
    view.read_with(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::AppUpdate));
        assert!(!view.update_background);
    });
}

#[gpui::test]
fn run_in_background_is_absent_once_settled_and_in_the_preview(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    for state in [available(), State::Current, State::Idle] {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.updater.set_state(state.clone());
                view.open_app_update(false, window, cx);
            })
        });
        draw(cx);
        assert!(cx.debug_bounds("app-update-panel").is_some());
        assert!(
            cx.debug_bounds("app-update-background").is_none(),
            "{state:?}"
        );
    }
    // The preview is synthetic: even a running preview state has no button.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.updater.set_state(State::Idle);
            view.open_update_progress_preview(downloading(), window, cx);
        })
    });
    draw(cx);
    assert!(cx.debug_bounds("app-update-panel").is_some());
    assert!(cx.debug_bounds("app-update-background").is_none());
}

#[gpui::test]
fn a_backgrounded_run_toasts_once_when_it_settles(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    view.update(cx, |view, cx| {
        view.update_background = true;
        view.updater.set_state(downloading());
        // Still going: nothing yet, and the run stays in the background.
        view.finish_background_update(&State::Checking, cx);
        assert!(view.update_background);
        view.updater.set_state(State::Current);
        view.finish_background_update(&State::Checking, cx);
        assert!(!view.update_background);
        view.finish_background_update(&State::Checking, cx);
    });
    assert_eq!(
        toasts(&view, cx),
        [("App Updates".into(), Some("OFA is up to date".into()))]
    );
}

#[gpui::test]
fn a_run_left_in_the_dialog_ends_without_a_toast(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    view.update(cx, |view, cx| {
        view.updater.set_state(State::Error("offline".into()));
        view.finish_background_update(&State::Checking, cx);
        // A flag left over from a run that had already settled clears quietly.
        view.update_background = true;
        view.finish_background_update(&State::Error("offline".into()), cx);
        assert!(!view.update_background);
    });
    assert!(toasts(&view, cx).is_empty());
}

#[gpui::test]
fn the_herdr_chip_shows_a_busy_run_while_its_dialog_is_closed(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    draw(cx);
    assert!(cx.debug_bounds("status-update-herdr").is_none());
    view.update(cx, |view, cx| {
        view.dependencies.busy = true;
        *view.dependencies.steps.lock().unwrap() = Steps {
            current: "herdr".into(),
            done: 1,
            total: 3,
        };
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("status-update-herdr-progress").is_some());
    let chip = cx.debug_bounds("status-update-herdr").unwrap();
    cx.simulate_click(chip.center(), Default::default());
    view.read_with(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::Dependencies));
    });
    draw(cx);
    assert!(cx.debug_bounds("status-update-herdr").is_none());
}

#[test]
fn the_percent_is_floored() {
    let state = State::Downloading {
        received: 996,
        total: 1000,
    };
    assert_eq!(app_chip(&state, false).unwrap().0, "Updating OFA 99%");
}

#[test]
fn the_herdr_chip_names_a_plugins_only_round() {
    let uncounted = Steps::default();
    let counted = Steps {
        current: "plugin".into(),
        done: 1,
        total: 2,
    };
    assert_eq!(herdr_chip(Round::Herdr, &uncounted).0, "Updating Herdr...");
    assert_eq!(
        herdr_chip(Round::Plugins, &uncounted).0,
        "Updating plugins..."
    );
    assert!(matches!(
        herdr_chip(Round::Plugins, &uncounted).1,
        Progress::Busy
    ));
    assert_eq!(herdr_chip(Round::Herdr, &counted).0, "Updating Herdr 2/2");
    let (label, progress) = herdr_chip(Round::Plugins, &counted);
    assert_eq!(label, "Updating plugins 2/2");
    assert!(matches!(progress, Progress::Working(f) if (f - 0.5).abs() < 1e-6));
}

#[gpui::test]
fn the_qa_preview_keeps_a_real_runs_background_flag(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.update_background = true;
            view.open_update_progress_preview(downloading(), window, cx);
            assert!(view.update_background);
            view.open_app_update(true, window, cx);
            assert!(view.update_background);
            view.open_app_update(false, window, cx);
            assert!(!view.update_background);
        })
    });
}

#[gpui::test]
fn a_narrow_bar_clips_the_chips_and_keeps_the_version(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    // Too narrow for both chips, wide enough for the bar without them.
    cx.simulate_resize(size(px(560.), px(500.)));
    draw(cx);
    let alone = cx.debug_bounds("status-version").unwrap();
    view.update(cx, |view, cx| {
        view.update_background = true;
        view.updater.set_state(downloading());
        view.dependencies.busy = true;
        cx.notify();
    });
    draw(cx);
    let version = cx.debug_bounds("status-version").unwrap();
    // The version pill keeps its place; the chips give way.
    assert_eq!(version, alone);
    let row = cx.debug_bounds("status-update-chips").unwrap();
    assert!(row.right() <= version.left(), "{row:?} {version:?}");
    let mut widths = px(0.);
    for name in ["status-update-app", "status-update-herdr"] {
        let chip = cx.debug_bounds(name).unwrap();
        assert!(
            chip.size.width >= px(CHIP_MIN_WIDTH) - px(0.5),
            "{name} {chip:?}"
        );
        widths += chip.size.width;
    }
    // The row is clipped rather than widened to hold both chips.
    assert!(row.size.width < widths, "{row:?}");
}
