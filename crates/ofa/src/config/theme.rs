//! Terminal and chrome colors: built-in palettes, Ghostty theme files, and
//! where they are found.
mod saas;

/// The SaaS themes' names, for the test that keeps them offered.
#[cfg(test)]
pub(crate) fn saas_names() -> impl Iterator<Item = &'static str> {
    saas::LOOKS.iter().map(|(name, _)| *name)
}

use super::{Config, config_root, home};
use crate::{Error, Result, contrast::Contrast, error::ThemeParseError};
use std::{
    env, fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

const FOLLOW_HERDR: &str = "Follow Herdr";

/// A `theme` value: one theme, or Ghostty's `light:NAME,dark:NAME`, which
/// follows the system appearance. Either side may itself be a built-in, file,
/// path, or `Follow Herdr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThemeName<'a> {
    Single(&'a str),
    System { light: &'a str, dark: &'a str },
}

impl<'a> ThemeName<'a> {
    pub(crate) fn parse(value: &'a str) -> Result<Self> {
        let value = value.trim();
        let side = |part: &'a str| {
            let part = part.trim();
            part.strip_prefix("light:")
                .map(|name| (true, name.trim()))
                .or_else(|| part.strip_prefix("dark:").map(|name| (false, name.trim())))
        };
        if side(value).is_none() {
            return Ok(Self::Single(value));
        }
        let mut parts = value.split(',');
        match (
            parts.next().and_then(side),
            parts.next().and_then(side),
            parts.next(),
        ) {
            (Some((true, light)), Some((false, dark)), None)
            | (Some((false, dark)), Some((true, light)), None)
                if !light.is_empty() && !dark.is_empty() =>
            {
                Ok(Self::System { light, dark })
            }
            _ => Err(Error::InvalidThemePair),
        }
    }

    /// The theme shown for the given system appearance.
    pub(crate) fn get(self, light: bool) -> &'a str {
        match self {
            Self::Single(name) => name,
            Self::System { light: name, .. } if light => name,
            Self::System { dark, .. } => dark,
        }
    }

    /// The name `value` shows for `light`, or `value` itself when invalid.
    pub(crate) fn side(value: &str, light: bool) -> &str {
        ThemeName::parse(value).map_or(value, |name| name.get(light))
    }

    pub(crate) fn follows_system(value: &str) -> bool {
        matches!(ThemeName::parse(value), Ok(ThemeName::System { .. }))
    }

    /// `value` with the side for `light` replaced by `name`. A single theme
    /// is replaced outright.
    pub(crate) fn with_side(value: &str, light: bool, name: &str) -> String {
        match ThemeName::parse(value) {
            Ok(ThemeName::System { dark, .. }) if light => Self::system(name, dark),
            Ok(ThemeName::System { light, .. }) => Self::system(light, name),
            _ => name.into(),
        }
    }

    pub(crate) fn system(light: &str, dark: &str) -> String {
        format!("light:{light},dark:{dark}")
    }
}

fn theme_directories() -> Result<Vec<PathBuf>> {
    let root = config_root()?;
    // This app's own saved themes come first, so one named like a Ghostty
    // theme is the one the user saved.
    let mut directories = vec![
        root.join("herdr/gui-themes"),
        root.join("herdr/themes"),
        root.join("ghostty/themes"),
    ];
    if let Some(resources) = env::var_os("GHOSTTY_RESOURCES_DIR").filter(|value| !value.is_empty())
    {
        directories.push(PathBuf::from(resources).join("themes"));
    }
    directories.push(PathBuf::from(
        "/Applications/Ghostty.app/Contents/Resources/ghostty/themes",
    ));
    if let Some(data) = env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        directories.push(PathBuf::from(data).join("ghostty/themes"));
    } else if let Ok(home) = home() {
        directories.push(home.join(".local/share/ghostty/themes"));
    }
    let data_dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    directories.extend(env::split_paths(&data_dirs).map(|dir| dir.join("ghostty/themes")));
    Ok(directories)
}

impl Config {
    /// Discover names without parsing every theme. On failure, callers can use
    /// `Theme::BUILTIN_NAMES`, which remain loadable without any directories.
    pub fn available_themes(&self) -> Result<Vec<String>> {
        self.available_themes_in(&theme_directories()?)
    }

