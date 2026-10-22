#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn colors_parse_from_names_and_hex_and_print_back() {
    for text in ["theme", "foreground", "red", "cyan", "#5fd3c8", "#000000"] {
        assert_eq!(Color::parse(text).unwrap().name(), text);
    }
    assert_eq!(Color::parse(" Cyan ").unwrap(), Color::Ansi(6));
    assert_eq!(Color::parse("#5FD3C8").unwrap(), Color::Rgb(0x5fd3c8));
}

#[test]
fn a_color_that_is_not_one_of_those_is_refused() {
    for text in ["", "teal", "#fff", "#12345g", "5fd3c8", "#5fd3c8ff"] {
        assert_eq!(
            Color::parse(text),
            Err(Error::Color(text.trim().to_owned()))
        );
    }
}

#[test]
fn each_shape_sits_where_its_name_says() {
    let caret = |shape| Caret {
        shape,
        color: Color::Theme,
        width: 2,
    };
    assert_eq!(caret(Shape::Bar).rect(10., 4., 20., 9.), (10., 4., 2., 20.));
    assert_eq!(
        caret(Shape::Block).rect(10., 4., 20., 9.),
        (10., 4., 9., 20.)
    );
    assert_eq!(
        caret(Shape::Underline).rect(10., 4., 20., 9.),
        (10., 22., 9., 2.)
    );
}

#[test]
fn a_block_never_shrinks_below_its_thickness_and_lets_the_text_show() {
    let block = Caret {
        shape: Shape::Block,
        color: Color::Theme,
        width: 4,
    };
    assert_eq!(block.rect(0., 0., 10., 1.).2, 4.);
    assert!(block.alpha() < 1.0);
    let bar = Caret {
        shape: Shape::Bar,
        ..block
    };
    assert_eq!(bar.alpha(), 1.0);
}

#[test]
fn thickness_is_clamped_to_the_allowed_range() {
    let wild = Caret {
        shape: Shape::Bar,
        color: Color::Theme,
        width: 200,
    };
    assert_eq!(wild.rect(0., 0., 10., 5.).2, f32::from(MAX_WIDTH));
    let zero = Caret { width: 0, ..wild };
    assert_eq!(zero.rect(0., 0., 10., 5.).2, 1.);
}

#[test]
fn the_stored_cursor_reads_back_exactly() {
    let wanted = Caret {
        shape: Shape::Underline,
        color: Color::Rgb(0x112233),
        width: 3,
    };
    set(wanted);
    assert_eq!(current(), wanted);
    let ansi = Caret {
        shape: Shape::Block,
        color: Color::Ansi(4),
        width: 1,
    };
    set(ansi);
    assert_eq!(current(), ansi);
    set(Caret {
        shape: Shape::Bar,
        color: Color::Theme,
        width: 1,
    });
}

#[test]
fn the_terminal_block_width_is_kept_between_ten_and_a_hundred_percent() {
    // Only the clamp: the stored value is process-wide, and the painter's
    // tests read it while they run beside this one.
    assert_eq!(clamp_terminal_width(35), 35);
    assert_eq!(clamp_terminal_width(0), MIN_TERMINAL_WIDTH);
    assert_eq!(clamp_terminal_width(250), 100);
}
