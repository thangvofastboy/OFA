//! A set of custom colours as its own file, to share or keep: Export writes
//! the `[colors]` in use, Import replaces them with a file's. Any TOML with a
//! `[colors]` table imports, so a whole `config-gpui.toml` does too.
use super::{ColorKey, Colors, format};
use serde::Deserialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// More than any colour set needs; a larger file is not one.
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not read the colours file {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("The colours file {path} exceeds the {MAX_BYTES}-byte limit")]
    TooLarge { path: PathBuf },
    #[error("The colours file {path} is not valid: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("The colours file {path} has no [colors] table")]
    Empty { path: PathBuf },
    #[error("Could not write the colours file {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Deserialize)]
struct File {
    colors: Option<Colors>,
}

/// `colors` as a file's text, with the theme they were chosen over noted.
pub(crate) fn text(colors: &Colors, theme: &str) -> String {
    let mut text = format!(
        "# OFA custom colours, chosen over the theme {theme:?}.\n\
         # Import under Settings > Appearance > Custom colors.\n[colors]\n"
    );
    for &key in ColorKey::ALL {
        if let Some(color) = key.of(colors) {
            text.push_str(&format!("{} = \"{}\"\n", key.key(), format(color)));
        }
    }
    text
}

/// The colours `text` sets.
pub(crate) fn parse(text: &str, path: &Path) -> Result<Colors, Error> {
    let file: File = toml::from_str(text).map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })?;
    file.colors.ok_or_else(|| Error::Empty {
        path: path.to_owned(),
    })
}

/// Writes `colors` to `path`. Blocking: run it off the UI thread.
pub(crate) fn export(path: &Path, colors: &Colors, theme: &str) -> Result<(), Error> {
    fs::write(path, text(colors, theme)).map_err(|source| Error::Write {
        path: path.to_owned(),
        source,
    })
}

/// Reads the colours `path` sets. Blocking: run it off the UI thread.
pub(crate) fn import(path: &Path) -> Result<Colors, Error> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let mut text = String::new();
    fs::File::open(path)
        .map_err(read)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(read)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(Error::TooLarge {
            path: path.to_owned(),
        });
    }
    parse(&text, path)
}

#[cfg(test)]
mod tests;
