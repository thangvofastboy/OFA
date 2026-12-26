//! The one writer: under the state lock no update is lost, another
//! version's file is never written over, and a broken file is moved aside.
use super::*;
use crate::housekeeping::state::{Found, beside, read_at, update_at};
use std::{fs, sync::Arc, thread};

#[test]
fn two_writers_never_lose_an_update() {
    let (_dir, path) = state_file();
    let path = Arc::new(path);
    let writers: Vec<_> = (0..2)
        .map(|writer| {
            let path = Arc::clone(&path);
            thread::spawn(move || {
                for n in 0..25 {
                    // Each writer its own scope, so the stamp cap is not hit.
                    update_at(&path, |state| {
                        let consent = if writer == 0 {
                            &mut state.consent.files.schedule
                        } else {
                            &mut state.consent.files.after_scan
                        };
                        consent.phones.insert(format!("{writer}-{n}"), at(n));
                    })
                    .unwrap();
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    let files = &read.state.consent.files;
    assert_eq!(files.schedule.phones.len(), 25);
    assert_eq!(files.after_scan.phones.len(), 25);
}

#[test]
fn another_version_s_file_is_never_written_over() {
    let (_dir, path) = state_file();
    let theirs = r#"{"version": 2, "consent": {"files": {"schedule": {"armed": true}}}}"#;
    fs::write(&path, theirs).unwrap();
    let refused = update_at(&path, |state| state.consent.files.schedule.armed = false);
    assert!(
        matches!(
            refused,
            Err(crate::Error::Housekeeping(Error::OtherVersion))
        ),
        "{refused:?}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
    assert!(!beside(&path, ".bad").exists());
}

#[test]
fn a_broken_file_is_moved_aside_before_a_fresh_one() {
    let (_dir, path) = state_file();
    fs::write(&path, "not json").unwrap();
    update_at(&path, |state| state.consent.files.after_scan.armed = true).unwrap();
    assert_eq!(
        fs::read_to_string(beside(&path, ".bad")).unwrap(),
        "not json"
    );
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert!(read.state.consent.files.after_scan.armed);
}

#[test]
fn the_lock_and_the_bad_copy_keep_the_whole_name() {
    let (_dir, path) = state_file();
    // `housekeeping.lock` is the run lock's, never the state lock's.
    assert!(beside(&path, ".lock").ends_with("housekeeping.json.lock"));
    assert!(beside(&path, ".bad").ends_with("housekeeping.json.bad"));
    update_at(&path, |_| ()).unwrap();
    assert!(beside(&path, ".lock").exists());
    assert!(!path.with_extension("lock").exists());
}

#[test]
fn a_file_that_cannot_be_read_now_is_never_written_over() {
    let (_dir, path) = state_file();
    fs::create_dir(&path).unwrap();
    let refused = update_at(&path, |state| state.consent.files.schedule.armed = true);
    assert!(matches!(refused, Err(crate::Error::Io(_))), "{refused:?}");
    assert!(path.is_dir(), "left where it was");
    assert!(!beside(&path, ".bad").exists());
}
