//! The text cursor of OFA's own input fields (search, rename, Settings): its
//! shape, color and thickness. The values come from `[input]` and are kept in
//! atomics set when the config loads, so a field reads them as it paints
//! without a theme or config being passed to every widget. Terminal cursors
//! are not covered: the terminal program chooses their shape.
use crate::config::Theme;
use serde::Deserialize;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

mod paint;
#[cfg(test)]
mod tests;

pub(crate) use paint::paint;

/// The thickest cursor, in logical pixels.
pub const MAX_WIDTH: u8 = 4;

/// The narrowest terminal block cursor, in percent of a character cell.
pub const MIN_TERMINAL_WIDTH: u8 = 10;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error(
        "cursor color {0:?} is not theme, foreground, red, green, yellow, blue, magenta, cyan or #rrggbb"
    )]
    Color(String),
    #[error("terminal cursor width {0} is outside 10 to 100 percent")]
    TerminalWidth(u8),
    #[error("cursor width {0} is outside 1 to 4")]
    Width(u8),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// A thin line before the character.
    #[default]
    Bar,
    /// A box over the character.
    Block,
    /// A line under the character.
    Underline,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Block => "block",
            Self::Underline => "underline",
        }
    }
}

/// The ANSI names a cursor color can take, in palette order from slot 1.
const ANSI: [&str; 6] = ["red", "green", "yellow", "blue", "magenta", "cyan"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    /// The theme's cursor color.
    #[default]
    Theme,
    Foreground,
    /// A palette color, 1 (red) to 6 (cyan).
    Ansi(u8),
    Rgb(u32),
}

impl Color {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let text = text.trim();
        match text.to_ascii_lowercase().as_str() {
            "theme" => return Ok(Self::Theme),
            "foreground" => return Ok(Self::Foreground),
            name => {
                if let Some(index) = ANSI.iter().position(|ansi| *ansi == name) {
                    return Ok(Self::Ansi(index as u8 + 1));
                }
            }
        }
        let hex = text.strip_prefix('#').filter(|hex| hex.len() == 6);
        hex.and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Self::Rgb)
            .ok_or_else(|| Error::Color(text.to_owned()))
    }

    /// The spelling the config file uses.
    pub fn name(self) -> String {
        match self {
            Self::Theme => "theme".into(),
            Self::Foreground => "foreground".into(),
            Self::Ansi(slot) => ANSI[usize::from(slot).saturating_sub(1).min(5)].into(),
            Self::Rgb(rgb) => format!("#{rgb:06x}"),
        }
    }

    pub fn resolve(self, theme: &Theme) -> u32 {
        match self {
            Self::Theme => theme.cursor,
            Self::Foreground => theme.foreground,
            Self::Ansi(slot) => theme.ink(theme.palette[usize::from(slot).clamp(1, 6)]),
            Self::Rgb(rgb) => rgb,
        }
    }
}

impl TryFrom<String> for Color {
    type Error = Error;

    fn try_from(text: String) -> Result<Self, Error> {
        Self::parse(&text)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// The cursor as a field paints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    pub shape: Shape,
    pub color: Color,
    pub width: u8,
}

/// Where a cursor goes: left, top, width and height in logical pixels.
pub type Rect = (f32, f32, f32, f32);

impl Caret {
    /// The cursor's box for a character at `x` on a line `top` to `top +
    /// height`, `glyph` wide. At the end of the text there is no character, so
    /// the caller passes the width of a typical one.
    pub fn rect(&self, x: f32, top: f32, height: f32, glyph: f32) -> Rect {
        let thickness = f32::from(self.width.clamp(1, MAX_WIDTH));
        match self.shape {
            Shape::Bar => (x, top, thickness, height),
            Shape::Block => (x, top, glyph.max(thickness), height),
            Shape::Underline => (x, top + height - thickness, glyph.max(thickness), thickness),
        }
    }

    /// Opacity of the fill: a block covers the character, so it lets it show.
    pub fn alpha(&self) -> f32 {
        match self.shape {
            Shape::Block => 0.55,
            Shape::Bar | Shape::Underline => 1.0,
        }
    }
}

static SHAPE: AtomicU8 = AtomicU8::new(0);
static COLOR_KIND: AtomicU8 = AtomicU8::new(0);
static COLOR_VALUE: AtomicU32 = AtomicU32::new(0);
static WIDTH: AtomicU8 = AtomicU8::new(1);
static TERMINAL_WIDTH: AtomicU8 = AtomicU8::new(100);

const KINDS: [u8; 4] = [0, 1, 2, 3];

/// Records the configured cursor for the fields painted after this call.
pub fn set(caret: Caret) {
    SHAPE.store(caret.shape as u8, Ordering::Relaxed);
    let (kind, value) = match caret.color {
        Color::Theme => (KINDS[0], 0),
        Color::Foreground => (KINDS[1], 0),
        Color::Ansi(slot) => (KINDS[2], u32::from(slot)),
        Color::Rgb(rgb) => (KINDS[3], rgb),
    };
    COLOR_KIND.store(kind, Ordering::Relaxed);
    COLOR_VALUE.store(value, Ordering::Relaxed);
    WIDTH.store(caret.width, Ordering::Relaxed);
}

/// Records how much of its cell the terminal's block cursor covers, in percent.
pub fn set_terminal_width(percent: u8) {
    TERMINAL_WIDTH.store(clamp_terminal_width(percent), Ordering::Relaxed);
}

fn clamp_terminal_width(percent: u8) -> u8 {
    percent.clamp(MIN_TERMINAL_WIDTH, 100)
}

/// The share of a character cell the terminal's block cursor covers, 10 to 100.
pub fn terminal_width() -> u8 {
    TERMINAL_WIDTH.load(Ordering::Relaxed)
}

pub fn current() -> Caret {
    let value = COLOR_VALUE.load(Ordering::Relaxed);
    Caret {
        shape: match SHAPE.load(Ordering::Relaxed) {
            1 => Shape::Block,
            2 => Shape::Underline,
            _ => Shape::Bar,
        },
        color: match COLOR_KIND.load(Ordering::Relaxed) {
            1 => Color::Foreground,
            2 => Color::Ansi(value as u8),
            3 => Color::Rgb(value),
            _ => Color::Theme,
        },
        width: WIDTH.load(Ordering::Relaxed),
    }
}
