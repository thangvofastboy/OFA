use super::*;

#[test]
fn pinned_lessons_sort_first_and_survive_eviction() {
    let mut lessons = Lessons::default();
    lessons.add("pinned and unsure", Kind::Preference).unwrap();
    for n in 0..MAX_LESSONS {
        let text = format!("confident {n}");
        lessons.add(&text, Kind::Fact).unwrap();
        lessons.add(&text, Kind::Fact).unwrap();
    }
    assert_eq!(
        lessons.number_of("pinned and unsure"),
        None,
        "unpinned, it went"
    );
    let mut lessons = Lessons::default();
    lessons.add("pinned and unsure", Kind::Preference).unwrap();
    lessons.set_pinned(1, true).unwrap();
    for n in 0..MAX_LESSONS + 10 {
        let text = format!("confident {n}");
        lessons.add(&text, Kind::Fact).unwrap();
        lessons.add(&text, Kind::Fact).unwrap();
    }
    assert_eq!(lessons.items().len(), MAX_LESSONS);
    assert_eq!(lessons.items()[0].text, "pinned and unsure");
    assert!(lessons.items()[0].pinned);
    assert_eq!(lessons.to_send()[0], "pinned and unsure");
}

#[test]
fn unpinning_sorts_a_lesson_back_by_confidence() {
    let mut lessons = Lessons::default();
    lessons.add("sure", Kind::Fact).unwrap();
    lessons.add("sure", Kind::Fact).unwrap();
    lessons.add("unsure", Kind::Fact).unwrap();
    lessons.set_pinned(2, true).unwrap();
    assert_eq!(lessons.items()[0].text, "unsure");
    lessons.set_pinned(1, false).unwrap();
    assert_eq!(lessons.items()[0].text, "sure");
    assert!(matches!(
        lessons.set_pinned(0, true),
        Err(Error::NoLesson(0))
    ));
}

#[test]
fn a_full_list_of_pins_refuses_a_new_lesson() {
    let mut lessons = Lessons::default();
    for n in 0..MAX_LESSONS {
        lessons.add(&format!("lesson {n}"), Kind::Fact).unwrap();
    }
    for number in 1..=MAX_LESSONS {
        lessons.set_pinned(number, true).unwrap();
    }
    assert!(matches!(
        lessons.add("one more", Kind::Fact),
        Err(Error::Full)
    ));
    // Recording one already there raises its confidence instead.
    assert_eq!(lessons.add("lesson 3", Kind::Fact).unwrap().confidence, 60);
}

#[test]
fn a_change_finds_its_lesson_by_text_after_the_list_moved() {
    let mut file = Lessons::default();
    file.add("second", Kind::Fact).unwrap();
    let opened = file.clone();
    // An agent records a more confident lesson between the read and the save.
    file.add("agent's", Kind::Gotcha).unwrap();
    file.add("agent's", Kind::Gotcha).unwrap();
    let was = opened.items()[0].text.clone();
    Change::Pin {
        pinned: true,
        text: was,
    }
    .apply(&mut file)
    .unwrap();
    assert_eq!(file.items()[0].text, "second");
    assert!(file.items()[0].pinned);
    assert_eq!(file.items()[1].text, "agent's");
    assert!(matches!(
        Change::Forget("never recorded".into()).apply(&mut file),
        Err(Error::Gone)
    ));
}
