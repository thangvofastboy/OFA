//! Read-only previews of agents' screens for the agents grid: one bounded
//! request of the daemon's JSON API per pane, clipped to a few rows and cached
//! briefly. Every read blocks, so callers run it off the UI thread.
//!
//! On Windows the API is a named pipe: a read honours its deadline, but a write
//! cannot be bounded, and the socket tests run on Unix only.
mod api;
mod cache;
mod clip;
mod due;
mod read;

pub use api::{Error, Malformed, Result};
pub(crate) use api::{api_socket, call};
// T2 (phone route) and T3 (desktop grid) name these.
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use self::{
    api::Reason,
    cache::{Cache, Key},
    clip::Peek,
    due::Due,
};
#[cfg_attr(not(all(test, unix)), allow(unused_imports))]
pub(crate) use read::read;

#[cfg(test)]
mod tests;