    pub(super) fn available_themes_in(&self, directories: &[PathBuf]) -> Result<Vec<String>> {
        let mut names: Vec<String> = Theme::BUILTIN_NAMES
            .iter()
            .copied()
            .chain([FOLLOW_HERDR])
            .map(str::to_owned)
            .collect();
        for directory in directories {
            let entries = match fs::read_dir(directory) {
                Ok(entries) => entries,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(Error::from(error).at_path(directory)),
            };
            for entry in entries {
                let entry = entry.map_err(|error| Error::from(error).at_path(directory))?;
                // Follow symlinks just as the named theme loader does.
                let metadata = match fs::metadata(entry.path()) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == ErrorKind::NotFound => continue,
                    Err(error) => return Err(Error::from(error).at_path(&entry.path())),
                };
                if metadata.is_file()
                    && let Some(name) = entry.file_name().to_str()
                {
                    names.push(name.to_owned());
                }
            }
        }
        let selected = ThemeName::parse(&self.theme).unwrap_or(ThemeName::Single(&self.theme));
        for selected in [selected.get(true), selected.get(false)] {
            if Path::new(selected).is_absolute() || selected.starts_with("~/") {
                names.push(selected.to_owned());
            }
        }
        names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
        names.dedup();
        Ok(names)
    }

    /// The theme for the system appearance: `light` picks a side of a
    /// `light:…,dark:…` value, and Herdr's light palette for `Follow Herdr`.
    pub fn theme(&self, light: bool) -> Result<Theme> {
        self.theme_with_directories(light, theme_directories)
            .map(|theme| theme.finished(self.contrast, &self.colors))
    }

    /// Resolves every side, so a pair is refused before it is saved rather
    /// than when the system next changes appearance.
    pub(crate) fn validate_theme(&self) -> Result<()> {
        if ThemeName::follows_system(&self.theme) {
            self.theme(true)?;
        }
        self.theme(false).map(drop)
    }

    pub(super) fn theme_with_directories(
        &self,
        light: bool,
        directories: impl FnOnce() -> Result<Vec<PathBuf>>,
    ) -> Result<Theme> {
        resolve(&self.theme, light, directories)
    }

    /// `value`, any `theme` value such as a device's, for the system
    /// appearance and with this config's contrast. Reads theme files, so it
    /// runs off the UI thread.
    pub(crate) fn theme_named(&self, value: &str, light: bool) -> Result<Theme> {
        resolve(value, light, theme_directories).map(|theme| theme.with_contrast(self.contrast))
    }
}

/// The side of `value` for `light`, from a built-in, Herdr's settings, or a
/// Ghostty theme file.
pub(super) fn resolve(
    value: &str,
    light: bool,
    directories: impl FnOnce() -> Result<Vec<PathBuf>>,
) -> Result<Theme> {
    let name = ThemeName::parse(value)?.get(light);
    if name == FOLLOW_HERDR {
        return crate::herdr_settings::Settings::load()?.theme(light);
    }
    if let Some(theme) = Theme::builtin(name) {
        return Ok(theme);
    }
    let path = theme_file(name, directories)?;
    let text = fs::read_to_string(&path).map_err(|error| Error::from(error).at_path(&path))?;
    Theme::parse_ghostty(&text).map_err(|error| error.at_path(&path))
}

impl Config {
    /// The files `theme` loads on either side of a light/dark pair, so a
    /// watcher can reload a theme file that changes in place. Built-ins and
    /// `Follow Herdr` read no file; a name found in no directory has none.
    pub(crate) fn theme_files(theme: &str) -> Vec<PathBuf> {
        theme_files_in(theme, theme_directories)
    }
}

pub(super) fn theme_files_in(
    theme: &str,
    directories: impl Fn() -> Result<Vec<PathBuf>>,
) -> Vec<PathBuf> {
    let Ok(name) = ThemeName::parse(theme) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for side in [name.get(true), name.get(false)] {
        if side == FOLLOW_HERDR || Theme::BUILTIN_NAMES.contains(&side) {
            continue;
        }
        if let Ok(file) = theme_file(side, &directories)
            && !files.contains(&file)
        {
            files.push(file);
        }
    }
    files
}

/// Where a theme that is neither a built-in nor `Follow Herdr` is read from:
/// a `~/` or absolute path as given, else the first theme directory holding it.
fn theme_file(name: &str, directories: impl FnOnce() -> Result<Vec<PathBuf>>) -> Result<PathBuf> {
    if let Some(relative) = name.strip_prefix("~/") {
        return Ok(home()?.join(relative));
    }
    if Path::new(name).is_absolute() {
        return Ok(PathBuf::from(name));
    }
    if name.is_empty()
        || Path::new(name).components().count() != 1
        || !matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
    {
        return Err(Error::InvalidThemePath);
    }
    let directories = directories()?;
    for directory in &directories {
        let candidate = directory.join(name);
        match fs::metadata(&candidate) {
            Ok(metadata) if metadata.is_file() => return Ok(candidate),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(Error::from(error).at_path(&candidate)),
        }
    }
    Err(Error::ThemeNotFound {
        name: name.into(),
        directories,
    })
}

