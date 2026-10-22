use crate::settings_window::{inputs::DropdownField, pages::cursor_choice};

#[test]
fn each_pick_saves_a_percent_under_the_terminal_key() {
    let saved = |index| {
        let (key, value) = cursor_choice(DropdownField::TerminalCursorWidth, index).unwrap();
        (key, value.as_integer())
    };
    assert_eq!(saved(0), ("input.terminal_cursor_width", Some(100)));
    assert_eq!(saved(2), ("input.terminal_cursor_width", Some(50)));
    assert_eq!(saved(5), ("input.terminal_cursor_width", Some(15)));
    assert!(cursor_choice(DropdownField::TerminalCursorWidth, 6).is_none());
}

#[test]
fn every_choice_is_a_width_the_config_accepts() {
    for (value, _) in crate::settings_window::pages::TERMINAL_CURSOR_WIDTHS {
        let percent: u8 = value.parse().unwrap();
        assert!(
            (crate::caret::MIN_TERMINAL_WIDTH..=100).contains(&percent),
            "{value}"
        );
    }
}
