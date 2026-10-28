//! Why a code tab cannot show its file.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("A code tab must name an absolute file path without control characters")]
    InvalidFile,
    #[error("Only a file in a folder can be blamed")]
    NotBlamed,
    #[error("This file is missing, larger than 1 MiB, or not UTF-8 text")]
    Unreadable,
}
