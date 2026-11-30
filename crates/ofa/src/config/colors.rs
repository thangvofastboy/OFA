//! `[colors]`: a colour of the user's own for each part of the chrome, laid
//! over whichever theme is chosen. Each key takes `"#rrggbb"`; a key left out
//! keeps the theme's colour. `[colors.light]` and `[colors.dark]` take the
//! same keys and lie over those on light and dark themes, so a background
//! picked for one does not make the other unreadable. Settings › Appearance ›
//! Custom colors writes them, from swatches that suit each part.
use super::Theme;
use serde::{Deserialize, Deserializer};

pub(crate) mod file;

/// One colour as the file writes it, `"#rrggbb"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hex(pub u32);

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse(&text).map(Self).ok_or_else(|| {
            serde::de::Error::custom(format!("{text:?} is not a colour like \"#3b82f6\""))
        })
    }
}

/// `#rrggbb`, or `rrggbb`, as a packed colour.
pub(crate) fn parse(text: &str) -> Option<u32> {
    let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
    (hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

/// `color` as the file writes it.
pub(crate) fn format(color: u32) -> String {
    format!("#{color:06x}")
}

/// What a part of the chrome is, which decides the swatches offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A colour that marks: the accent, errors, warnings, the cursor.
    Ink,
    /// A ground the chrome is drawn on.
    Layer,
    /// Text.
    Text,
}

macro_rules! color_keys {
    ($($variant:ident => $field:ident, $label:literal, $description:literal, $kind:ident;)+) => {
        /// The parts of the chrome `[colors]` can set.
        #[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
        #[serde(default, deny_unknown_fields)]
        pub struct Colors {
            $(pub $field: Option<Hex>,)+
            /// Over the above on themes with a light background.
            pub light: Shade,
            /// Over the above on themes with a dark background.
            pub dark: Shade,
        }

        /// `[colors.light]` or `[colors.dark]`: the same parts, for one side.
        #[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
        #[serde(default, deny_unknown_fields)]
        pub struct Shade {
            $(pub $field: Option<Hex>,)+
        }

        /// One key of `[colors]`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum ColorKey {
            $($variant,)+
        }

        impl ColorKey {
            /// Every key, in the order Settings lists them.
            pub(crate) const ALL: &[Self] = &[$(Self::$variant,)+];

            pub(crate) const fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($field),)+
                }
            }

            /// The selector of the field the hex code is typed into.
            pub(crate) const fn hex_selector(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("theme-color-", stringify!($field), "-hex"),)+
                }
            }

            pub(crate) const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => crate::i18n::trk($label),)+
                }
            }

            pub(crate) const fn description(self) -> &'static str {
                match self {
                    $(Self::$variant => crate::i18n::trk($description),)+
                }
            }

            pub(crate) const fn kind(self) -> Kind {
                match self {
                    $(Self::$variant => Kind::$kind,)+
                }
            }

            /// The colour the user set for this part on every theme, if any.
            pub(crate) fn of(self, colors: &Colors) -> Option<u32> {
                match self {
                    $(Self::$variant => colors.$field.map(|hex| hex.0),)+
                }
            }

            /// The colour the user set for this part on one side, if any.
            pub(crate) fn of_shade(self, shade: &Shade) -> Option<u32> {
                match self {
                    $(Self::$variant => shade.$field.map(|hex| hex.0),)+
                }
            }
        }
    };
}

color_keys! {
    Accent => accent, "Accent", "What is chosen: the selected tab, switches that are on, the focused row.", Ink;
    Background => background, "Background", "The window's ground, behind terminals and pages.", Layer;
    Surface => surface, "Panels", "Bars, menus, cards and dialogs.", Layer;
    Active => active, "Raised", "Hovered and selected rows, borders and dividers.", Layer;
    Sidebar => sidebar, "Sidebar", "The sidebar's ground.", Layer;
    Foreground => foreground, "Text", "The chrome's main text.", Text;
    Muted => muted, "Secondary text", "Hints, paths, counts and other quieter text.", Text;
    Danger => danger, "Errors", "Failures, destructive buttons and what needs you.", Ink;
    Warning => warning, "Warnings", "Changes asked for, soft budget limits and busy processes.", Ink;
    Cursor => cursor, "Cursor", "The terminal's and the code editor's caret.", Ink;
}

/// Which of `[colors]`' tables a colour is set in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    /// `[colors]`, for every theme.
    #[default]
    All,
    /// `[colors.light]`.
    Light,
    /// `[colors.dark]`.
    Dark,
}

impl Scope {
    pub(crate) const ALL: [Self; 3] = [Self::All, Self::Light, Self::Dark];

    /// The subtable under `[colors]`, or none for `[colors]` itself.
    const fn table(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Light => Some("light"),
            Self::Dark => Some("dark"),
        }
    }
}

impl ColorKey {
    /// The colour set for this part in `scope`'s table, if any.
    pub(crate) fn chosen(self, colors: &Colors, scope: Scope) -> Option<u32> {
        match scope {
            Scope::All => self.of(colors),
            Scope::Light => self.of_shade(&colors.light),
            Scope::Dark => self.of_shade(&colors.dark),
        }
    }
}

/// Whether `theme` reads as light, judged by its own background.
pub(crate) fn light(theme: &Theme) -> bool {
    crate::contrast::luminance(theme.background) > 0.4
}

