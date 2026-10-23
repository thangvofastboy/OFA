//! A saved host and the ways it logs in. Values are checked when saved, since
//! they become arguments to `ssh`: a leading `-` would read as an option.
use super::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const NAME_MAX: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Auth {
    /// Keys the ssh agent holds, then ssh's default key files.
    Agent,
    /// One key file; ssh asks for its passphrase in the terminal.
    Key { path: PathBuf },
    /// The password saved in the keyring under the host's id.
    Password,
    /// Prompts ssh shows in the terminal, such as a one-time code.
    KeyboardInteractive,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Host {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) user: String,
    pub(crate) address: String,
    #[serde(default = "default_port")]
    pub(crate) port: u16,
    pub(crate) auth: Auth,
}

fn default_port() -> u16 {
    22
}

/// A new id: unique within this machine's saved list, which is all it needs.
pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

impl Host {
    /// Fails on the first value that could not be a safe `ssh` argument.
    pub(crate) fn validate(&self) -> Result<()> {
        let name_ok = !self.name.trim().is_empty() && self.name.chars().count() <= NAME_MAX;
        if !name_ok || self.name.chars().any(char::is_control) {
            return Err(Error::Invalid { field: "name" });
        }
        if !plain(&self.user, |c| {
            c.is_ascii_alphanumeric() || "._-".contains(c)
        }) {
            return Err(Error::Invalid { field: "user" });
        }
        if !plain(&self.address, |c| {
            c.is_ascii_alphanumeric() || ".:-".contains(c)
        }) {
            return Err(Error::Invalid { field: "address" });
        }
        if self.port == 0 {
            return Err(Error::Invalid { field: "port" });
        }
        if let Auth::Key { path } = &self.auth {
            let text = path.to_string_lossy();
            if !path.is_absolute() || text.chars().any(char::is_control) {
                return Err(Error::Invalid { field: "key file" });
            }
        }
        Ok(())
    }
}

/// Non-empty, at most 64 characters, with no leading `-` and only `allowed`.
fn plain(value: &str, allowed: impl Fn(char) -> bool) -> bool {
    !value.is_empty()
        && value.len() <= NAME_MAX
        && !value.starts_with('-')
        && value.chars().all(allowed)
}
