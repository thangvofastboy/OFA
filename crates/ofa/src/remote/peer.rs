//! The controlling side of the peer link: the computers this one paired
//! with (`store`), how it reaches and proves them (`link`), and the terminal
//! secrets given this session (`secret`).
mod error;
pub(crate) mod link;
pub(crate) mod run;
pub(crate) mod secret;
pub(crate) mod source;
pub(crate) mod store;

pub use error::{Error, Result};

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests;
