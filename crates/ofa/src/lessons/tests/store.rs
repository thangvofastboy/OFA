use super::*;

#[test]
fn a_repeated_lesson_gains_confidence_up_to_a_ceiling() {
    let mut lessons = Lessons::default();
    assert_eq!(
        lessons
            .add("run  cargo fmt first", Kind::Fact)
            .unwrap()
            .confidence,
        50
    );
    assert_eq!(
        lessons
            .add("Run cargo fmt first", Kind::Fact)
            .unwrap()
            .confidence,
        60
    );
    for _ in 0..10 {
        lessons.add("run cargo fmt first", Kind::Fact).unwrap();
    }
    assert_eq!(lessons.items().len(), 1);
    assert_eq!(lessons.items()[0].confidence, 90);
    assert_eq!(lessons.items()[0].text, "run cargo fmt first");
}

#[test]
fn text_must_be_one_short_line() {
    let mut lessons = Lessons::default();
    assert!(matches!(
        lessons.add("  \n ", Kind::Fact),
        Err(Error::BadText)
    ));
    assert!(matches!(
        lessons.add(&"x".repeat(241), Kind::Fact),
        Err(Error::BadText)
    ));
    assert_eq!(lessons.add("a\nb", Kind::Fact).unwrap().text, "a b");
}

#[test]
fn the_least_confident_lesson_goes_when_full() {
    let mut lessons = Lessons::default();
    lessons.add("keeper", Kind::Fact).unwrap();
    lessons.add("keeper", Kind::Fact).unwrap();
    for n in 0..60 {
        lessons.add(&format!("lesson {n}"), Kind::Fact).unwrap();
    }
    assert_eq!(lessons.items().len(), MAX_LESSONS);
    assert_eq!(lessons.items()[0].text, "keeper");
}

#[test]
fn forgetting_counts_from_one_and_refuses_what_is_not_there() {
    let mut lessons = Lessons::default();
    lessons.add("first", Kind::Fact).unwrap();
    lessons.add("first", Kind::Fact).unwrap();
    lessons.add("second", Kind::Fact).unwrap();
    assert!(matches!(lessons.forget(0), Err(Error::NoLesson(0))));
    assert!(matches!(lessons.forget(3), Err(Error::NoLesson(3))));
    assert_eq!(lessons.forget(1).unwrap().text, "first");
    assert_eq!(lessons.items()[0].text, "second");
    lessons.clear();
    assert!(lessons.items().is_empty());
}

#[test]
fn a_dispatch_carries_few_short_lessons() {
    let mut lessons = Lessons::default();
    for n in 0..20 {
        lessons.add(&format!("lesson {n}"), Kind::Fact).unwrap();
    }
    assert_eq!(lessons.to_send().len(), SENT);
    let mut long = Lessons::default();
    for n in 0..8 {
        long.add(&format!("{n}{}", "y".repeat(230)), Kind::Fact)
            .unwrap();
    }
    let sent = long.to_send();
    assert!(sent.iter().map(|text| text.chars().count()).sum::<usize>() <= SENT_CHARS);
    assert!(sent.len() < 8);
}
