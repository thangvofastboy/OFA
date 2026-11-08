//! Grafana, read through its HTTP API with a service-account token: the
//! alerts firing now and a dashboard search. The token comes from
//! `GRAFANA_TOKEN` or the system keyring and goes only to the configured
//! origin; redirects are refused, so the token never follows one elsewhere.
//! Every call blocks: call it from a worker.

mod http;
mod parse;
mod secret;

pub(crate) use http::{alerts, search};
pub(crate) use parse::{Alert, Dashboard};
pub(crate) use secret::{TokenStatus, clear, save, status, token};

#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Grafana's answer was not understood")]
    Answer(#[source] serde_json::Error),
    #[error("the Grafana token has characters a request cannot carry")]
    InvalidToken,
    #[error("the Grafana URL cannot be used for a request")]
    InvalidUrl,
    #[error("the Grafana token could not be read from the keyring")]
    Keyring(#[source] Box<crate::Error>),
    #[error("no Grafana token: set GRAFANA_TOKEN or save one in Settings > Integrations")]
    NoToken,
    #[error("set the Grafana URL under Settings > Integrations")]
    NoUrl,
    #[error("Grafana answered with {0}")]
    Status(u16),
    #[error("Grafana did not answer in time")]
    TimedOut,
    #[error("Grafana's answer is too large to read")]
    TooLarge,
    #[error("could not reach Grafana")]
    Unreachable(#[source] ureq::Error),
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;
