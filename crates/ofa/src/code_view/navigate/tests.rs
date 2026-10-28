use super::*;

fn place(path: &str, line: u32) -> EditorTarget {
    EditorTarget {
        path: PathBuf::from(path),
        line: Some(line),
    }
}

#[test]
fn back_and_forward_step_through_the_places_left() {
    let mut history = History::default();
    history.left(place("/a.rs", 1));
    history.left(place("/b.rs", 5));
    assert_eq!(
        history.step(true, Some(place("/c.rs", 9))),
        Some(place("/b.rs", 5))
    );
    assert_eq!(
        history.step(true, Some(place("/b.rs", 5))),
        Some(place("/a.rs", 1))
    );
    assert_eq!(history.step(true, None), None);
    assert_eq!(
        history.step(false, Some(place("/a.rs", 1))),
        Some(place("/b.rs", 5))
    );
    // A new jump forgets the way forward.
    history.left(place("/b.rs", 5));
    assert_eq!(history.step(false, None), None);
}

#[test]
fn recent_files_are_newest_first_without_repeats() {
    let mut history = History::default();
    for path in ["/a", "/b", "/a", "/c"] {
        history.opened(PathBuf::from(path));
    }
    let recent: Vec<&str> = history
        .recent()
        .map(|path| path.to_str().unwrap_or(""))
        .collect();
    assert_eq!(recent, ["/c", "/a", "/b"]);
}
