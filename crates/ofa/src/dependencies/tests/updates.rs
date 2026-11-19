//! Plugin updates go on past one plugin's failure, but stop when nothing
//! else can succeed, so the dialog is never busy for long without cause.

use super::*;
use std::io;

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(3600)
}

#[test]
fn one_plugin_failing_does_not_stop_the_others() {
    let mut ran = Vec::new();
    let result = update_each(
        &ids(&["a@m", "b@m", "c@m"]),
        later(),
        |_, _, _| {},
        |id| {
            ran.push(id.to_owned());
            if id == "b@m" {
                return Err(Error::Failed {
                    command: "claude plugin update",
                    detail: "nope".into(),
                });
            }
            Ok(())
        },
    );
    assert_eq!(ran, ["a@m", "b@m", "c@m"]);
    let Err(Error::Plugins {
        updated,
        total,
        failed,
    }) = result
    else {
        panic!("{result:?}");
    };
    assert_eq!((updated, total), (2, 3));
    assert!(failed.starts_with("b@m"), "{failed}");
}

#[test]
fn two_timeouts_in_a_row_skip_the_rest() {
    let mut ran = 0;
    let result = update_each(
        &ids(&["a@m", "b@m", "c@m", "d@m"]),
        later(),
        |_, _, _| {},
        |_| {
            ran += 1;
            Err(Error::TimedOut {
                command: "claude plugin update",
            })
        },
    );
    assert_eq!(ran, 2);
    let Err(Error::Plugins { failed, .. }) = result else {
        panic!("{result:?}");
    };
    assert!(failed.ends_with("2 more, skipped"), "{failed}");
}

#[test]
fn a_missing_program_stops_at_once() {
    let mut ran = 0;
    let result = update_each(
        &ids(&["a@m", "b@m"]),
        later(),
        |_, _, _| {},
        |_| {
            ran += 1;
            Err(Error::Spawn {
                command: "claude plugin update",
                source: io::ErrorKind::NotFound.into(),
            })
        },
    );
    assert_eq!(ran, 1);
    assert!(matches!(result, Err(Error::Spawn { .. })));
}

#[test]
fn a_round_out_of_time_updates_nothing_more_and_synced_plugins_are_left_alone() {
    let mut ran = 0;
    let result = update_each(
        &ids(&["a@m", "b@synced"]),
        Instant::now(),
        |_, _, _| {},
        |_| {
            ran += 1;
            Ok(())
        },
    );
    assert_eq!(ran, 0);
    let Err(Error::Plugins { total, failed, .. }) = result else {
        panic!("{result:?}");
    };
    assert_eq!(total, 1, "a synced plugin is never counted");
    assert_eq!(failed, "1 more, skipped");
    assert!(
        update_each(
            &ids(&["x@synced"]),
            Instant::now(),
            |_, _, _| {},
            |_| Ok(())
        )
        .is_ok()
    );
}

#[test]
fn each_plugin_is_reported_before_it_runs() {
    let mut steps = Vec::new();
    let result = update_each(
        &ids(&["a@m", "b@m"]),
        later(),
        |done, total, id| steps.push((done, total, id.to_owned())),
        |_| Ok(()),
    );
    assert!(result.is_ok());
    assert_eq!(steps, [(0, 2, "a@m".to_owned()), (1, 2, "b@m".to_owned())]);
}

#[test]
fn an_install_whose_answer_cannot_come_is_given_up() {
    let now = Instant::now();
    let pending = Pending {
        request: "r1".into(),
        boot: "b1".into(),
        command: "brew install x".into(),
        since: now,
    };
    assert!(!pending.abandoned(Some("b1"), now));
    assert!(pending.abandoned(Some("b2"), now), "the daemon restarted");
    assert!(pending.abandoned(None, now), "not connected");
    assert!(pending.abandoned(Some("b1"), now + Duration::from_secs(31)));
}

#[test]
fn a_long_list_of_failures_is_cut_short() {
    let names: Vec<String> = (0..12).map(|n| format!("p{n}@m")).collect();
    let result = update_each(
        &names,
        later(),
        |_, _, _| {},
        |_| {
            Err(Error::Failed {
                command: "claude plugin update",
                detail: "offline".into(),
            })
        },
    );
    let Err(Error::Plugins { failed, .. }) = result else {
        panic!("{result:?}");
    };
    assert_eq!(failed.matches("offline").count(), MAX_LISTED);
    assert!(failed.ends_with("7 more failed"), "{failed}");
}

#[test]
fn both_steps_are_reported_when_both_fail() {
    let failed = || {
        Err(Error::TimedOut {
            command: "herdr plugin update",
        })
    };
    assert!(both(Ok(()), Ok(())).is_ok());
    assert!(matches!(
        both(failed(), Ok(())),
        Err(Error::TimedOut { .. })
    ));
    assert!(matches!(both(failed(), failed()), Err(Error::Both { .. })));
}

#[test]
fn the_busy_line_counts_plugins_and_slides_for_other_steps() {
    let (label, progress) = crate::dependencies_panel::busy_line(&Steps {
        current: "x@m".into(),
        done: 1,
        total: 4,
    });
    assert!(
        label.contains("2") && label.contains("4") && label.contains("x@m"),
        "{label}"
    );
    assert_eq!(progress, crate::progress::Progress::Working(0.25));
    let (_, progress) = crate::dependencies_panel::busy_line(&Steps::default());
    assert_eq!(progress, crate::progress::Progress::Busy);
}
