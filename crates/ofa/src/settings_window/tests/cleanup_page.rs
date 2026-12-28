//! Settings > Clean up: turning an automatic clean up on asks first, writes
//! the key and then arms exactly what it listed; turning one off disarms it;
//! a flag on that nothing armed says so; another OFA's state blocks turning
//! on. Every test stands in for the config file and `housekeeping.json`.
use super::*;
use crate::config::{AutoScopes, Cleanup};
use crate::housekeeping::state::{self, Consent};
use crate::settings_window::pages::cleanup::{
    self, Change, CleanupIo, HISTORY_SHOWN, every_hours, schedule_hours, whole,
};
use crate::settings_window::pages::text_fields::TextKey;
use gpui::{px, size};
use std::path::Path;

/// A stand-in for both files, kept alive by the returned directory.
pub(super) fn files(cleanup: &Cleanup) -> (CleanupIo, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let io = CleanupIo {
        cleanup: Arc::new(Mutex::new(cleanup.clone())),
        state: dir.path().join("housekeeping.json"),
    };
    (io, dir)
}

/// Opens the page on `cleanup` and waits for its state read.
pub(super) fn open(
    view: &Entity<SettingsWindow>,
    io: &CleanupIo,
    cleanup: Cleanup,
    cx: &mut VisualTestContext,
) {
    cx.simulate_resize(size(px(960.), px(3000.)));
    let io = io.clone();
    view.update(cx, |view, cx| {
        view.cleanup.io = Some(io);
        view.config.cleanup = cleanup;
        view.section = Section::Cleanup;
        view.open_cleanup_page(cx);
    });
    cx.run_until_parked();
    draw(cx);
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
}

pub(super) fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let point = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector}"))
        .center();
    cx.simulate_click(point, Default::default());
    cx.run_until_parked();
    draw(cx);
}

fn consent(path: &Path) -> state::FileConsent {
    state::read_at(path).state.consent.files
}

pub(super) fn saved(io: &CleanupIo) -> Cleanup {
    io.cleanup.lock().unwrap().clone()
}

fn arm(path: &Path, scopes: AutoScopes) {
    state::update_at(path, |state| {
        state.grant_settings(scopes, chrono::Utc::now())
    })
    .unwrap();
}

const AFTER_SCAN: AutoScopes = AutoScopes {
    after_scan: true,
    schedule: false,
    ssh: false,
};

const SCHEDULE: AutoScopes = AutoScopes {
    after_scan: false,
    schedule: true,
    ssh: false,
};

#[gpui::test]
fn turning_on_asks_first_and_cancel_writes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-after-scan-toggle", cx);
    let pending = view.read_with(cx, |view, _| view.cleanup.pending).unwrap();
    assert_eq!(pending.change, Some(Change::AfterScan(true)));
    assert_eq!(pending.confirm, AFTER_SCAN);
    assert!(cx.debug_bounds("cleanup-confirm").is_some());
    assert_eq!(
        saved(&io),
        Cleanup::default(),
        "nothing saved before the confirm"
    );
    click("cleanup-confirm-no", cx);
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_none()));
    assert_eq!(saved(&io), Cleanup::default());
    assert!(!io.state.exists(), "no state written");
}

#[gpui::test]
fn the_confirm_writes_the_key_then_arms_what_it_listed(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-after-scan-toggle", cx);
    click("cleanup-confirm-yes", cx);
    assert!(saved(&io).auto_after_scan);
    let consent = consent(&io.state);
    assert!(consent.after_scan.armed);
    assert!(consent.after_scan.settings.is_some());
    assert_eq!(consent.schedule, Consent::default(), "only what it listed");
    assert_eq!(consent.ssh, Consent::default());
    view.read_with(cx, |view, _| {
        assert!(view.config.cleanup.auto_after_scan, "reloaded");
        assert!(view.cleanup.pending.is_none());
    });
    assert!(cx.debug_bounds("cleanup-not-confirmed").is_none());
}

