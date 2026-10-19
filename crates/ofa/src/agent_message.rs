//! A message one agent asks OFA to type into another agent's pane. It is
//! typed only after the user confirms it in the app's own dialog: another
//! agent's words are untrusted input to this one.
pub(crate) mod allow;
pub(crate) mod log;

use crate::notifications::{safe_text, unsafe_char};
use herdr_client::protocol::{ClientPaneInputEvent, ClientShellAgent, ClientShellSnapshot};

/// The longest message, in characters, after control characters are dropped.
pub(crate) const MAX_CHARS: usize = 500;
const LABEL_CHARS: usize = 60;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("The message is empty")]
    Empty,
    #[error("The message is longer than {max} characters")]
    TooLong { max: usize },
    #[error("No agent runs in pane {pane}")]
    NoAgent { pane: String },
    #[error("An agent cannot message itself")]
    ToSelf,
}

/// One message waiting for the user, aimed at one pane of one daemon boot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentMessage {
    boot: String,
    pane: String,
    from_pane: Option<String>,
    pub(crate) from: Option<String>,
    pub(crate) to: String,
    pub(crate) text: String,
    pub(crate) error: Option<String>,
    /// Whether confirming also allows this sender to message this agent
    /// unasked for an hour.
    pub(crate) allow_hour: bool,
}

impl AgentMessage {
    /// Checks the request against what the daemon shows: `to` must be an
    /// agent's pane, and not the sender's own.
    pub(crate) fn new(
        snapshot: &ClientShellSnapshot,
        sender: Option<&str>,
        to: &str,
        text: &str,
    ) -> Result<Self, Error> {
        if text.chars().count() > MAX_CHARS * 4 {
            return Err(Error::TooLong { max: MAX_CHARS });
        }
        // One line, so the Enter that follows submits exactly this message.
        let text = text
            .chars()
            .map(|c| if unsafe_char(c) { ' ' } else { c })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            return Err(Error::Empty);
        }
        if text.chars().count() > MAX_CHARS {
            return Err(Error::TooLong { max: MAX_CHARS });
        }
        if sender == Some(to) {
            return Err(Error::ToSelf);
        }
        let target = agent(snapshot, to)?;
        Ok(Self {
            boot: snapshot.boot_id.clone(),
            pane: target.pane_id.clone(),
            from_pane: sender
                .and_then(|pane| agent(snapshot, pane).ok())
                .map(|agent| agent.pane_id.clone()),
            from: sender
                .and_then(|pane| agent(snapshot, pane).ok())
                .map(label),
            to: label(target),
            text,
            error: None,
            allow_hour: false,
        })
    }

    /// Whether the target is still the same agent of the same boot.
    pub(crate) fn check(&self, snapshot: &ClientShellSnapshot) -> Result<(), Error> {
        if snapshot.boot_id != self.boot {
            return Err(Error::NoAgent {
                pane: self.pane.clone(),
            });
        }
        agent(snapshot, &self.pane).map(|_| ())
    }

    pub(crate) fn pane(&self) -> &str {
        &self.pane
    }

    /// The sender's pane, when it is an agent of this boot.
    pub(crate) fn sender_pane(&self) -> Option<&str> {
        self.from_pane.as_deref()
    }

    pub(crate) fn boot(&self) -> &str {
        &self.boot
    }

    /// What the log keeps of this message and what became of it.
    pub(crate) fn entry(&self, outcome: log::Outcome, note: Option<String>) -> log::Entry {
        log::Entry::new(self.from.as_deref(), &self.to, &self.text, outcome, note)
    }

    /// The text, named for its sender so the receiving agent knows it is not
    /// the user's, then Enter.
    pub(crate) fn input(&self) -> [ClientPaneInputEvent; 2] {
        let from = self.from.as_deref().unwrap_or("another agent");
        [
            ClientPaneInputEvent::TextCommit(format!("[message from {from}] {}", self.text)),
            crate::menu::enter_key(),
        ]
    }
}

fn agent<'a>(snapshot: &'a ClientShellSnapshot, pane: &str) -> Result<&'a ClientShellAgent, Error> {
    snapshot
        .agents
        .iter()
        .find(|agent| agent.pane_id == pane)
        .ok_or_else(|| Error::NoAgent {
            pane: safe_text(pane, LABEL_CHARS),
        })
}

fn label(agent: &ClientShellAgent) -> String {
    let name = agent
        .name
        .as_deref()
        .or(agent.display_agent.as_deref())
        .or(agent.agent.as_deref())
        .unwrap_or(&agent.pane_id);
    safe_text(name, LABEL_CHARS)
}

#[cfg(test)]
mod tests;
