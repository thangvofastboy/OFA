//! "Save as my theme": the theme in use, custom colours and contrast
//! included, written as a theme file of its own in `herdr/gui-themes`, a
//! folder only this app reads, so it is listed with every other theme. The
//! file is a Ghostty theme, plus `ofa-` keys for the chrome colours Ghostty
//! has no names for; Ghostty itself never reads this folder.
use super::{Theme, files::write_config};
use std::path::{Path, PathBuf};

/// Longer than any name worth typing.
const MAX_NAME: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "A theme name is one to {MAX_NAME} characters, without slashes, control characters or a leading dot"
    )]
    Name,
}

/// The folder these themes are saved in and read from.
pub(crate) fn dir() -> crate::Result<PathBuf> {
    Ok(super::config_root()?.join("herdr/gui-themes"))
}

/// Whether `name` can be a file name in that folder.
pub(crate) fn valid_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
}

/// `theme` as the file writes it.
pub(crate) fn text(theme: &Theme) -> String {
    let hex = |color: u32| format!("#{color:06x}");
    let mut lines = vec![
        "# Saved from OFA's Settings > Appearance.".to_owned(),
        format!("background = {}", hex(theme.background)),
        format!("foreground = {}", hex(theme.foreground)),
        format!("cursor-color = {}", hex(theme.cursor)),
    ];
    for (index, color) in theme.palette.iter().take(16).enumerate() {
        lines.push(format!("palette = {index}={}", hex(*color)));
    }
    for (key, color) in [
        ("ofa-surface", theme.surface),
        ("ofa-active", theme.active),
        ("ofa-muted", theme.muted),
        ("ofa-sidebar", theme.sidebar_background()),
        ("ofa-accent", theme.primary()),
        ("ofa-danger", theme.danger()),
        ("ofa-warning", theme.warning()),
    ] {
        lines.push(format!("{key} = {}", hex(color)));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Writes `theme` as `name` in [`dir`]; the file's path. Blocking.
pub(crate) fn save(name: &str, theme: &Theme) -> crate::Result<PathBuf> {
    save_in(&dir()?, name, theme)
}

pub(super) fn save_in(dir: &Path, name: &str, theme: &Theme) -> crate::Result<PathBuf> {
    if !valid_name(name) {
        return Err(Error::Name.into());
    }
    let path = dir.join(name.trim());
    write_config(&path, &text(theme))?;
    Ok(path)
}

#[cfg(test)]
mod tests;
