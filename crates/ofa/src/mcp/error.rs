// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-mcp/src/error.rs
// and crates/sheprd-gpui/src/mcp/error.rs. Changes: the two enums are one.
//! Why `ofa mcp` stopped serving, or refused a tool's arguments. A malformed
//! or refused message is not one of them: the client gets a JSON-RPC error
//! and the server goes on.

use std::io;

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("{name} must be one of: {choices}")]
    Choice {
        name: &'static str,
        choices: &'static str,
    },
    #[error("Could not encode an MCP message: {0}")]
    Encode(#[source] serde_json::Error),
    #[error("Could not tell where this ofa executable is")]
    Executable,
    #[error("{name} is required")]
    Missing { name: &'static str },
    #[error("The MCP server is off; turn on MCP server in OFA's Settings > General")]
    Off,
    #[error("{name} must be from {min} to {max}")]
    Range {
        name: &'static str,
        min: u64,
        max: u64,
    },
    #[error("Could not read MCP input: {0}")]
    Read(#[source] io::Error),
    #[error("The MCP input reader stopped unexpectedly")]
    ReaderPanicked,
    #[error("`ofa mcp` serves only when an MCP client starts it")]
    ServeOnly,
    #[error("Could not start the MCP input reader: {0}")]
    Spawn(#[source] io::Error),
    #[error("{name} must be at most {max} bytes")]
    TooLong { name: &'static str, max: usize },
    #[error("{name} must be {expected}")]
    Type {
        name: &'static str,
        expected: &'static str,
    },
    #[error("This tool takes no argument named {name}")]
    Unknown { name: String },
    #[error("Could not write MCP output: {0}")]
    Write(#[source] io::Error),
    // keep-sorted end
}
