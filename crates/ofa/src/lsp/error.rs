//! Why a language server could not be used.
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not start the language server {command}")]
    Spawn {
        command: String,
        #[source]
        source: std::io::Error,
    },
    #[error("The language server sent a message without a valid Content-Length header")]
    Header,
    #[error("The language server sent a message larger than {limit} bytes")]
    TooLarge { limit: usize },
    #[error("The language server sent a message that is not JSON")]
    Json(#[source] serde_json::Error),
    #[error("Could not talk to the language server")]
    Io(#[source] std::io::Error),
    #[error("The language server stopped")]
    Stopped,
    #[error("The language server is too busy to take more requests")]
    Busy,
    #[error("{} is not a file path a language server can name", .0.display())]
    Path(PathBuf),
}