/// `auto_ssh` set while nothing was on asks nothing alone; it is asked
/// about, and armed, with the scope that makes it count.
#[gpui::test]
fn a_preset_ssh_is_confirmed_with_the_scope_that_turns_it_on(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let preset = Cleanup {
        auto_ssh: true,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&preset);
    open(&view, &io, preset, cx);
    assert!(cx.debug_bounds("cleanup-not-confirmed").is_none());
    click("cleanup-after-scan-toggle", cx);
    let pending = view.read_with(cx, |view, _| view.cleanup.pending).unwrap();
    assert_eq!(
        pending.confirm,
        AutoScopes {
            after_scan: true,
            schedule: false,
            ssh: true,
        }
    );
    click("cleanup-confirm-yes", cx);
    let consent = consent(&io.state);
    assert!(consent.after_scan.armed && consent.ssh.armed);
    assert!(!consent.schedule.armed);
}

#[gpui::test]
fn another_interval_while_armed_saves_at_once_and_keeps_the_consent(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let daily = Cleanup {
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&daily);
    arm(&io.state, SCHEDULE);
    let before = consent(&io.state);
    open(&view, &io, daily, cx);
    view.update(cx, |view, cx| {
        view.change_cleanup(Change::EveryHours(72), cx)
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_none()));
    assert_eq!(saved(&io).auto_every_hours, 72);
    assert_eq!(consent(&io.state), before, "no new grant");
}

#[gpui::test]
fn turning_off_disarms_and_keeps_the_stamp(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let on = Cleanup {
        auto_after_scan: true,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&on);
    arm(&io.state, AFTER_SCAN);
    open(&view, &io, on, cx);
    click("cleanup-after-scan-toggle", cx);
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_none()));
    assert!(!saved(&io).auto_after_scan);
    let consent = consent(&io.state);
    assert!(!consent.after_scan.armed);
    assert!(consent.after_scan.settings.is_some());
}

#[gpui::test]
fn a_flag_on_but_unarmed_says_so_and_its_confirm_arms_it(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let by_hand = Cleanup {
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&by_hand);
    open(&view, &io, by_hand.clone(), cx);
    assert!(cx.debug_bounds("cleanup-not-confirmed").is_some());
    click("cleanup-not-confirmed-confirm", cx);
    let pending = view.read_with(cx, |view, _| view.cleanup.pending).unwrap();
    assert_eq!((pending.change, pending.confirm), (None, SCHEDULE));
    click("cleanup-confirm-yes", cx);
    assert!(consent(&io.state).schedule.armed);
    assert_eq!(saved(&io), by_hand, "the config was already as asked");
    assert!(cx.debug_bounds("cleanup-not-confirmed").is_none());
}

#[gpui::test]
fn the_state_unread_is_not_called_unconfirmed(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    cx.simulate_resize(size(px(960.), px(3000.)));
    view.update(cx, |view, cx| {
        view.config.cleanup.auto_every_hours = 24;
        view.section = Section::Cleanup;
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("cleanup-schedule").is_some());
    assert!(cx.debug_bounds("cleanup-not-confirmed").is_none());
}

#[gpui::test]
fn another_versions_state_blocks_turning_on(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    std::fs::write(&io.state, br#"{"version": 99}"#).unwrap();
    open(&view, &io, Cleanup::default(), cx);
    assert!(cx.debug_bounds("cleanup-blocked").is_some());
    click("cleanup-after-scan-toggle", cx);
    view.update(cx, |view, cx| {
        view.change_cleanup(Change::EveryHours(24), cx)
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_none()));
    assert_eq!(saved(&io), Cleanup::default());
    assert_eq!(
        std::fs::read(&io.state).unwrap(),
        br#"{"version": 99}"#,
        "never written over"
    );
}

#[gpui::test]
fn a_confirm_while_another_save_runs_is_kept(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-after-scan-toggle", cx);
    view.update(cx, |view, _| view.saving = true);
    click("cleanup-confirm-yes", cx);
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_some()));
    assert_eq!(saved(&io), Cleanup::default());
    view.update(cx, |view, _| view.saving = false);
    click("cleanup-confirm-yes", cx);
    assert!(saved(&io).auto_after_scan);
    assert!(consent(&io.state).after_scan.armed);
}

