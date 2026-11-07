//! Code, from a code tab or the file tree, goes to the helper whole under
//! its file's name, through the same card and agreement as terminal text.
use super::*;
use crate::{assist::Task, window::explain::Subject};

#[test]
fn code_is_sent_whole_under_its_file_name() {
    let code = Subject::Code("query.sql".into());
    assert_eq!(code.task(), Task::Code);
    assert_eq!(code.input("SELECT 1"), "File: query.sql\nSELECT 1");
    assert_eq!(Subject::Terminal.task(), Task::Explain);
}

#[gpui::test]
fn asking_about_code_opens_the_same_card_and_asks_first(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.ask_assistant(
            Subject::Code("main.rs".into()),
            "fn main() {}".into(),
            false,
            cx,
        );
        assert_eq!(view.explain.card, Some(Card::Ask("fn main() {}".into())));
        view.confirm_explain(cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        let Some(Card::Failed(message)) = &view.explain.card else {
            panic!("expected a refusal, got {:?}", view.explain.card);
        };
        assert!(message.contains("assistant is off"), "{message}");
    });
}

#[gpui::test]
fn empty_code_warns_and_opens_no_card(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.ask_assistant(Subject::Code("empty.rs".into()), " \n".into(), false, cx);
        assert!(view.explain.card.is_none());
        assert!(view.flash.is_some());
    });
}

#[gpui::test]
fn text_the_user_has_not_seen_asks_even_after_an_earlier_send(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.explain.consented = Some(crate::company::active(cx).slug.clone());
        view.ask_assistant(Subject::Code("a.rs".into()), "fn a() {}".into(), true, cx);
        assert_eq!(view.explain.card, Some(Card::Ask("fn a() {}".into())));
    });
}
