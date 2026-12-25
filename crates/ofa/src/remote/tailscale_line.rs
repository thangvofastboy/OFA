//! The Tailscale line under the network choice in the remote-control window:
//! where the local Tailscale stands and what the user can do about it. OFA
//! never runs these commands; it only opens fixed web pages and copies a
//! command for the user to run.
use crate::{i18n::trk, tailscale::State};

const DOWNLOAD_PAGE: &str = "https://tailscale.com/download";
const ADMIN_CONSOLE: &str = "https://login.tailscale.com/admin/machines";
const START_SERVICE: &str = "sudo systemctl enable --now tailscaled";
const TURN_ON: &str = "sudo tailscale up";

/// Whether this system takes the copyable Linux commands or points at the
/// Tailscale app instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Platform {
    Linux,
    Other,
}

impl Platform {
    pub(super) fn current() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }
}

/// What a button next to the line does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Action {
    /// Opens a web page in the browser.
    Open { label: &'static str, url: String },
    /// Shows a command with a button that copies it.
    Copy { command: &'static str },
}

/// The line's English text (translated when drawn), an optional hint after
/// it, and its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) text: &'static str,
    pub(super) hint: Option<&'static str>,
    pub(super) actions: Vec<Action>,
}

impl Line {
    fn new(text: &'static str) -> Self {
        Self {
            text,
            hint: None,
            actions: Vec::new(),
        }
    }

    fn hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }

    fn action(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    /// The Linux command, or the hint that points at the Tailscale app.
    fn fix(self, platform: Platform, command: &'static str, app_hint: &'static str) -> Self {
        match platform {
            Platform::Linux => self.action(Action::Copy { command }),
            Platform::Other => self.hint(app_hint),
        }
    }
}

/// The line for `state`, given whether the interfaces showed a Tailscale
/// address. A probe that failed (no CLI found, no status, unreadable) never
/// contradicts a found address; a definite state always shows.
pub(super) fn line(state: &State, address_found: bool, platform: Platform) -> Line {
    let probe_failed = matches!(
        state,
        State::NotInstalled | State::NotRunning | State::Unknown
    );
    if address_found && (probe_failed || *state == State::Running) {
        return Line::new(trk("Tailscale is on."));
    }
    match state {
        State::NotInstalled => Line::new(trk("Tailscale is not installed on this machine."))
            .action(Action::Open {
                label: trk("Download Tailscale"),
                url: DOWNLOAD_PAGE.to_owned(),
            }),
        State::NotRunning => Line::new(trk(
            "Tailscale is installed but its service is not running.",
        ))
        .fix(platform, START_SERVICE, trk("Open the Tailscale app.")),
        State::Unknown => Line::new(trk("Tailscale's status could not be read.")),
        State::Off => Line::new(trk("Tailscale is switched off.")).fix(
            platform,
            TURN_ON,
            trk("Turn it on in the Tailscale app."),
        ),
        State::SignedOut { sign_in } => {
            let line = Line::new(trk("Tailscale is signed out.")).fix(
                platform,
                TURN_ON,
                trk("Sign in from the Tailscale app."),
            );
            match sign_in {
                Some(url) => line.action(Action::Open {
                    label: trk("Open sign-in page"),
                    url: url.clone(),
                }),
                None => line,
            }
        }
        State::AwaitingApproval => Line::new(trk(
            "This machine is waiting for approval in the Tailscale admin console.",
        ))
        .action(Action::Open {
            label: trk("Open admin console"),
            url: ADMIN_CONSOLE.to_owned(),
        }),
        State::Starting => Line::new(trk("Tailscale is connecting…")),
        State::Running => Line::new(trk(
            "Tailscale is on, but this machine has no Tailscale network interface, so a phone cannot reach OFA through it.",
        )),
    }
}
