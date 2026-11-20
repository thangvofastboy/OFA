use std::io;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Discord closed the connection")]
    Closed,
    #[error("could not reach Discord")]
    Connect(#[source] io::Error),
    #[error("not a Discord bot token")]
    InvalidToken,
    #[error("the app's config folder could not be located")]
    NoSettingsFolder,
    #[error("the system keyring is unavailable")]
    KeyringUnavailable(#[source] Box<crate::Error>),
    #[error("A Discord channel id is digits only. Copy it with Developer Mode on.")]
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket links
    InvalidChannel,
    #[error("a Discord user id is digits only, 15 to 25 of them")]
    InvalidUser,
    #[error("OFA has no state from the daemon yet.")]
    LinkNoState,
    #[error(
        "The Discord link is not running: enable it and save a token first (`ofa discord status`)."
    )]
    LinkNotRunning,
    #[error(
        "The agent's session changed while the question was open; run `ofa discord link` again."
    )]
    LinkStale,
    #[error("Run this inside an agent's pane.")]
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    NotAgentPane,
    #[error("At most {max} tabs can be linked.")]
    TooManyLinks { max: usize },
    #[error("the Discord settings file could not be read")]
    Settings(#[source] Box<crate::Error>),
    #[error("the Discord settings file is not valid")]
    SettingsParse(#[source] toml::de::Error),
    #[error("the Discord settings file could not be written")]
    SettingsWrite(#[source] io::Error),
    #[error("no more than {max} users may be allowed")]
    TooManyUsers { max: usize },
    #[error("Discord sent something unexpected")]
    Protocol,
    #[error("Discord asked the bot to reconnect")]
    Reconnect,
    #[error("Discord refused the bot (close code {code}); check the token and intents")]
    Rejected { code: u16 },
    #[error("Discord refused the request (HTTP {status})")]
    Status { status: u16 },
    #[error("the secure connection to Discord failed")]
    Tls(#[source] rustls::Error),
    #[error("the Discord request failed")]
    Request(#[source] Box<ureq::Error>),
    #[error("the Discord socket failed")]
    Socket(#[source] Box<tungstenite::Error>),
}

impl From<tungstenite::Error> for Error {
    fn from(error: tungstenite::Error) -> Self {
        Self::Socket(Box::new(error))
    }
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        Self::Request(Box::new(error))
    }
}

/// Whether `error` is only a read that timed out, which a poll loop expects.
pub(super) fn is_timeout(error: &tungstenite::Error) -> bool {
    matches!(
        error,
        tungstenite::Error::Io(source)
            if matches!(source.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
    )
}
