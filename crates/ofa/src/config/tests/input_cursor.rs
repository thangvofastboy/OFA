use super::*;
use crate::caret::{Color, Shape};

#[test]
fn the_cursor_is_a_thin_bar_in_the_theme_color_unless_set() -> anyhow::Result<()> {
    let input = Config::parse("")?.input;
    assert_eq!(
        (input.cursor_shape, input.cursor_color, input.cursor_width),
        (Shape::Bar, Color::Theme, 1)
    );
    assert_eq!(Config::parse(DEFAULT_CONFIG)?.input, input);
    Ok(())
}

#[test]
fn shape_color_and_width_are_read_from_the_input_table() -> anyhow::Result<()> {
    let config = Config::parse(
        "[input]\ncursor_shape = \"block\"\ncursor_color = \"#5fd3c8\"\ncursor_width = 3\n",
    )?;
    assert_eq!(config.input.cursor_shape, Shape::Block);
    assert_eq!(config.input.cursor_color, Color::Rgb(0x5fd3c8));
    assert_eq!(config.input.cursor_width, 3);
    let named = Config::parse("[input]\ncursor_color = \"cyan\"\n")?;
    assert_eq!(named.input.cursor_color, Color::Ansi(6));
    Ok(())
}

#[test]
fn a_bad_shape_color_or_width_is_refused_not_ignored() {
    for text in [
        "[input]\ncursor_shape = \"star\"\n",
        "[input]\ncursor_color = \"teal\"\n",
        "[input]\ncursor_width = 0\n",
        "[input]\ncursor_width = 9\n",
        "[input]\nunknown = 1\n",
    ] {
        assert!(Config::parse(text).is_err(), "{text}");
    }
}

#[test]
fn a_width_error_names_the_range_in_its_variant() {
    assert!(matches!(
        Config::parse("[input]\ncursor_width = 9\n"),
        Err(Error::Caret(crate::caret::Error::Width(9)))
    ));
}
