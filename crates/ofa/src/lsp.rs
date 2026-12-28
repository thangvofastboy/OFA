//! Language servers for code tabs: diagnostics as you type, go to a
//! definition, completion, and formatting, from the server each language
//! has installed (`rust-analyzer`, `gopls`, `typescript-language-server`,
//! and others; see [`servers`]). Each server runs as its own process,
//! talked to over its standard input and output, so OFA stays as light
//! as before for a language with no server, and a server's memory is its
//! own. Nothing here blocks the UI thread: messages cross bounded queues
//! that the window drains on its tick.

mod connection;
mod error;
mod features;
mod manager;
mod protocol;
mod results;
mod servers;
mod session;
pub(crate) mod transport;

pub use error::Error;
pub(crate) use manager::Lsp;
pub(crate) use protocol::{Completion, Diagnostic, Severity};
pub(crate) use results::{Location, Signature};
pub(crate) use servers::commands as server_commands;
