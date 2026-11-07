//! The connections' passwords, in one system keyring entry holding a JSON map
//! from connection id to password, so `databases.toml` never holds one and
//! no per-connection keyring item has to be named at runtime. Without a
//! keyring a password is refused, never written to a file. Every function
//! here blocks on the credential store: call them from a worker.

use super::{Error, Result};
use crate::github::{Entry, Store, read_entry, save_entry};
use secrecy::{ExposeSecret, SecretString};
use std::collections::BTreeMap;

/// The most a password map may hold, so a damaged entry is never read whole;
/// room for every connection with a long password.
const MAX_MAP: usize = 512 * 1024;
/// The longest password kept.
const MAX_PASSWORD: usize = 1024;

const ENTRY: Entry = Entry {
    service: "dev.herdr.gpui.databases",
    account: "passwords",
    label: "OFA database passwords",
    file: c"database-passwords",
    validate: |value| {
        if parse(value.expose_secret()).is_some() {
            Ok(())
        } else {
            Err(Error::Invalid { field: "password" }.into())
        }
    },
};

/// The map in `text`, or `None` when it is too large or not a map of strings.
fn parse(text: &str) -> Option<BTreeMap<String, String>> {
    if text.len() > MAX_MAP {
        return None;
    }
    serde_json::from_str(text).ok()
}

fn unavailable(error: crate::Error) -> Error {
    Error::KeyringUnavailable(Box::new(error))
}

/// Every saved password, by connection id; empty when none is saved or no
/// keyring runs.
pub(crate) fn load() -> Result<BTreeMap<String, String>> {
    let Some(saved) = read_entry(Store::Keyring, &ENTRY).map_err(unavailable)? else {
        return Ok(BTreeMap::new());
    };
    let text = saved.expose_secret();
    if text.len() > MAX_MAP {
        return Err(Error::Invalid { field: "password" });
    }
    serde_json::from_str(text).map_err(Error::Passwords)
}

/// The password saved for connection `id`, if any.
pub(crate) fn get(id: &str) -> Result<Option<String>> {
    Ok(load()?.remove(id))
}

/// Saves `password` for connection `id`, or removes it with `None` or an
/// empty one. The rest of the map is kept as it was.
pub(crate) fn set(id: &str, password: Option<&str>) -> Result<()> {
    // A map that cannot be read holds nothing usable; starting over lets a
    // password be saved again rather than every save failing.
    let mut map = match load() {
        Ok(map) => map,
        Err(Error::Passwords(_) | Error::Invalid { .. }) => BTreeMap::new(),
        Err(error) => return Err(error),
    };
    match password.filter(|password| !password.is_empty()) {
        Some(password) => {
            if password.len() > MAX_PASSWORD || password.chars().any(char::is_control) {
                return Err(Error::Invalid { field: "password" });
            }
            map.insert(id.to_owned(), password.to_owned());
        }
        None => {
            if map.remove(id).is_none() {
                return Ok(());
            }
        }
    }
    let text = serde_json::to_string(&map).map_err(Error::Passwords)?;
    let value = (!map.is_empty()).then(|| SecretString::from(text));
    save_entry(Store::Keyring, &ENTRY, value.as_ref()).map_err(unavailable)
}
