//! Saved SSH hosts, each opened as a Herdr tab running `ssh`. The list is a
//! JSON file in the state directory; a host's password is in the system
//! keyring and never in that file.
mod command;
mod model;
mod secret;
mod store;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use command::{Launch, launch_for};
pub(crate) use model::{Auth, Host, new_id};
pub(crate) use secret::{forget_password, read_password, save_password};
pub(crate) use store::{load, save, state_path};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{field} is not valid")]
    Invalid { field: &'static str },
    #[error("the SSH host list could not be {action}: {path}")]
    Io {
        action: &'static str,
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the SSH host list is damaged")]
    Json(#[source] serde_json::Error),
    #[error("this host needs its password saved first")]
    PasswordMissing,
    #[error("the password could not be read or saved in the keyring")]
    Keyring(#[source] Box<crate::Error>),
    #[error("saved passwords need a Unix-like system")]
    PasswordUnsupported,
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;
