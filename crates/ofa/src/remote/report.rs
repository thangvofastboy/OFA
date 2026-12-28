//! What `ofa remote status` says, read from the settings file and the file of
//! paired phones, so it works whether or not OFA runs. It never includes a
//! pairing code or a token.
use super::{
    config::Settings,
    devices::{Kind, Store},
    peer_consent::PeerListener,
    pump,
};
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
    /// Whether the peer link is on in the file (it serves once confirmed).
    pub(crate) peer_link: bool,
    /// The peer link's public key, hex, which a controlling computer pins
    /// before pairing; none before the link is confirmed. Never the secret.
    pub(crate) peer_key: Option<String>,
    /// What the running app's peer listener is doing; none when OFA does not
    /// run, as the files cannot say.
    pub(crate) peer_listener: Option<PeerListener>,
    /// The peer listener's port, which a controlling computer forwards to.
    pub(crate) peer_port: Option<u16>,
    /// Why the settings are not usable, when they are not.
    pub(crate) problem: Option<String>,
    pub(crate) url: Option<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Phone {
    pub(crate) approved: bool,
    pub(crate) id: String,
    pub(crate) kind: Kind,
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
        let peer_key = state.as_deref().and_then(super::peer_identity::public);
        let phones: Vec<Phone> = Store::open(state)
            .devices()
            .into_iter()
            .map(|device| Phone {
                approved: device.approved,
                id: device.id,
                kind: device.kind,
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
                peer_key: settings.peer_link.then_some(peer_key).flatten(),
                peer_link: settings.peer_link,
                peer_listener: None,
                peer_port: settings.peer_address().map(|address| address.port()),
                problem: None,
                url: settings.enabled.then(|| pump::url(settings.address())),
            },
            Err(error) => Self {
                allow_approve: false,
                devices,
                phones,
                enabled: false,
                file,
                peer_key: None,
                peer_link: false,
                peer_listener: None,
                peer_port: None,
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
        match (self.peer_listener, self.peer_link, self.peer_port) {
            // Off with the file's link off is the usual case: nothing to say.
            (Some(PeerListener::Off), false, _) => {}
            (Some(state), ..) => lines.push(state.describe()),
            (None, true, Some(port)) => lines.push(format!(
                "A peer computer may connect on 127.0.0.1:{port} once confirmed in Settings on this computer"
            )),
            _ => {}
        }
        lines.push(format!("Paired devices: {}", self.devices));
        for phone in &self.phones {
            let kind = match phone.kind {
                Kind::Phone => "phone",
                Kind::Peer => "computer",
            };
            let approval = if phone.approved { "" } else { ", not approved" };
            lines.push(format!("  {} ({}, {kind}{approval})", phone.name, phone.id));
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
