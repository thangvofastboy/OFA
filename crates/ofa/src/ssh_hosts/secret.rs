//! A host's password in the system keyring, under the host's id. Keyring calls
//! block: run them from a worker.
use super::{Error, Result};
use secrecy::SecretString;

pub(crate) const KEYRING_SERVICE: &str = "dev.herdr.gpui.ssh";
const LABEL: &str = "OFA SSH host password";

/// Saves `password` for the host `id`.
pub(crate) fn save_password(id: &str, password: &SecretString) -> Result<()> {
    crate::github::save_keyring(KEYRING_SERVICE, LABEL, id, Some(password))
        .map_err(|error| Error::Keyring(Box::new(error)))
}

/// Removes the host `id`'s password, if it has one.
pub(crate) fn forget_password(id: &str) -> Result<()> {
    crate::github::save_keyring(KEYRING_SERVICE, LABEL, id, None)
        .map_err(|error| Error::Keyring(Box::new(error)))
}

/// The host `id`'s saved password; `PasswordMissing` when there is none.
pub(crate) fn read_password(id: &str) -> Result<SecretString> {
    crate::github::read_keyring(KEYRING_SERVICE, id)
        .map_err(|error| Error::Keyring(Box::new(error)))?
        .ok_or(Error::PasswordMissing)
}
