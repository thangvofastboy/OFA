use super::{
    remove_flow::{start, state},
    *,
};
use crate::{
    cleanup::{Outcome, RunSpace, Snapshot},
    disks::Mount,
};
use std::path::PathBuf;

fn marker(name: &str) -> Snapshot {
    Snapshot::ready(vec![Mount {
        available: 1,
        file_system: "ext4".into(),
        mount_point: PathBuf::from(name),
        name: name.into(),
        total: 2,
    }])
}

fn first_mount(space: &Snapshot) -> Option<PathBuf> {
    Some(space.get()?.first()?.mount_point.clone())
}

#[gpui::test]
fn each_run_starts_from_the_scan_it_was_offered_by(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    static SECOND: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    view.update(cx, |view, _| {
        view.cleanup_drawer.as_mut().unwrap().scan_space = marker("/first");
    });
    start(&view, &REMOVAL, |_, _| Outcome::default(), cx);
    let before = state(&view, cx, |drawer| first_mount(&drawer.run_space.before));
    assert_eq!(before, Some(PathBuf::from("/first")));
    tick_until(cx, |cx| state(&view, cx, |drawer| drawer.summary.is_some()));

    // The rescan: this fixture is not local, so stand in for it.
    view.update(cx, |view, _| {
        view.cleanup_drawer.as_mut().unwrap().scan_space = marker("/second");
    });
    start(&view, &SECOND, |_, _| Outcome::default(), cx);
    let before = state(&view, cx, |drawer| first_mount(&drawer.run_space.before));
    assert_eq!(before, Some(PathBuf::from("/second")));
}

#[test]
fn a_pending_scan_space_gives_an_empty_before_never_a_pending_one() {
    let run = RunSpace::begin(&Snapshot::default());
    assert_eq!(run.before.get(), Some(Vec::new()));
}

#[test]
fn the_space_after_is_started_once() {
    let mut run = RunSpace::begin(&marker("/a"));
    assert!(run.finish().is_some());
    assert!(run.finish().is_none());
}
