use super::*;
use core::prelude::v1::test;

#[gpui::test]
fn the_clear_shortcut_empties_the_field(cx: &mut gpui::TestAppContext) {
    let (input, cx) = cx.add_window_view(|_, cx| SearchInput::new(cx));
    cx.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.set_text_selected("a long query", cx);
            input.edit.select_to(4, false);
            window.focus(&input.focus, cx);
        });
        window.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-backspace"
    } else {
        "ctrl-shift-backspace"
    });
    input.read_with(cx, |input, _| assert_eq!(input.text(), ""));
}

#[test]
fn only_the_shifted_primary_backspace_clears() {
    let primary = if cfg!(target_os = "macos") {
        gpui::Modifiers {
            platform: true,
            shift: true,
            ..Default::default()
        }
    } else {
        gpui::Modifiers {
            control: true,
            shift: true,
            ..Default::default()
        }
    };
    assert!(actions::clears_input("backspace", primary));
    assert!(!actions::clears_input("delete", primary));
    let unshifted = gpui::Modifiers {
        shift: false,
        ..primary
    };
    assert!(!actions::clears_input("backspace", unshifted));
}
