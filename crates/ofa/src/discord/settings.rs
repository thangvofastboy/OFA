//! `ofa-discord.toml`, beside the app's config: whether the link runs and
//! whose messages it obeys. The bot token is not here; it is in the keyring.
use super::{Error, rest::valid_id};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) const FILE: &str = "ofa-discord.toml";
const MAX_FILE: u64 = 16 * 1024;
const MAX_USERS: usize = 32;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    /// Read at start: changing it takes effect the next time OFA starts.
    pub(crate) enabled: bool,
    /// Discord user ids whose messages are typed into an agent. Nobody else's
    /// are, and with none listed the bot obeys no one.
    pub(crate) allowed_users: Vec<String>,
}

impl Settings {
    pub(crate) fn path() -> Result<PathBuf, Error> {
        let config = crate::config::Config::path().map_err(|_| Error::NoSettingsFolder)?;
        Ok(config.parent().ok_or(Error::NoSettingsFolder)?.join(FILE))
    }

    pub(crate) fn load(path: &Path) -> Result<Self, Error> {
        let bytes = crate::state_file::read(path, MAX_FILE)
            .map_err(|error| Error::Settings(Box::new(error)))?;
        let Some(bytes) = bytes else {
            return Ok(Self::default());
        };
        let settings: Self =
            toml::from_str(&String::from_utf8_lossy(&bytes)).map_err(Error::SettingsParse)?;
        settings.validate()?;
        Ok(settings)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.allowed_users.len() > MAX_USERS {
            return Err(Error::TooManyUsers { max: MAX_USERS });
        }
        if self.allowed_users.iter().any(|id| !valid_id(id)) {
            return Err(Error::InvalidUser);
        }
        Ok(())
    }

    /// Replaces the file with these settings, whole.
    pub(crate) fn save(&self, path: &Path) -> Result<(), Error> {
        self.validate()?;
        let text = toml::to_string(self)
            .map_err(|error| Error::SettingsWrite(std::io::Error::other(error)))?;
        // rename(2) replaces a symlink instead of writing through it, so
        // write to the file the link points at. A missing path keeps its name.
        let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let parent = target.parent().ok_or_else(|| {
            Error::SettingsWrite(std::io::Error::other("the settings path has no folder"))
        })?;
        std::fs::create_dir_all(parent).map_err(Error::SettingsWrite)?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(Error::SettingsWrite)?;
        file.write_all(text.as_bytes())
            .map_err(Error::SettingsWrite)?;
        file.persist(&target)
            .map_err(|error| Error::SettingsWrite(error.error))?;
        Ok(())
    }

    pub(crate) fn allows(&self, user: &str) -> bool {
        self.allowed_users.iter().any(|allowed| allowed == user)
    }

    pub(crate) fn allow(&mut self, user: &str) -> Result<(), Error> {
        if !valid_id(user) {
            return Err(Error::InvalidUser);
        }
        if !self.allows(user) {
            self.allowed_users.push(user.to_owned());
        }
        self.validate()
    }

    pub(crate) fn disallow(&mut self, user: &str) {
        self.allowed_users.retain(|allowed| allowed != user);
    }
}
