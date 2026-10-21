//! Provider settings saved from Settings in the system keyring, as one entry
//! holding `{provider: {setting: value}}`. The config file and a provider's
//! environment variables both win over it. Every function blocks on the
//! credential store: call them from a worker.

use super::{model::Provider, registry, settings::ProviderSettings};
use crate::github::{Entry, Store, read_entry, save_entry};
use secrecy::{ExposeSecret, SecretString};
use std::collections::BTreeMap;

/// The entry's largest value; far above what every provider's keys need.
const MAX_BYTES: usize = 64 * 1024;

const ENTRY: Entry = Entry {
    service: "dev.herdr.gpui.usage",
    account: "provider-settings",
    label: "OFA usage provider settings",
    file: c"usage-provider-settings",
    validate: |value| {
        if value.expose_secret().len() <= MAX_BYTES {
            Ok(())
        } else {
            Err(Error::TooLarge.into())
        }
    },
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the system keyring is unavailable; set the value in the config file instead")]
    KeyringUnavailable(#[source] Box<crate::Error>),
    #[error("the saved usage settings are too large")]
    TooLarge,
    #[error("{provider} has no setting named {name}")]
    Unknown { provider: String, name: String },
}

// Through the root error's boxed config source, as `herdr_settings` does;
// the root enum is at its file's size limit.
impl From<Error> for crate::Error {
    fn from(source: Error) -> Self {
        Self::ConfigFile {
            uri: None,
            source: Box::new(source),
        }
    }
}

fn unavailable(error: crate::Error) -> Error {
    Error::KeyringUnavailable(Box::new(error))
}

/// Saved values by provider id, then setting name.
#[derive(Default)]
pub(crate) struct Saved(BTreeMap<String, BTreeMap<String, SecretString>>);

impl Saved {
    /// `config` with the saved values of `provider` added under names it does
    /// not set, unless an environment variable the setting reads is set.
    pub(super) fn merged(
        &self,
        provider: Provider,
        config: Option<&ProviderSettings>,
        env: impl Fn(&str) -> bool,
    ) -> Option<ProviderSettings> {
        let saved = self.0.get(provider.id())?;
        let mut merged = config.cloned().unwrap_or_default();
        for setting in provider.service().meta().settings {
            let Some(value) = saved.get(setting.name) else {
                continue;
            };
            if merged.get(setting.name).is_none() && !setting.env.iter().any(|name| env(name)) {
                merged.insert(setting.name, value.clone());
            }
        }
        Some(merged)
    }

    fn to_json(&self) -> SecretString {
        let plain: BTreeMap<&str, BTreeMap<&str, &str>> = self
            .0
            .iter()
            .map(|(provider, values)| {
                let values = values
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.expose_secret()))
                    .collect();
                (provider.as_str(), values)
            })
            .collect();
        SecretString::from(serde_json::to_string(&plain).unwrap_or_default())
    }

    fn from_json(text: &SecretString) -> Self {
        let plain: BTreeMap<String, BTreeMap<String, String>> =
            serde_json::from_str(text.expose_secret()).unwrap_or_default();
        Self(
            plain
                .into_iter()
                .map(|(provider, values)| {
                    let values = values
                        .into_iter()
                        .map(|(name, value)| (name, SecretString::from(value)))
                        .collect();
                    (provider, values)
                })
                .collect(),
        )
    }

    /// Sets or, with `None`, removes one value, for a provider and setting
    /// this build declares.
    pub(crate) fn set(
        &mut self,
        provider: &str,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), Error> {
        let declared = registry::find(provider).is_some_and(|provider| {
            provider
                .service()
                .meta()
                .settings
                .iter()
                .any(|setting| setting.name == name)
        });
        if !declared {
            return Err(Error::Unknown {
                provider: provider.to_owned(),
                name: name.to_owned(),
            });
        }
        match value.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => {
                self.0
                    .entry(provider.to_owned())
                    .or_default()
                    .insert(name.to_owned(), SecretString::from(value));
            }
            None => {
                if let Some(values) = self.0.get_mut(provider) {
                    values.remove(name);
                    if values.is_empty() {
                        self.0.remove(provider);
                    }
                }
            }
        }
        Ok(())
    }
}

/// The names saved, never values, kept beside the app's state so nothing
/// reads the keyring, which may ask to unlock it, until a value is saved.
type Names = std::collections::BTreeSet<(String, String)>;

const NAMES_FILE: &str = "usage-saved-settings.json";

fn names_path() -> Option<std::path::PathBuf> {
    crate::preferences::state_dir().map(|dir| dir.join(NAMES_FILE))
}

fn read_names() -> Names {
    names_path()
        .and_then(|path| crate::state_file::read(&path, 64 * 1024).ok().flatten())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

impl Saved {
    fn names(&self) -> Names {
        self.0
            .iter()
            .flat_map(|(provider, values)| {
                values
                    .keys()
                    .map(move |name| (provider.clone(), name.clone()))
            })
            .collect()
    }
}

/// The saved values; empty when none are saved or no keyring runs. The
/// keyring is read only once a value has been saved from Settings.
pub(crate) fn load() -> Result<Saved, Error> {
    if read_names().is_empty() {
        return Ok(Saved::default());
    }
    read_keyring()
}

fn read_keyring() -> Result<Saved, Error> {
    Ok(read_entry(Store::Keyring, &ENTRY)
        .map_err(unavailable)?
        .map(|text| Saved::from_json(&text))
        .unwrap_or_default())
}

/// Saves `value` for one setting, or removes it with `None`.
pub(crate) fn save(provider: &str, name: &str, value: Option<&str>) -> Result<(), Error> {
    let mut saved = read_keyring()?;
    saved.set(provider, name, value)?;
    let text = (!saved.0.is_empty()).then(|| saved.to_json());
    if text
        .as_ref()
        .is_some_and(|text| text.expose_secret().len() > MAX_BYTES)
    {
        return Err(Error::TooLarge);
    }
    save_entry(Store::Keyring, &ENTRY, text.as_ref()).map_err(unavailable)?;
    if let Some(path) = names_path()
        && let Err(error) = crate::state_file::write(&path, &saved.names())
    {
        tracing::warn!(category = "usage", %error, "could not record saved usage setting names");
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn round_trip(saved: &Saved) -> Saved {
    Saved::from_json(&saved.to_json())
}

/// What Settings shows: which values are saved and which environment
/// variables are set, never a value. Read off the UI thread, without
/// touching the keyring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    /// `(provider, setting)` pairs saved in the keyring.
    pub(crate) saved: Names,
    /// Environment variables a provider setting reads that are set.
    pub(crate) env: std::collections::BTreeSet<&'static str>,
}

pub(crate) fn status() -> Status {
    Status {
        saved: read_names(),
        env: registry::all()
            .flat_map(|provider| provider.service().meta().settings)
            .flat_map(|setting| setting.env.iter().copied())
            .filter(|name| std::env::var(name).is_ok_and(|value| !value.trim().is_empty()))
            .collect(),
    }
}

/// Each provider with settings to set: its id, name, and settings.
pub(crate) fn configurable() -> impl Iterator<
    Item = (
        &'static str,
        &'static str,
        &'static [super::service::Setting],
    ),
> {
    registry::all().filter_map(|provider| {
        let meta = provider.service().meta();
        (!meta.settings.is_empty()).then_some((meta.id, meta.name, meta.settings))
    })
}
