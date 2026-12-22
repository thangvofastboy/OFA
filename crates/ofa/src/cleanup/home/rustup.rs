//! Rust toolchains that are neither rustup's default nor an override, read
//! from rustup's own files rather than by running it: rustup may not be on
//! `PATH`, as when it is a snap. What cannot be read offers nothing.

use super::find::children;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

/// The most of `settings.toml` read; a longer one is not trusted.
const MAX_SETTINGS: u64 = 64 << 10;

/// The toolchains rustup's settings keep in use: its default and every
/// override.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Kept(Vec<String>);

impl Kept {
    /// Whether the toolchain folder `name` is kept: named in full, or by a
    /// short name such as `stable` that its full name extends.
    pub(in crate::cleanup) fn holds(&self, name: &str) -> bool {
        self.0.iter().any(|kept| {
            name.strip_prefix(kept.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        })
    }
}

/// Why rustup's settings could not tell what they keep.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("it names no default toolchain")]
    NoDefault,
    #[error("an override in it is not text")]
    Override,
    #[error("it is not TOML")]
    Parse(#[source] toml::de::Error),
    #[error("it could not be read")]
    Read(#[source] io::Error),
    #[error("it is longer than {MAX_SETTINGS} bytes")]
    TooLarge,
    // keep-sorted end
}

/// What `settings.toml` in the rustup folder `rustup` keeps in use. A file
/// that is missing, longer than [`MAX_SETTINGS`], not TOML, or without a
/// default toolchain or with an override that is not text is an error.
pub(in crate::cleanup) fn kept(rustup: &Path) -> Result<Kept, Error> {
    let mut text = String::new();
    File::open(rustup.join("settings.toml"))
        .and_then(|file| file.take(MAX_SETTINGS + 1).read_to_string(&mut text))
        .map_err(Error::Read)?;
    if text.len() as u64 > MAX_SETTINGS {
        return Err(Error::TooLarge);
    }
    let table = text.parse::<toml::Table>().map_err(Error::Parse)?;
    let default = table
        .get("default_toolchain")
        .and_then(toml::Value::as_str)
        .ok_or(Error::NoDefault)?;
    let mut kept = vec![default.to_owned()];
    if let Some(overrides) = table.get("overrides") {
        for value in overrides.as_table().ok_or(Error::Override)?.values() {
            kept.push(value.as_str().ok_or(Error::Override)?.to_owned());
        }
    }
    Ok(Kept(kept))
}

/// Each toolchain folder in `rustup` that its settings do not keep, with
/// its name. Nothing when the settings cannot be read; a name that is not
/// UTF-8 is left out.
pub(super) fn unused(rustup: &Path) -> Vec<(PathBuf, String)> {
    let Ok(kept) = kept(rustup) else {
        return Vec::new();
    };
    children(&rustup.join("toolchains"))
        .into_iter()
        .filter(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()))
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_owned();
            (!kept.holds(&name)).then_some((path, name))
        })
        .collect()
}

#[cfg(test)]
mod tests;
