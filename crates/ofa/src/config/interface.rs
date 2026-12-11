//! The window's look, and whether Claude Code panes open as a chat.

use serde::Deserialize;

/// The window's look: as a terminal multiplexer, as a chat app, or as an app
/// whose agents keep their terminals.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Interface {
    /// Agents as their terminals, and the chrome in the terminal's style:
    /// monospace labels and tabs as cells in a row.
    #[default]
    Terminal,
    /// Claude Code agents as a conversation with a box to write in, and the
    /// chrome as an app draws it: the interface font, and rounded tabs.
    /// Agents the app cannot read show their terminal. Shown as "Chat".
    App,
    /// The app's chrome with agents as their terminals; a button over a
    /// Claude Code terminal shows it as a chat.
    Ide,
}

impl Interface {
    /// The interface the quick switch goes to from this one.
    pub(crate) fn other(self) -> Self {
        match self {
            Self::Terminal => Self::App,
            Self::App => Self::Ide,
            Self::Ide => Self::Terminal,
        }
    }

    /// Whether the chrome is drawn as an app (and chats can show at all).
    pub(crate) fn is_app(self) -> bool {
        matches!(self, Self::App | Self::Ide)
    }

    /// Whether a Claude Code pane opens as a chat until switched by hand.
    pub(crate) fn chat_by_default(self) -> bool {
        self == Self::App
    }
}
