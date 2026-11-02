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

#[test]
fn the_terminal_cursor_covers_its_whole_cell_unless_narrowed() -> anyhow::Result<()> {
    use crate::config::Input;
    // Read and checked without loading a config: loading records the width
    // process-wide, where other tests would see it.
    let narrowed: Input = toml::from_str("terminal_cursor_width = 40")?;
    assert_eq!(narrowed.terminal_cursor_width, 40);
    narrowed.validate()?;
    assert_eq!(Input::default().terminal_cursor_width, 100);
    for width in [0, 9, 101, 255] {
        let input = Input {
            terminal_cursor_width: width,
            ..Input::default()
        };
        assert!(input.validate().is_err(), "{width}");
    }
    Ok(())
}

#[test]
fn ctrl_scroll_zoom_defaults_on_and_saves_back() -> anyhow::Result<()> {
    use crate::config::preferences::Preference;
    assert!(Config::parse("")?.input.ctrl_scroll_zoom);
    assert!(Config::parse("[input]\nctrl_scroll_zoom = 1\n").is_err());
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.toml");
    Config::save_preference_path(Preference::CtrlScrollZoom(false), &path)?;
    assert!(
        !Config::parse(&fs::read_to_string(&path)?)?
            .input
            .ctrl_scroll_zoom
    );
    Ok(())
}

#[test]
fn zoom_per_tab_is_off_until_chosen_and_saves_back() -> anyhow::Result<()> {
    use crate::config::preferences::Preference;
    assert!(!Config::parse("")?.input.zoom_per_tab);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.toml");
    Config::save_preference_path(Preference::ZoomPerTab(true), &path)?;
    assert!(
        Config::parse(&fs::read_to_string(&path)?)?
            .input
            .zoom_per_tab
    );
    Ok(())
}
