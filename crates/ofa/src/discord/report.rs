//! What the Settings page shows of the link: whether a token is saved, and
//! the settings file. Read off the UI thread: it touches the keyring.
use super::{Error, Settings, token};

/// Whether the bot token can be found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Token {
    Saved,
    #[default]
    Missing,
    /// The system keyring could not be read.
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) token: Token,
    pub(crate) settings: Settings,
    /// Why the settings file could not be read, when it could not. The page
    /// then leaves its controls off, so a save cannot replace a file being fixed.
    pub(crate) problem: Option<String>,
}

pub(crate) fn report() -> Report {
    let (settings, problem) = match Settings::path().and_then(|path| Settings::load(&path)) {
        Ok(settings) => (settings, None),
        Err(error) => (Settings::default(), Some(error.to_string())),
    };
    let token = match token::load() {
        Ok(Some(_)) => Token::Saved,
        Ok(None) => Token::Missing,
        Err(_) => Token::Unavailable,
    };
    Report {
        token,
        settings,
        problem,
    }
}

/// Reads the settings file, applies `change`, and writes it back.
pub(crate) fn update_settings(
    change: impl FnOnce(&mut Settings) -> Result<(), Error>,
) -> Result<(), Error> {
    let path = Settings::path()?;
    let mut settings = Settings::load(&path)?;
    change(&mut settings)?;
    settings.save(&path)
}
