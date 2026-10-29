//! The chat's box to write in, on its own in a window.
use super::super::composer::{Composer, Submit};
use gpui::{Entity, EntityInputHandler as _, Focusable as _, TestAppContext, VisualTestContext};
use std::{cell::Cell, rc::Rc};

fn composer(
    cx: &mut TestAppContext,
) -> (Entity<Composer>, Rc<Cell<usize>>, &mut VisualTestContext) {
    let sent = Rc::new(Cell::new(0));
    let (composer, cx) = cx.add_window_view(|_, cx| Composer::new(cx));
    let counter = sent.clone();
    cx.update(|window, cx| {
        cx.subscribe(&composer, move |_, _: &Submit, _| {
            counter.set(counter.get() + 1)
        })
        .detach();
        let focus = composer.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    });
    (composer, sent, cx)
}

fn text(composer: &Entity<Composer>, cx: &mut VisualTestContext) -> String {
    composer.read_with(cx, |composer, _| composer.text().to_owned())
}

#[gpui::test]
fn enter_sends_and_shift_enter_starts_a_new_line(cx: &mut TestAppContext) {
    let (composer, sent, cx) = composer(cx);
    cx.simulate_input("first line");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("second");
    assert_eq!(text(&composer, cx), "first line\nsecond");
    assert_eq!(sent.get(), 0);
    cx.simulate_keystrokes("enter");
    assert_eq!(sent.get(), 1);
    assert_eq!(
        text(&composer, cx),
        "first line\nsecond",
        "the owner clears it"
    );
    // Tab never reaches the text.
    cx.simulate_keystrokes("tab");
    assert_eq!(text(&composer, cx), "first line\nsecond");
}

#[gpui::test]
fn the_box_grows_with_its_lines_and_wraps_long_ones(cx: &mut TestAppContext) {
    let (_composer, _, cx) = composer(cx);
    cx.run_until_parked();
    let height = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.debug_bounds("chat-composer-text")
            .map(|bounds| bounds.size.height)
    };
    let one = height(cx).unwrap();
    cx.simulate_input("a");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("b");
    let two = height(cx).unwrap();
    assert!(two > one, "{two:?} > {one:?}");
    cx.simulate_input(&" word".repeat(400));
    let wrapped = height(cx).unwrap();
    assert!(wrapped > two, "a long line wraps instead of running off");
    // It stops growing and scrolls instead.
    cx.simulate_input(&"\nline".repeat(40));
    let capped = height(cx).unwrap();
    assert!(capped <= one * 8.5, "{capped:?}");
}

#[gpui::test]
fn the_input_method_composes_vietnamese_in_place(cx: &mut TestAppContext) {
    let (composer, _, cx) = composer(cx);
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            for step in ["c", "ch", "cha", "ch\u{e0}", "ch\u{e0}o"] {
                composer.replace_and_mark_text_in_range(None, step, None, window, cx);
            }
            composer.replace_text_in_range(None, "ch\u{e0}o", window, cx);
            assert!(composer.marked_text_range(window, cx).is_none());
        })
    });
    assert_eq!(text(&composer, cx), "ch\u{e0}o");
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(&composer, cx), "ch\u{e0}");
    let undo = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    cx.simulate_keystrokes(undo);
    assert_eq!(text(&composer, cx), "ch\u{e0}o");
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.clear(cx)));
    assert_eq!(text(&composer, cx), "");
}

#[gpui::test]
fn the_clear_shortcut_empties_the_box_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let (composer, sent, cx) = composer(cx);
    cx.simulate_input("first line");
    let (clear, undo) = if cfg!(target_os = "macos") {
        ("cmd-shift-backspace", "cmd-z")
    } else {
        ("ctrl-shift-backspace", "ctrl-z")
    };
    cx.simulate_keystrokes(clear);
    assert_eq!(text(&composer, cx), "");
    assert_eq!(sent.get(), 0);
    cx.simulate_keystrokes(undo);
    assert_eq!(text(&composer, cx), "first line");
}