#[gpui::test]
fn the_history_shows_the_last_runs_and_then_all(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    let runs = HISTORY_SHOWN + 2;
    state::update_at(&io.state, |state| {
        for id in 0..runs {
            state.push_record(run(id as u64));
        }
    })
    .unwrap();
    open(&view, &io, Cleanup::default(), cx);
    let row = |index: usize| -> &'static str { format!("cleanup-history-{index}").leak() };
    assert!(cx.debug_bounds(row(HISTORY_SHOWN - 1)).is_some());
    assert!(cx.debug_bounds(row(HISTORY_SHOWN)).is_none());
    click("cleanup-history-all", cx);
    assert!(cx.debug_bounds(row(runs - 1)).is_some());
}

#[gpui::test]
fn no_runs_yet_says_so(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    assert!(cx.debug_bounds("cleanup-history-empty").is_some());
    assert!(cx.debug_bounds("cleanup-history-all").is_none());
}

/// A finished scheduled run of this machine.
fn run(id: u64) -> crate::housekeeping::Record {
    serde_json::from_value(serde_json::json!({
        "at": "2026-12-26T10:00:00Z",
        "host": null,
        "id": id,
        "items": [],
        "kind": "files",
        "more": 0,
        "outcome": "done",
        "result": { "kind": "files", "freed": 1_073_741_824u64, "left": 1, "removed": 3 },
        "trigger": { "by": "schedule" },
    }))
    .unwrap()
}

#[test]
fn typed_and_picked_values_stay_in_their_bounds() {
    assert_eq!(schedule_hours(0), Some(0));
    assert_eq!(schedule_hours(3), Some(168));
    assert_eq!(schedule_hours(cleanup::SCHEDULES.len()), None);
    assert_eq!(every_hours(""), Some(0), "empty is off");
    assert_eq!(every_hours("6"), Some(6));
    assert_eq!(every_hours("5"), None);
    assert_eq!(every_hours("2161"), None);
    assert_eq!(every_hours("x"), None);
    let delay = crate::config::AUTO_DELAY_SECS;
    assert_eq!(
        whole("10", delay.clone()).and_then(|v| v.as_integer()),
        Some(10)
    );
    assert!(whole("9", delay.clone()).is_none());
    assert!(whole("-1", delay).is_none());
}

/// Turning one off removes its key, so the file stays one an OFA without
/// the automatic keys still loads.
#[test]
fn turning_off_removes_its_key() {
    assert_eq!(Change::AfterScan(true).key(), "cleanup.auto_after_scan");
    assert_eq!(Change::EveryHours(24).key(), "cleanup.auto_every_hours");
    assert_eq!(Change::Ssh(true).key(), "cleanup.auto_ssh");
    assert!(Change::AfterScan(false).value().is_none());
    assert!(Change::EveryHours(0).value().is_none());
    assert!(Change::Ssh(false).value().is_none());
    let value = |change: Change| change.value().unwrap();
    assert_eq!(value(Change::AfterScan(true)).as_bool(), Some(true));
    assert_eq!(value(Change::EveryHours(72)).as_integer(), Some(72));
}

/// Turning one scope off while another stays on unarmed saves at once: the
/// panel never holds back a turn-off, and nothing is armed by it.
#[gpui::test]
fn turning_one_off_never_asks_about_another_left_on(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let both = Cleanup {
        auto_after_scan: true,
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&both);
    arm(&io.state, AFTER_SCAN);
    open(&view, &io, both, cx);
    click("cleanup-after-scan-toggle", cx);
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_none()));
    let saved = saved(&io);
    assert!(!saved.auto_after_scan);
    assert_eq!(saved.auto_every_hours, 24);
    let consent = consent(&io.state);
    assert!(!consent.after_scan.armed);
    assert_eq!(consent.schedule, Consent::default(), "nothing granted");
}

