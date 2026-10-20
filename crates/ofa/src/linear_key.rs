//! The Linear API key saved in the system keyring. `LINEAR_API_KEY` takes
//! precedence over it (see `orchestrator::linear::resolve_key_from`). Every
//! function here blocks on the credential store: call them from a worker.

use crate::github::{Entry, Store, read_entry, save_entry};
use crate::orchestrator::linear::valid;
use secrecy::{ExposeSecret, SecretString};

#[cfg(test)]
mod tests;

const SERVICE: &str = "dev.herdr.gpui.linear";
const ACCOUNT: &str = "api-key";
const LABEL: &str = "OFA Linear API key";

const ENTRY: Entry = Entry {
    service: SERVICE,
    account: ACCOUNT,
    label: LABEL,
    file: c"linear-api-key",
    validate: |value| {
        if valid(value.expose_secret()).is_some() {
            Ok(())
        } else {
            Err(Error::Invalid.into())
        }
    },
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the system keyring is unavailable; set LINEAR_API_KEY instead")]
    KeyringUnavailable(#[source] Box<crate::Error>),
    #[error("the Linear API key is not valid")]
    Invalid,
}

// Boxed because the root error holds this type, which would otherwise be
// infinitely sized.
fn unavailable(error: crate::Error) -> Error {
    Error::KeyringUnavailable(Box::new(error))
}

/// The saved key, or `None` when none is saved or no Secret Service runs.
pub(crate) fn load() -> Result<Option<SecretString>, Error> {
    read_entry(Store::Keyring, &ENTRY).map_err(unavailable)
}

/// Saves `key` after checking its shape, so nothing malformed reaches the store.
pub(crate) fn save(key: &str) -> Result<(), Error> {
    let key = valid(key).ok_or(Error::Invalid)?;
    save_entry(Store::Keyring, &ENTRY, Some(&key)).map_err(unavailable)
}

/// Removes the saved key. Removing when none is saved succeeds.
pub(crate) fn clear() -> Result<(), Error> {
    save_entry(Store::Keyring, &ENTRY, None).map_err(unavailable)
}

/// Where the Linear key the app would use comes from, for the Settings row.
/// Read off the UI thread: it touches the keyring and the login environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
    /// `LINEAR_API_KEY` is set and valid; it wins over any saved key.
    FromEnvironment,
    Saved,
    #[default]
    Missing,
    /// The keyring could not be read; the message says what to do instead.
    Unavailable(String),
}

/// The status of the key the app would use right now.
pub(crate) fn status() -> Status {
    let env_set = crate::orchestrator::linear::current_key(|| None).is_some();
    if env_set {
        return Status::FromEnvironment;
    }
    match load() {
        Ok(Some(_)) => Status::Saved,
        Ok(None) => Status::Missing,
        Err(error) => Status::Unavailable(error.to_string()),
    }
}