/// Colors are packed 24-bit RGB, without an alpha channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub background: u32,
    pub foreground: u32,
    pub cursor: u32,
    pub bold: Option<u32>,
    pub surface: u32,
    pub active: u32,
    pub muted: u32,
    /// Herdr's optional `sidebar_bg`, which colors only the sidebar. Unset,
    /// the sidebar stays on [`Self::surface`].
    pub sidebar: Option<u32>,
    /// The chrome's accent where the theme names one apart from its ANSI
    /// magenta, which [`Self::primary`] otherwise borrows.
    pub accent: Option<u32>,
    /// `[colors] danger` and `warning`, in place of the chrome's own red and
    /// amber.
    pub danger: Option<u32>,
    pub warning: Option<u32>,
    pub palette: [u32; 256],
    /// Applied by [`Theme::with_contrast`]; every theme loads as `Standard`.
    pub contrast: Contrast,
}

impl Default for Theme {
    fn default() -> Self {
        let mut palette = [0; 256];
        palette[..16].copy_from_slice(&[
            0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xc0c0c0,
            0x808080, 0xff0000, 0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff, 0xffffff,
        ]);
        for (index, color) in palette.iter_mut().enumerate().skip(16) {
            let n = index as u32;
            *color = if n < 232 {
                let n = n - 16;
                let level = |v| if v == 0 { 0 } else { 55 + v * 40 };
                (level(n / 36) << 16) | (level(n / 6 % 6) << 8) | level(n % 6)
            } else {
                (8 + (n - 232) * 10) * 0x010101
            };
        }
        Self {
            // The Navy of the phone apps (`android/.../Theme.kt`, the web app's
            // `assets/remote/app.css`): keep the three in step.
            background: 0x070d1c,
            foreground: 0xe6edf7,
            cursor: 0xe6edf7,
            bold: None,
            surface: 0x0d1830,
            active: 0x152443,
            muted: 0x8fa3c4,
            sidebar: None,
            accent: Some(0x4f7be8),
            danger: Some(0xef4444),
            warning: Some(0xf59e0b),
            palette,
            contrast: Contrast::Standard,
        }
    }
}

/// The red of errors and refusals on the chrome, before contrast.
const DANGER: u32 = 0xd96b6b;
/// The amber of warnings on the chrome, before contrast.
const WARNING: u32 = 0xd9a441;

