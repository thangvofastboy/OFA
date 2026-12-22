//! A batch that fails as a whole still reports a sweep that measurably
//! freed space: the helper keeps one exit status for every op.
use super::super::super::{Error, Stayed, batch::finish_batch};
use super::*;

fn failed() -> Stayed {
    Stayed::Failed(Error::Failed {
        details: "find: cannot delete".into(),
        program: "pkexec",
    })
}

/// A crash report folder with three files and the snapd cache, prepared.
fn prepared(root: &Path) -> Vec<PreparedSweep> {
    let now = SystemTime::now();
    file(root, "var/crash/a.crash", 1, now);
    file(root, "var/crash/b.crash", 2, now);
    file(root, "var/crash/c.crash", 4, now);
    fs::create_dir_all(root.join("var/lib/snapd/cache")).unwrap();
    let mut sweeps = Vec::new();
    let mut outcome = Outcome::default();
    prepare_sweeps(
        root,
        uid(),
        vec![sweep_item(Part::CrashReports), sweep_item(Part::SnapdCache)],
        &mut sweeps,
        &mut outcome,
    );
    assert!(outcome.skipped.is_empty());
    sweeps
}

#[test]
fn a_failed_batch_reports_what_a_sweep_measurably_freed() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let sweeps = prepared(root);
    // `find` deleted two files, then failed on the third.
    fs::remove_file(root.join("var/crash/a.crash")).unwrap();
    fs::remove_file(root.join("var/crash/b.crash")).unwrap();
    let batch = Batch {
        sweeps,
        ..Batch::default()
    };
    let mut outcome = Outcome::default();
    finish_batch(root, batch, Err(failed()), &mut outcome);
    assert_eq!(outcome.done.len(), 1);
    assert_eq!(outcome.freed.bytes, 3);
    // Only root reads snapd's cache: nothing shows it went, so it failed.
    assert_eq!(outcome.skipped.len(), 1);
    assert!(matches!(
        outcome.skipped[0].item.target(),
        Target::System(Entry::Sweep {
            part: Part::SnapdCache,
            ..
        })
    ));
    assert!(matches!(outcome.skipped[0].reason, Reason::Failed(_)));
}

#[test]
fn a_failed_batch_with_nothing_gone_or_an_early_halt_keeps_the_error() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let batch = Batch {
        sweeps: prepared(root),
        ..Batch::default()
    };
    let mut outcome = Outcome::default();
    finish_batch(root, batch, Err(failed()), &mut outcome);
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.skipped.len(), 2);
    // Cancelled before it ran: whatever is gone went some other way.
    let batch = Batch {
        sweeps: prepared(root),
        ..Batch::default()
    };
    fs::remove_file(root.join("var/crash/a.crash")).unwrap();
    let mut outcome = Outcome::default();
    finish_batch(root, batch, Err(Stayed::Cancelled), &mut outcome);
    assert!(outcome.done.is_empty());
    assert!(
        outcome
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, Reason::Cancelled))
    );
}
