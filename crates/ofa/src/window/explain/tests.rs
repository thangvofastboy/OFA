// Explicit imports: a glob import of gpui would bring its `test` macro into
// scope and shadow the built-in `#[test]`.
use super::{Card, FrameData, screen_text};
use crate::sidebar::layout_tests::{fixture_window, full_draw};
use gpui::{TestAppContext, px, size};
use herdr_client::protocol::CellData;

fn cell(symbol: &str, skip: bool) -> CellData {
    CellData {
        symbol: symbol.to_owned(),
        fg: 0,
        bg: 0,
        modifier: 0,
        skip,
        hyperlink: None,
    }
}

fn frame(cells: Vec<CellData>, width: u16, height: u16) -> FrameData {
    FrameData {
        cells,
        width,
        height,
        cursor: None,
        hyperlinks: Vec::new(),
        graphics: Vec::new(),
    }
}

#[test]
fn screen_text_keeps_rows_and_drops_trailing_blanks_and_continuations() {
    let cells = vec![
        cell("h", false),
        cell("i", false),
        cell("", false),
        cell("漢", false),
        cell("", true),
        cell("x", false),
        cell("", false),
        cell("", false),
        cell("", false),
    ];
    assert_eq!(screen_text(&frame(cells, 3, 3)), "hi\n漢x");
    assert_eq!(screen_text(&frame(vec![cell("", false); 4], 2, 2)), "");
}

#[gpui::test]
fn without_terminal_text_a_flash_warns_and_no_card_opens(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| view.explain_terminal(cx));
    view.read_with(cx, |view, _| {
        assert!(view.explain.card.is_none());
        assert!(view.flash.is_some());
    });
}

#[gpui::test]
fn the_card_asks_first_and_the_answer_is_the_helpers_own_refusal_when_it_is_off(
    cx: &mut TestAppContext,
) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.explain.card = Some(Card::Ask("npm ERR! boom".into()));
        assert!(view.explain.consented.is_none());
        view.confirm_explain(cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(view.explain.consented.is_some());
        let Some(Card::Failed(message)) = &view.explain.card else {
            panic!("expected a refusal, got {:?}", view.explain.card);
        };
        assert!(message.contains("assistant is off"), "{message}");
    });
}

#[gpui::test]
fn an_answer_for_a_closed_card_is_never_shown_in_a_later_one(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.start_explain("old question".into(), cx);
        // The user closes the card and asks again before the first answer lands.
        view.close_explain(cx);
        view.explain.card = Some(Card::Busy(u64::MAX));
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.explain.card, Some(Card::Busy(u64::MAX)));
    });
}

#[gpui::test]
fn the_card_is_drawn_with_its_buttons(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(900.), px(600.)));
    view.update(cx, |view, cx| {
        view.explain.card = Some(Card::Ask("text".into()));
        cx.notify();
    });
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    for id in [
        "terminal-explain",
        "terminal-explain-send",
        "terminal-explain-close",
    ] {
        assert!(cx.debug_bounds(id).is_some(), "{id}");
    }
}

mod code;
