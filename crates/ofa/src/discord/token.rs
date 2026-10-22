//! The bot token saved in the system keyring. Every function blocks on the
//! credential store: call them from a worker.

use super::Error;
use crate::github::{Entry, Store, read_entry, save_entry};
use secrecy::{ExposeSecret, SecretString};

const ENTRY: Entry = Entry {
    service: "dev.herdr.gpui.discord",
    account: "bot-token",
    label: "OFA Discord bot token",
    file: c"discord-bot-token",
    validate: |value| {
        if valid(value.expose_secret()) {
            Ok(())
        } else {
            Err(Error::InvalidToken.into())
        }
    },
};

/// Whether `token` has the shape of a bot token: three dot-separated parts of
/// URL-safe characters. A shape check only; Discord decides whether it works.
pub(super) fn valid(token: &str) -> bool {
    let parts: Vec<&str> = token.split('.').collect();
    (50..=120).contains(&token.len())
        && parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        })
}

fn unavailable(error: crate::Error) -> Error {
    Error::KeyringUnavailable(Box::new(error))
}

/// The saved token, or `None` when none is saved.
pub(crate) fn load() -> Result<Option<SecretString>, Error> {
    read_entry(Store::Keyring, &ENTRY).map_err(unavailable)
}

/// Saves `token` after checking its shape.
pub(crate) fn save(token: &str) -> Result<(), Error> {
    let token = token.trim();
    if !valid(token) {
        return Err(Error::InvalidToken);
    }
    save_entry(Store::Keyring, &ENTRY, Some(&SecretString::from(token))).map_err(unavailable)
}

/// Removes the saved token. Removing when none is saved succeeds.
pub(crate) fn clear() -> Result<(), Error> {
    save_entry(Store::Keyring, &ENTRY, None).map_err(unavailable)
}
