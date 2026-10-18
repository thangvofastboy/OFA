//! Why scanning transcripts or pricing their tokens failed. The variants keep
//! their sources so the display boundary can show the whole chain.
use std::{io, path::PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The bundled price list is invalid")]
    BundledPricing(#[source] toml::de::Error),
    #[error("Could not encode a transcript's scan state")]
    EncodeState(#[source] serde_json::Error),
    #[error("The cost ledger failed")]
    Ledger(#[from] crate::ledger::Error),
    #[error("The price of {model} in {} is not a finite, non-negative amount", path.display())]
    Price { path: PathBuf, model: String },
    #[error("Could not parse the price list at {}", path.display())]
    Pricing {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("The price list at {} is larger than {limit} bytes", path.display())]
    PricingTooLarge { path: PathBuf, limit: u64 },
    #[error("Could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not read the agent transcripts on {host}")]
    Remote {
        host: String,
        #[source]
        source: herdr_client::Error,
    },
    #[error("{host} answered the transcript read with output OFA does not understand")]
    RemoteOutput { host: String },
    #[error("Could not start the cost scanner")]
    Worker(#[source] io::Error),
    // keep-sorted end
}
