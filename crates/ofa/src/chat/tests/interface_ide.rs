//! The IDE interface: app chrome, Claude Code panes keep their terminal until
//! the Chat button over it is pressed.
use super::*;

#[gpui::test]
fn an_ide_window_shows_the_terminal_until_chat_is_pressed(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::Ide, "idle");
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_none());
    assert!(cx.debug_bounds("chat-return").is_some());
    let key = view.read_with(cx, |view, _| view.chat_left().unwrap());
    cx.update(|_, cx| view.update(cx, |view, _| view.chats.wants_chat.insert(key, true)));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_some());
    // The chat's own button takes it back to the terminal.
    cx.update(|window, cx| view.update(cx, |view, cx| view.show_chat_terminal(window, cx)));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_none());
    view.read_with(cx, |view, _| assert!(view.chat_left().is_some()));
}

#[gpui::test]
fn switching_between_chat_and_ide_keeps_a_pane_switched_by_hand(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::Ide, "idle");
    tick(&view, cx);
    let key = view.read_with(cx, |view, _| view.chat_left().unwrap());
    cx.update(|_, cx| view.update(cx, |view, _| view.chats.wants_chat.insert(key, true)));
    cx.update(|_, cx| view.update(cx, |view, _| view.config.interface = Interface::App));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_some());
    cx.update(|_, cx| view.update(cx, |view, _| view.config.interface = Interface::Ide));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_some());
}
