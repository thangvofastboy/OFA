//! Takes back the last preference Settings wrote. Each write remembers the
//! GUI overrides file as it was before and after; undoing puts the before
//! back, but only while the file still reads as the write left it, so an
//! edit made since, by hand or by another save, is never lost to it.
use super::{Config, LOCAL_CONFIG, files::write_config, preferences::Preference};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The settings file changed since that change, so it was not undone")]
    Stale,
}

/// The file around one write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Revert {
    path: PathBuf,
    before: String,
    after: String,
}

fn read(path: &Path) -> crate::Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(LOCAL_CONFIG.into()),
        Err(error) => Err(crate::Error::from(error).at_path(path)),
    }
}

impl Config {
    /// Writes `edit` as `save_preference` does, and returns how to take it
    /// back. Blocking: run it off the UI thread.
    pub(crate) fn save_preference_revertible(edit: Preference) -> crate::Result<Revert> {
        let (_lock, local) = Self::prepare_files(&Self::path()?)?;
        Self::save_preference_revertible_path(edit, &local)
    }

    pub(crate) fn save_preference_revertible_path(
        edit: Preference,
        path: &Path,
    ) -> crate::Result<Revert> {
        let before = read(path)?;
        Self::save_preference_path(edit, path)?;
        Ok(Revert {
            path: path.to_owned(),
            before,
            after: read(path)?,
        })
    }

    /// Puts the file back as it was before `revert`'s write. Blocking.
    pub(crate) fn revert_preference(revert: &Revert) -> crate::Result<()> {
        let (_lock, _) = Self::prepare_files(&Self::path()?)?;
        revert.apply()
    }
}

impl Revert {
    pub(super) fn apply(&self) -> crate::Result<()> {
        if read(&self.path)? != self.after {
            return Err(Error::Stale.into());
        }
        write_config(&self.path, &self.before)
    }
}

#[cfg(test)]
mod tests;
