//! How a diff line is marked and coloured, in GitHub's colours rather than
//! the terminal palette's, so a change reads the same whatever the theme:
//! a soft wash over an added or removed line, a stronger one over its
//! numbers and its changed words, and a blue band for a hunk's header.
//! Each is a translucent tint, so it sits as well on a light panel as on a
//! dark one.
use crate::{config::Theme, review::diff::Kind};
use gpui::{Rgba, rgba};

/// GitHub's green for additions and red for deletions, and the blue of its
/// hunk headers.
const ADDED: u32 = 0x2ea043;
const REMOVED: u32 = 0xf85149;
const HUNK: u32 = 0x388bfd;

/// The line's wash, its numbers' and its changed words', as alphas.
const LINE_ALPHA: u32 = 0x26;
const GUTTER_ALPHA: u32 = 0x4d;
const WORD_ALPHA: u32 = 0x66;
const HUNK_ALPHA: u32 = 0x1a;

/// What one line of a diff looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub(super) sign: &'static str,
    /// The sign's own colour, when it has one.
    pub(super) sign_colour: Option<Rgba>,
    pub(super) line: Option<Rgba>,
    pub(super) gutter: Option<Rgba>,
    pub(super) words: Option<Rgba>,
    pub(super) text: u32,
}

fn tint(color: u32, alpha: u32) -> Rgba {
    rgba((color << 8) | alpha)
}

/// The look of a line of `kind`.
pub(super) fn look(theme: &Theme, kind: Kind) -> Look {
    let changed = |sign, color| Look {
        sign,
        sign_colour: Some(tint(color, 0xff)),
        line: Some(tint(color, LINE_ALPHA)),
        gutter: Some(tint(color, GUTTER_ALPHA)),
        words: Some(tint(color, WORD_ALPHA)),
        text: theme.foreground,
    };
    match kind {
        Kind::Added => changed("+", ADDED),
        Kind::Removed => changed("-", REMOVED),
        Kind::Context => Look {
            sign: " ",
            sign_colour: None,
            line: None,
            gutter: None,
            words: None,
            text: theme.foreground,
        },
        Kind::Hunk => Look {
            sign: "",
            sign_colour: None,
            line: Some(tint(HUNK, HUNK_ALPHA)),
            gutter: None,
            words: None,
            text: theme.muted,
        },
        Kind::Meta => Look {
            sign: "",
            sign_colour: None,
            line: None,
            gutter: None,
            words: None,
            text: theme.muted,
        },
    }
}