impl Colors {
    /// The `[colors]` table the file writes for these colours, with its
    /// light and dark subtables when they set anything.
    pub(super) fn table(&self) -> toml_edit::Table {
        let mut table = toml_edit::Table::new();
        for scope in Scope::ALL {
            let mut part = toml_edit::Table::new();
            for &key in ColorKey::ALL {
                if let Some(color) = key.chosen(self, scope) {
                    part.insert(key.key(), toml_edit::value(format(color)));
                }
            }
            match scope.table() {
                None => table = part,
                Some(name) if !part.is_empty() => {
                    table.insert(name, toml_edit::Item::Table(part));
                }
                Some(_) => {}
            }
        }
        table
    }

    /// `theme` with every colour the user set in place of its own: those for
    /// every theme, then those for its side.
    pub(crate) fn apply(&self, theme: &mut Theme) {
        let side = if light(theme) {
            Scope::Light
        } else {
            Scope::Dark
        };
        for scope in [Scope::All, side] {
            for &key in ColorKey::ALL {
                if let Some(color) = key.chosen(self, scope) {
                    key.set(theme, color);
                }
            }
        }
    }
}

/// Sets, or with `None` removes, `key` in `scope`'s table of `document`.
pub(super) fn write(
    document: &mut toml_edit::DocumentMut,
    key: ColorKey,
    scope: Scope,
    color: Option<u32>,
) -> crate::Result<()> {
    fn table<'a>(
        item: &'a mut toml_edit::Item,
        name: &'static str,
    ) -> Result<&'a mut dyn toml_edit::TableLike, crate::herdr_settings::Error> {
        item.as_table_like_mut()
            .ok_or(crate::herdr_settings::Error::Table(name))
    }
    let colors = document
        .entry("colors")
        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
    let colors = table(colors, "colors")?;
    let part = match scope.table() {
        None => colors,
        Some(name) => {
            let part = colors
                .entry(name)
                .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
            table(part, name)?
        }
    };
    match color {
        Some(color) => {
            part.insert(key.key(), toml_edit::value(format(color)));
        }
        None => {
            part.remove(key.key());
        }
    }
    Ok(())
}

impl ColorKey {
    /// Paints this part of `theme` in `color`.
    pub(crate) fn set(self, theme: &mut Theme, color: u32) {
        match self {
            Self::Accent => theme.accent = Some(color),
            Self::Background => theme.background = color,
            Self::Surface => theme.surface = color,
            Self::Active => theme.active = color,
            Self::Sidebar => theme.sidebar = Some(color),
            Self::Foreground => theme.foreground = color,
            Self::Muted => theme.muted = color,
            Self::Danger => theme.danger = Some(color),
            Self::Warning => theme.warning = Some(color),
            Self::Cursor => theme.cursor = color,
        }
    }

    /// The colour `theme` shows for this part.
    pub(crate) fn current(self, theme: &Theme) -> u32 {
        match self {
            Self::Accent => theme.primary(),
            Self::Background => theme.background,
            Self::Surface => theme.surface,
            Self::Active => theme.active,
            Self::Sidebar => theme.sidebar_background(),
            Self::Foreground => theme.foreground,
            Self::Muted => theme.muted,
            Self::Danger => theme.danger(),
            Self::Warning => theme.warning(),
            Self::Cursor => theme.cursor,
        }
    }

    /// The contrast this part has in `theme` against what it is read with,
    /// when it is below what WCAG asks: 4.5:1 for the main text on its
    /// grounds, 3:1 for quieter text, marks and the raised layer.
    pub(crate) fn low_contrast(self, theme: &Theme) -> Option<f32> {
        use crate::contrast::ratio;
        let grounds = [theme.background, theme.surface];
        let text_on = |color: u32| grounds.map(|ground| ratio(color, ground));
        let (contrast, needed) = match self {
            Self::Foreground => (min(text_on(theme.foreground)), 4.5),
            Self::Muted => (min(text_on(theme.muted)), 3.),
            Self::Background | Self::Surface | Self::Sidebar => {
                (ratio(theme.foreground, self.current(theme)), 4.5)
            }
            Self::Active => (ratio(theme.foreground, theme.active), 3.),
            Self::Accent | Self::Danger | Self::Warning | Self::Cursor => {
                (ratio(self.current(theme), theme.background), 3.)
            }
        };
        (contrast < needed).then_some(contrast)
    }
}

fn min<const N: usize>(values: [f32; N]) -> f32 {
    values.into_iter().fold(f32::INFINITY, f32::min)
}

/// The swatches Settings offers for a part: bright hues for what marks,
/// neutral and navy darks and warm lights for grounds, greys for text.
pub(crate) const fn swatches(kind: Kind) -> &'static [u32] {
    match kind {
        Kind::Ink => &[
            0x38bdf8, 0x3b82f6, 0x8b5cf6, 0xec4899, 0xef4444, 0xf97316, 0xf59e0b, 0x22c55e,
            0x14b8a6,
        ],
        Kind::Layer => &[
            0x0b0b0c, 0x111113, 0x18181b, 0x27272b, 0x0b1324, 0x111c33, 0x1c2b4a, 0xfafaf9,
            0xf3f2f0, 0xe4e2de,
        ],
        Kind::Text => &[
            0xfafafa, 0xededef, 0xd4d4d8, 0xb4b4b8, 0xa9b8d0, 0x57534e, 0x1c1917,
        ],
    }
}

#[cfg(test)]
mod tests;