#[gpui::test]
fn turning_off_works_under_another_versions_state(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let both = Cleanup {
        auto_after_scan: true,
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&both);
    std::fs::write(&io.state, br#"{"version": 99}"#).unwrap();
    open(&view, &io, both, cx);
    click("cleanup-after-scan-toggle", cx);
    assert!(view.read_with(cx, |view, _| view.cleanup.pending.is_none()));
    assert!(!saved(&io).auto_after_scan);
    assert_eq!(std::fs::read(&io.state).unwrap(), br#"{"version": 99}"#);
}

#[gpui::test]
fn typing_an_interval_while_off_asks_first(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    cx.update(|window, cx| {
        window.activate_window();
        view.update(cx, |view, cx| view.open_text_fields(window, cx));
    });
    draw(cx);
    click("cleanup-every-hours-control", cx);
    cx.simulate_input("24");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    draw(cx);
    let pending = view.read_with(cx, |view, _| view.cleanup.pending).unwrap();
    assert_eq!(
        (pending.change, pending.confirm),
        (Some(Change::EveryHours(24)), SCHEDULE)
    );
    assert_eq!(saved(&io), Cleanup::default());
    click("cleanup-confirm-no", cx);
    let shown = view.read_with(cx, |view, cx| {
        view.text_shown(TextKey::CleanupEveryHours, cx)
    });
    assert_eq!(shown.as_deref(), Some(""), "the saved interval is back");
    assert_eq!(saved(&io), Cleanup::default());
}

/// The key is written first; an arm that fails leaves the flag on and
/// unarmed, which does nothing, and the page says why.
#[gpui::test]
fn an_arm_that_fails_after_the_key_is_written_arms_nothing(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-after-scan-toggle", cx);
    std::fs::create_dir(&io.state).unwrap();
    click("cleanup-confirm-yes", cx);
    assert!(saved(&io).auto_after_scan, "the key was written");
    assert!(io.state.is_dir(), "nothing written in its place");
    assert!(cx.debug_bounds("cleanup-blocked").is_some());
}

#[gpui::test]
fn another_version_written_meanwhile_is_not_written_over(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-after-scan-toggle", cx);
    std::fs::write(&io.state, br#"{"version": 99}"#).unwrap();
    click("cleanup-confirm-yes", cx);
    assert!(saved(&io).auto_after_scan);
    assert_eq!(std::fs::read(&io.state).unwrap(), br#"{"version": 99}"#);
    assert!(cx.debug_bounds("cleanup-blocked").is_some());
}

/// A turn-off disarms before it removes its key: when the disarm cannot be
/// written, the key stays, the scope stays armed, and the page says so.
#[gpui::test]
fn a_failed_disarm_leaves_the_key_and_says_so(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let on = Cleanup {
        auto_after_scan: true,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&on);
    arm(&io.state, AFTER_SCAN);
    open(&view, &io, on.clone(), cx);
    let armed = std::fs::read(&io.state).unwrap();
    // The state file can no longer be replaced: its place is a directory
    // holding the old content, which the writer cannot read as a file.
    std::fs::remove_file(&io.state).unwrap();
    std::fs::create_dir(&io.state).unwrap();
    click("cleanup-after-scan-toggle", cx);
    assert_eq!(saved(&io), on, "the key was left as it was");
    assert!(cx.debug_bounds("cleanup-failed").is_some());
    std::fs::remove_dir(&io.state).unwrap();
    std::fs::write(&io.state, &armed).unwrap();
    assert!(consent(&io.state).after_scan.armed, "still armed");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.select_section(Section::General, window, cx)
        })
    });
    view.read_with(cx, |view, _| assert!(view.cleanup.pending.is_none()));
}

#[gpui::test]
fn the_schedule_confirm_says_it_warns_even_with_notifications_off(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let by_hand = Cleanup {
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    let (io, _dir) = files(&by_hand);
    open(&view, &io, by_hand, cx);
    click("cleanup-not-confirmed-confirm", cx);
    assert!(cx.debug_bounds("cleanup-confirm-warning").is_some());
}

#[gpui::test]
fn the_after_scan_confirm_has_no_desktop_warning(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    // The person looks at the drawer: nobody needs warning.
    click("cleanup-after-scan-toggle", cx);
    assert!(cx.debug_bounds("cleanup-confirm").is_some());
    assert!(cx.debug_bounds("cleanup-confirm-warning").is_none());
}
