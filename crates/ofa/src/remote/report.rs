//! What `ofa remote status` says, read from the settings file and the file of
//! paired phones, so it works whether or not OFA runs. It never includes a
//! pairing code or a token.
use super::{config::Settings, devices::Store, pump};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) allow_approve: bool,
    pub(crate) devices: usize,
    /// Each paired phone by name and the day it paired, never its token.
    pub(crate) phones: Vec<Phone>,
    pub(crate) enabled: bool,
    /// The settings file, when its place is known.
    pub(crate) file: Option<String>,
    /// Why the settings are not usable, when they are not.
    pub(crate) problem: Option<String>,
    pub(crate) url: Option<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Phone {
    pub(crate) id: String,
    pub(crate) name: String,
    /// Unix seconds when it paired.
    pub(crate) paired: i64,
}

impl Report {
    /// Reads the files in their usual places. Blocks.
    pub(crate) fn read() -> Self {
        Self::from(
            pump::settings_path().as_deref(),
            crate::preferences::state_dir(),
        )
    }

    pub(super) fn from(settings: Option<&Path>, state: Option<std::path::PathBuf>) -> Self {
        let loaded = match settings {
            Some(path) => Settings::load(path),
            None => Ok(Settings::default()),
        };
        let phones: Vec<Phone> = Store::open(state)
            .devices()
            .into_iter()
            .map(|device| Phone {
                id: device.id,
                name: device.name,
                paired: device.created,
            })
            .collect();
        let devices = phones.len();
        let file = settings.map(|path| path.display().to_string());
        match loaded {
            Ok(settings) => Self {
                allow_approve: settings.allow_approve,
                devices,
                phones,
                enabled: settings.enabled,
                file,
                problem: None,
                url: settings.enabled.then(|| pump::url(settings.address())),
            },
            Err(error) => Self {
                allow_approve: false,
                devices,
                phones,
                enabled: false,
                file,
                problem: Some(describe_error(&error)),
                url: None,
            },
        }
    }

    pub(crate) fn describe(&self) -> String {
        let mut lines = Vec::new();
        match (&self.problem, &self.url) {
            (Some(problem), _) => lines.push(format!("Remote control is off: {problem}")),
            (None, Some(url)) => {
                lines.push(format!(
                    "Remote control is on; OFA listens on {url} once it runs"
                ));
                lines.push(format!(
                    "A phone {} approve proposals",
                    if self.allow_approve { "may" } else { "may not" }
                ));
            }
            (None, None) => lines.push("Remote control is off".to_owned()),
        }
        lines.push(format!("Paired phones: {}", self.devices));
        for phone in &self.phones {
            lines.push(format!("  {} ({})", phone.name, phone.id));
        }
        if let Some(file) = &self.file {
            lines.push(format!("Settings: {file}"));
        }
        lines.join("\n")
    }
}

/// An error and its causes, for one line.
fn describe_error(error: &super::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string().replace('\n', " "));
        source = cause.source();
    }
    text
}
