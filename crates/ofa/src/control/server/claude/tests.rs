#![allow(clippy::unwrap_used)]
use super::*;
use crate::sidebar::layout_tests::fixture_window;
use gpui::{Entity, TestAppContext, VisualTestContext};

fn window(local: bool, cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.local_daemon_peer = local;
        view
    })
}

fn code(response: &Response) -> Option<ErrorCode> {
    match response {
        Response::Error { code, .. } => Some(*code),
        _ => None,
    }
}

#[test]
fn the_pane_is_the_named_one_else_the_callers() {
    let caller = Caller {
        pane_id: Some("w1:p1".into()),
        ..Caller::default()
    };
    assert_eq!(pane_of(None, &caller).unwrap(), "w1:p1");
    assert_eq!(pane_of(Some("w2:p3".into()), &caller).unwrap(), "w2:p3");
    assert_eq!(
        code(&pane_of(None, &Caller::default()).unwrap_err()),
        Some(ErrorCode::InvalidRequest)
    );
}

#[test]
fn a_pane_id_that_is_not_plain_is_refused() {
    for bad in ["", "a b", "../x", "p\n1", &"x".repeat(MAX_PANE_ID + 1)] {
        assert_eq!(
            code(&pane_of(Some(bad.into()), &Caller::default()).unwrap_err()),
            Some(ErrorCode::InvalidRequest),
            "{bad:?}"
        );
    }
}

#[test]
fn read_errors_map_to_codes() {
    use read::Error;
    assert_eq!(Error::NoReply.code(), ErrorCode::NotFound);
    assert_eq!(
        Error::Session(crate::claude_session::Error::NotClaude).code(),
        ErrorCode::NotFound
    );
    assert_eq!(Error::NoCwd.code(), ErrorCode::Failed);
}

#[gpui::test]
fn an_ssh_style_window_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = window(false, cx);
    let refused = view.read_with(cx, |view, _| view.control_claude_daemon(None));
    assert_eq!(refused, Err(Refusal::NotLocal));
}

#[gpui::test]
fn a_caller_of_another_session_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = window(true, cx);
    let refused = view.read_with(cx, |view, _| {
        view.control_claude_daemon(Some("/tmp/another-session.sock"))
    });
    assert_eq!(refused, Err(Refusal::OtherSession));
}

#[gpui::test]
fn open_in_a_window_of_another_computer_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = window(false, cx);
    let response = cx.update(|window, cx| {
        view.update(cx, |view, cx| open(view, &Caller::default(), window, cx))
    });
    assert_eq!(code(&response), Some(ErrorCode::Failed));
}

#[test]
fn a_busy_clean_up_is_busy_not_unsupported() {
    assert_eq!(code(&refused(&Refusal::CleanupBusy)), Some(ErrorCode::Busy));
}
