use crate::settings_window::{inputs::DropdownField, pages::cursor_choice};

#[test]
fn each_pick_saves_the_matching_input_key() {
    let (key, value) = cursor_choice(DropdownField::CursorShape, 1).unwrap();
    assert_eq!((key, value.as_str()), ("input.cursor_shape", Some("block")));
    let (key, value) = cursor_choice(DropdownField::CursorColor, 7).unwrap();
    assert_eq!((key, value.as_str()), ("input.cursor_color", Some("cyan")));
    let (key, value) = cursor_choice(DropdownField::CursorWidth, 2).unwrap();
    assert_eq!((key, value.as_integer()), ("input.cursor_width", Some(3)));
}

#[test]
fn a_pick_past_the_list_and_other_dropdowns_save_nothing() {
    assert!(cursor_choice(DropdownField::CursorShape, 9).is_none());
    assert!(cursor_choice(DropdownField::Layout, 0).is_none());
}