/// `percent` of `over` blended onto `base`, per channel.
pub(crate) fn mix(base: u32, over: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let base = (base >> shift) & 255;
        let over = (over >> shift) & 255;
        (base * (100 - percent) + over * percent) / 100
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

impl Theme {
    pub const BUILTIN_NAMES: &'static [&'static str] = &[
        "Default",
        "Nord",
        "Dracula",
        "Catppuccin Mocha",
        "Catppuccin Latte",
        "Tokyo Night",
        "Gruvbox Dark",
        "Monokai",
        "GitHub Light",
        "One Dark",
        "Rose Pine",
        "Kanagawa Wave",
        "Vesper",
        "Graphite",
        "Midnight Navy",
        "Porcelain",
        "SaaS Midnight",
        "SaaS OFA",
        "SaaS AMOLED",
        "SaaS Nord",
        "SaaS Dracula",
        "SaaS Forest",
        "Matrices",
    ];

    /// The built-in that stands in for one no longer offered: those repeated
    /// another (Deep Ocean Glass is Midnight Navy's, Material Oceanic One
    /// Dark's) or were too loud or too narrow in colour to work in all day
    /// (Synthwave's neon, Amber CRT's single hue). A config that names one
    /// keeps loading, with the nearest theme still offered.
    pub(crate) const fn retired(name: &str) -> Option<&'static str> {
        match name.as_bytes() {
            b"Deep Ocean Glass" => Some("Midnight Navy"),
            b"Material Oceanic" => Some("One Dark"),
            b"Retro Synthwave 84" => Some("Tokyo Night"),
            b"Retro Amber CRT" => Some("Gruvbox Dark"),
            _ => None,
        }
    }

    /// The theme's primary accent, used for selection colors that must read as
    /// chosen rather than merely hovered.
    pub fn primary(&self) -> u32 {
        self.accent.unwrap_or(self.palette[5])
    }

    /// A row under the pointer: half a step toward [`Self::active`], which
    /// marks the chosen row, so pointing never reads as choosing.
    pub fn hover(&self) -> u32 {
        mix(self.surface, self.active, 55)
    }

    /// Errors, refusals and over-budget marks, readable on this chrome.
    pub fn danger(&self) -> u32 {
        self.ink(self.danger.unwrap_or(DANGER))
    }

    /// Warnings such as a soft budget passed, readable on this chrome.
    pub fn warning(&self) -> u32 {
        self.ink(self.warning.unwrap_or(WARNING))
    }

    /// The sidebar's fill: Herdr's `sidebar_bg` when set, else the surface.
    pub fn sidebar_background(&self) -> u32 {
        self.sidebar.unwrap_or(self.surface)
    }

    /// Dimmed foreground for rows that are not the current one: upstream's
    /// subtext sits between its text and its muted overlay.
    pub fn subtext(&self) -> u32 {
        self.ink(mix(self.background, self.foreground, 78))
    }

    /// A configured `dim = true` token: the color faded toward the panel.
    pub fn dimmed(&self, color: u32) -> u32 {
        mix(self.surface, color, 55)
    }

    /// A wash of [`Self::primary`] over the chrome, for filled selections such
    /// as the current tab. Large areas of the full accent shout; this keeps the
    /// hue while staying quiet enough to sit behind text all day.
    pub fn primary_wash(&self) -> u32 {
        mix(self.surface, self.primary(), 32)
    }

    /// Whichever of the theme's two text colors contrasts more with `fill`.
    /// A fixed light-or-dark rule breaks on light themes, where the accent and
    /// the background sit on the same side of any threshold.
    pub fn text_on(&self, fill: u32) -> u32 {
        let luminance = |color: u32| {
            let channel = |shift: u32| ((color >> shift) & 255) as f32 / 255.;
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let fill = luminance(fill);
        if (luminance(self.background) - fill).abs() >= (luminance(self.foreground) - fill).abs() {
            self.background
        } else {
            self.foreground
        }
    }

    /// `color` as a colored mark or label drawn on this theme's chrome: moved
    /// only as far as the contrast setting needs to read on the background,
    /// the surface, and a selected row, keeping its hue. Never for terminal
    /// cells, whose colors belong to the program that wrote them.
    pub fn ink(&self, color: u32) -> u32 {
        crate::contrast::ink_on_chrome(
            color,
            [self.background, self.surface, self.active],
            self.contrast.mark_ratio(),
        )
    }

    /// High contrast parts selected rows further from the surface and raises
    /// dim labels to text contrast. Standard leaves the theme as drawn.
    /// The theme the app's chrome draws with: `contrast` applied, then the
    /// user's `[colors]` laid over it, so a chosen colour is shown exactly
    /// as picked rather than re-mixed by High contrast.
    pub(crate) fn finished(self, contrast: Contrast, colors: &super::Colors) -> Self {
        let mut theme = self.with_contrast(contrast);
        colors.apply(&mut theme);
        theme
    }

    pub fn with_contrast(mut self, contrast: Contrast) -> Self {
        self.contrast = contrast;
        if contrast == Contrast::High {
            self.active = mix(self.active, self.foreground, 12);
            self.muted = self.ink(self.muted);
        }
        self
    }

    fn derive_chrome(&mut self) {
        let blend = |percent| mix(self.background, self.foreground, percent);
        self.surface = blend(5);
        self.active = blend(12);
        self.muted = blend(55);
    }

    pub(crate) fn builtin(name: &str) -> Option<Self> {
        if let Some(kept) = Self::retired(name) {
            return Self::builtin(kept);
        }
        // Small hand-authored palettes; no external theme assets are bundled.
        let (background, foreground, ansi) = match name {
            "Default" => return Some(Self::default()),
            "Nord" => (
                0x2e3440,
                0xd8dee9,
                [
                    0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
                    0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
                ],
            ),
            "Dracula" => (
                0x282a36,
                0xf8f8f2,
                [
                    0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
                    0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
                ],
            ),
            "Catppuccin Mocha" => (
                0x1e1e2e,
                0xcdd6f4,
                [
                    0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
                    0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
                ],
            ),
            "Catppuccin Latte" => (
                0xeff1f5,
                0x4c4f69,
                [
                    0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be,
                    0x6c6f85, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xbcc0cc,
                ],
            ),
            "Tokyo Night" => (
                0x1a1b26,
                0xc0caf5,
                [
                    0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
                    0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
                ],
            ),
            "Gruvbox Dark" => (
                0x282828,
                0xebdbb2,
                [
                    0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
                    0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
                ],
            ),
            "Monokai" => (
                0x272822,
                0xf8f8f2,
                [
                    0x272822, 0xf92672, 0xa6e22e, 0xf4bf75, 0x66d9ef, 0xae81ff, 0xa1efe4, 0xf8f8f2,
                    0x75715e, 0xf92672, 0xa6e22e, 0xf4bf75, 0x66d9ef, 0xae81ff, 0xa1efe4, 0xf9f8f5,
                ],
            ),
            "GitHub Light" => (
                0xffffff,
                0x24292f,
                [
                    0x24292f, 0xcf222e, 0x116329, 0x4d2d00, 0x0969da, 0x8250df, 0x1b7c83, 0x6e7781,
                    0x57606a, 0xa40e26, 0x1a7f37, 0x633c01, 0x218bff, 0xa475f9, 0x3192aa, 0x8c959f,
                ],
            ),
            "One Dark" => (
                0x282c34,
                0xd7dae0,
                [
                    0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xd7dae0,
                    0x5c6370, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
                ],
            ),
            "Rose Pine" => (
                0x191724,
                0xe0def4,
                [
                    0x26233a, 0xeb6f92, 0x9ccfd8, 0xf6c177, 0x31748f, 0xc4a7e7, 0xebbcba, 0xe0def4,
                    0x6e6a86, 0xeb6f92, 0x9ccfd8, 0xf6c177, 0x31748f, 0xc4a7e7, 0xebbcba, 0xe0def4,
                ],
            ),
            "Kanagawa Wave" => (
                0x1f1f28,
                0xdcd7ba,
                [
                    0x090618, 0xc34043, 0x76946a, 0xc0a36e, 0x7e9cd8, 0x957fb8, 0x6a9589, 0xc8c093,
                    0x727169, 0xe82424, 0x98bb6c, 0xe6c384, 0x7fb4ca, 0x938aa9, 0x7aa89f, 0xdcd7ba,
                ],
            ),
            "Vesper" => (
                0x101010,
                0xffffff,
                [
                    0x101010, 0xf5a191, 0x90b99f, 0xe6b99d, 0xaca1cf, 0xe29eca, 0xea83a5, 0x99ffe4,
                    0x505050, 0xff8080, 0x99ffe4, 0xffc799, 0xbdaee0, 0xf0a8d8, 0xff99b3, 0xffffff,
                ],
            ),
            "Graphite" => return Some(Self::graphite()),
            "Midnight Navy" => return Some(Self::midnight_navy()),
            "Porcelain" => return Some(Self::porcelain()),
            _ => return saas::builtin(name),
        };
        // Default's accent and status hues are its own, not a template.
        let mut theme = Self {
            background,
            foreground,
            cursor: foreground,
            accent: None,
            danger: None,
            warning: None,
            ..Self::default()
        };
        theme.palette[..16].copy_from_slice(&ansi);
        theme.derive_chrome();
        Some(theme)
    }

    /// A theme made for code and terminals, read all day: true neutral
    /// darks (no navy or slate) that step up one shade per layer, the
    /// sidebar on the ground itself, two greys of text that read apart, and
    /// a sky-blue accent kept for the one chosen thing. Green stays for what
    /// runs or passes and red for what failed, so the accent never reads as
    /// a status.
    fn graphite() -> Self {
        let mut theme = Self {
            background: 0x111113,
            foreground: 0xededef,
            cursor: 0x38bdf8,
            surface: 0x18181b,
            active: 0x27272b,
            muted: 0xb4b4b8,
            sidebar: Some(0x111113),
            accent: Some(0x38bdf8),
            danger: None,
            warning: None,
            ..Self::default()
        };
        theme.palette[..16].copy_from_slice(&[
            0x27272a, 0xef4444, 0x22c55e, 0xeab308, 0x3b82f6, 0xc084fc, 0x06b6d4, 0xd4d4d8,
            0x52525b, 0xf87171, 0x4ade80, 0xfacc15, 0x60a5fa, 0xd8b4fe, 0x22d3ee, 0xfafafa,
        ]);
        theme
    }

    /// Graphite's layout in deep navy: layers that step up from a near-black
    /// blue, soft blue-grey text, and a brighter azure accent that reads as
    /// the chosen thing against the blue around it.
    fn midnight_navy() -> Self {
        let mut theme = Self {
            background: 0x0b1324,
            foreground: 0xe6edf7,
            cursor: 0x6cb6ff,
            surface: 0x111c33,
            active: 0x1c2b4a,
            muted: 0xa9b8d0,
            sidebar: Some(0x0b1324),
            accent: Some(0x6cb6ff),
            danger: None,
            warning: None,
            ..Self::default()
        };
        theme.palette[..16].copy_from_slice(&[
            0x1c2b4a, 0xf87171, 0x4ade80, 0xfbbf24, 0x60a5fa, 0xc4b5fd, 0x22d3ee, 0xd5deeb,
            0x4a5d80, 0xfca5a5, 0x86efac, 0xfcd34d, 0x93c5fd, 0xddd6fe, 0x67e8f9, 0xf8fafc,
        ]);
        theme
    }

    /// A light theme in Graphite's spirit: warm off-white layers, near-black
    /// text with a dark grey second tone, and a deep blue accent.
    fn porcelain() -> Self {
        let mut theme = Self {
            background: 0xfafaf9,
            foreground: 0x1c1917,
            cursor: 0x2563eb,
            surface: 0xf3f2f0,
            active: 0xe4e2de,
            muted: 0x57534e,
            sidebar: Some(0xf3f2f0),
            accent: Some(0x2563eb),
            danger: None,
            warning: None,
            ..Self::default()
        };
        theme.palette[..16].copy_from_slice(&[
            0x1c1917, 0xb91c1c, 0x15803d, 0xa16207, 0x1d4ed8, 0x7e22ce, 0x0e7490, 0xe7e5e4,
            0x78716c, 0xdc2626, 0x16a34a, 0xca8a04, 0x2563eb, 0x9333ea, 0x0891b2, 0xfafaf9,
        ]);
        theme
    }

    pub(super) fn parse_ghostty(text: &str) -> Result<Self> {
        let mut theme = Self::default();
        let mut cursor_set = false;
        // This app's own chrome keys, from a theme it saved; applied after
        // the chrome is derived, since they replace it.
        let mut chrome: Vec<(&str, u32)> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').unwrap_or((line, ""));
            let key = key.trim();
            let value = value.trim();
            let error = |source| Error::ThemeLine {
                line: index + 1,
                key: key.into(),
                source,
            };
            let color = |value: &str| -> Result<u32> {
                let hex = value.strip_prefix('#').unwrap_or(value);
                if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err(error(ThemeParseError::InvalidColor));
                }
                u32::from_str_radix(hex, 16)
                    .map_err(|source| error(ThemeParseError::InvalidHex(source)))
            };
            match key {
                "background" => theme.background = color(value)?,
                "foreground" => theme.foreground = color(value)?,
                "cursor-color" => {
                    theme.cursor = color(value)?;
                    cursor_set = true;
                }
                "bold-color" if value != "bright" => theme.bold = Some(color(value)?),
                "palette" => {
                    let (index, value) = value
                        .split_once('=')
                        .ok_or_else(|| error(ThemeParseError::MissingPaletteColor))?;
                    let index = index
                        .trim()
                        .parse::<usize>()
                        .map_err(|source| error(ThemeParseError::InvalidPaletteIndex(source)))?;
                    if index >= 256 {
                        return Err(error(ThemeParseError::PaletteIndexOutOfRange));
                    }
                    theme.palette[index] = color(value.trim())?;
                }
                "ofa-surface" | "ofa-active" | "ofa-muted" | "ofa-sidebar" | "ofa-accent"
                | "ofa-danger" | "ofa-warning" => chrome.push((key, color(value)?)),
                _ => {} // Never interpret includes, commands, or unrelated Ghostty settings.
            }
        }
        if !cursor_set {
            theme.cursor = theme.foreground;
        }
        theme.derive_chrome();
        for (key, color) in chrome {
            match key {
                "ofa-surface" => theme.surface = color,
                "ofa-active" => theme.active = color,
                "ofa-muted" => theme.muted = color,
                "ofa-sidebar" => theme.sidebar = Some(color),
                "ofa-accent" => theme.accent = Some(color),
                "ofa-danger" => theme.danger = Some(color),
                _ => theme.warning = Some(color),
            }
        }
        Ok(theme)
    }
}
