//! `[grafana]`: where the Grafana tab reads alerts and dashboards. The token
//! is not here: it comes from `GRAFANA_TOKEN` or the system keyring, and is
//! sent only to this URL's origin.
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Grafana {
    /// The Grafana server, such as `https://grafana.example.com`. Empty turns
    /// the tab off.
    pub url: String,
}

/// The longest URL taken.
pub(crate) const MAX_URL: usize = 2048;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("the Grafana URL must be https://, or http:// only for localhost")]
    Insecure,
    #[error("the Grafana URL is not a plain address of a server")]
    Invalid,
    // keep-sorted end
}

impl Grafana {
    /// Checks the URL: an absolute https address, or http for localhost only,
    /// with no user name or password in it and nothing after the origin but
    /// an optional path. Empty is fine: the tab is off.
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.url.is_empty() {
            return Ok(());
        }
        parse(&self.url).map(drop)
    }
}

/// `text` as an https address, or http for localhost, with no credentials,
/// no query and no fragment, at most [`MAX_URL`] bytes. The scheme is checked
/// here, not only at load, as the token goes wherever this points.
pub(crate) fn parse(text: &str) -> Result<url::Url, Error> {
    if text.len() > MAX_URL {
        return Err(Error::Invalid);
    }
    let url = url::Url::parse(text).map_err(|_| Error::Invalid)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::Invalid);
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Error::Invalid);
    }
    match (url.scheme(), url.host_str()) {
        ("https", Some(_)) | ("http", Some("localhost" | "127.0.0.1" | "[::1]")) => Ok(url),
        ("http", Some(_)) => Err(Error::Insecure),
        _ => Err(Error::Invalid),
    }
}

#[cfg(test)]
mod tests;
