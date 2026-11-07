//! The Grafana service-account token: `GRAFANA_TOKEN` when set, else the
//! system keyring. Every function here may block on the credential store.

use super::{Error, Error::NoToken, Result};
use crate::github::{Entry, Store, read_entry, save_entry};
use secrecy::{ExposeSecret, SecretString};

const SERVICE: &str = "dev.herdr.gpui.grafana";
const ACCOUNT: &str = "service-account-token";

const ENTRY: Entry = Entry {
    service: SERVICE,
    account: ACCOUNT,
    label: "OFA Grafana service-account token",
    file: c"grafana-token",
    validate: |value| {
        if valid(value.expose_secret()) {
            Ok(())
        } else {
            Err(NoToken.into())
        }
    },
};

/// Whether `token` looks like a Grafana service-account token: printable,
/// no spaces, a sane length.
pub(crate) fn valid(token: &str) -> bool {
    (16..=512).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

/// Where the token comes from, for the Settings row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum TokenStatus {
    FromEnvironment,
    Saved,
    #[default]
    Missing,
    /// `GRAFANA_TOKEN` is set but is not a token; it is ignored.
    EnvironmentInvalid,
    Unavailable(String),
}

/// The token in use: the environment's when valid, else the saved one.
pub(crate) fn token() -> Result<SecretString> {
    if let Ok(value) = std::env::var("GRAFANA_TOKEN")
        && valid(&value)
    {
        return Ok(SecretString::from(value));
    }
    read_entry(Store::Keyring, &ENTRY)
        .map_err(|error| Error::Keyring(Box::new(error)))?
        .ok_or(NoToken)
}

pub(crate) fn status() -> TokenStatus {
    if let Ok(value) = std::env::var("GRAFANA_TOKEN") {
        return match valid(&value) {
            true => TokenStatus::FromEnvironment,
            false => TokenStatus::EnvironmentInvalid,
        };
    }
    match read_entry(Store::Keyring, &ENTRY) {
        Ok(Some(_)) => TokenStatus::Saved,
        Ok(None) => TokenStatus::Missing,
        Err(error) => TokenStatus::Unavailable(error.to_string()),
    }
}

/// Saves `token` after its shape check.
pub(crate) fn save(token: &str) -> Result<()> {
    if !valid(token) {
        return Err(NoToken);
    }
    let token = SecretString::from(token.to_owned());
    save_entry(Store::Keyring, &ENTRY, Some(&token))
        .map_err(|error| Error::Keyring(Box::new(error)))
}

pub(crate) fn clear() -> Result<()> {
    save_entry(Store::Keyring, &ENTRY, None).map_err(|error| Error::Keyring(Box::new(error)))
}
