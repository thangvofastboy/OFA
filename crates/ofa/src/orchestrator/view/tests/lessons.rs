use super::*;
use crate::lessons::{Kind, Lessons};
use crate::orchestrator::view::lessons::{Delta, mutate_with};
use std::cell::RefCell;

#[test]
fn lessons_tab_is_always_shown_and_labeled() {
    let rb = crate::config::RightBar::default();
    assert!(Tab::Lessons.shown(&rb));
    assert!(Tab::ALL.contains(&Tab::Lessons));
}

#[test]
fn background_mutate_with_re_reads_disk_before_applying_delta_so_cli_add_survives() {
    // Initial state when the panel loaded.
    let mut initial = Lessons::default();
    initial.add_with_kind("panel entry", Kind::Fact).unwrap();

    // Simulate a CLI `ofa lessons add` writing to disk before the panel saves.
    let disk = RefCell::new(initial);
    {
        let mut on_disk = disk.borrow_mut();
        on_disk
            .add_with_kind("concurrent cli entry", Kind::Gotcha)
            .unwrap();
    }

    let updated = mutate_with(
        || disk.borrow().clone(),
        |next| {
            *disk.borrow_mut() = next.clone();
            Ok(())
        },
        Delta::SetPin {
            original: "panel entry".into(),
            pinned: true,
        },
    )
    .unwrap();

    assert_eq!(updated.items().len(), 2);
    assert!(updated.items()[0].pinned);
    assert_eq!(updated.items()[0].text, "panel entry");
    assert_eq!(updated.items()[1].text, "concurrent cli entry");
    assert_eq!(updated.items()[1].kind, Kind::Gotcha);
}
