//! Why a ledger operation failed. The variants keep their sources so the
//! display boundary can show the whole chain.
use std::{io, path::PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Could not decode the ledger's {column}")]
    Json {
        column: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("The ledger at {} has schema {found}; this build knows {known}", path.display())]
    NewerSchema {
        path: PathBuf,
        found: i64,
        known: i64,
    },
    #[error("OFA has no state directory for its ledger")]
    NoStateDirectory,
    #[error("A timeline entry's payload is {size} bytes; at most {limit} are kept")]
    PayloadTooLarge { size: usize, limit: usize },
    #[error("Could not create the ledger at {}", path.display())]
    Prepare {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Review(#[from] super::review::Error),
    #[error("The ledger database failed")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Tasks(#[from] super::tasks::Error),
    #[error("The ledger records an unknown {column} {value:?}")]
    Unknown { column: &'static str, value: String },
    #[error("Could not start the ledger worker")]
    Worker(#[source] io::Error),
    // keep-sorted end
}
