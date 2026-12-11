//! `mcp`: OFA as a Model Context Protocol server, which an MCP client
//! starts as `ofa mcp`, and the setup to paste into such a client.
use super::{Args, CliError, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpCommand {
    /// Serve MCP on standard input and output, as an MCP client starts it.
    Serve,
    /// What to paste into `client`, or into each client OFA knows.
    Config { client: Option<McpClient> },
}

/// An MCP client `ofa mcp config` prints the setup of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpClient {
    // keep-sorted start
    ClaudeCode,
    ClaudeDesktop,
    Codex,
    Cursor,
    // keep-sorted end
}

const CLIENTS: &str = "claude-code|claude-desktop|codex|cursor";

impl McpClient {
    pub const ALL: &[Self] = &[
        Self::ClaudeCode,
        Self::ClaudeDesktop,
        Self::Codex,
        Self::Cursor,
    ];

    /// The name `--client` takes, and `--json` keys the setup by.
    pub fn key(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::ClaudeDesktop => "claude-desktop",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::ClaudeDesktop => "Claude Desktop",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
        }
    }
}

pub(super) fn mcp(args: &mut Args) -> Result<McpCommand, CliError> {
    // The option first, so its value is never taken for the verb.
    let client = args
        .text_option("--client")?
        .map(|key| {
            McpClient::ALL
                .iter()
                .copied()
                .find(|client| client.key() == key)
                .ok_or(CliError::InvalidValue(CLIENTS))
        })
        .transpose()?;
    let verb = args.verb();
    let word = match &verb {
        None => "serve",
        Some(verb) => verb.to_str().unwrap_or_default(),
    };
    Ok(match word {
        "serve" if client.is_none() => McpCommand::Serve,
        "serve" => {
            return Err(CliError::Unexpected {
                command: args.name(),
                argument: "--client".into(),
            });
        }
        "config" => McpCommand::Config { client },
        _ => return Err(unknown("mcp", verb.unwrap_or_default())),
    })
}
