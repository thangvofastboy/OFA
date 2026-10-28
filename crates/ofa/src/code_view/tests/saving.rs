//! Auto save: a file is written once typing in it pauses.
use super::editing::open;
use super::*;
use std::time::Duration;

#[gpui::test]
fn auto_save_writes_once_typing_pauses(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "x").unwrap();
    let (view, editor, cx) = open(&path, cx);
    cx.update(|_, cx| view.update(cx, |view, _| view.config.code.auto_save = true));
    draw(cx);
    cx.simulate_input("a");
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.simulate_input("b");
    cx.executor().advance_clock(Duration::from_millis(700));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x", "still typing");
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "abx");
    editor.read_with(cx, |editor, _| assert!(!editor.is_dirty()));
}

#[gpui::test]
fn without_auto_save_the_file_waits_for_a_save(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "x").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.simulate_input("a");
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
    editor.read_with(cx, |editor, _| assert!(editor.is_dirty()));
}
