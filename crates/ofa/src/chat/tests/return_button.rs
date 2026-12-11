use super::*;

#[gpui::test]
fn the_chat_button_leaves_the_terminals_top_corner_free(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.show_chat_terminal(window, cx)));
    tick(&view, cx);
    let button = cx.debug_bounds("chat-return").unwrap();
    let body = cx.debug_bounds("window-body").unwrap();
    assert!(
        button.top() > body.center().y,
        "the pane's close button keeps the top corner: {button:?} in {body:?}"
    );
    assert!(button.bottom() <= body.bottom());
}
