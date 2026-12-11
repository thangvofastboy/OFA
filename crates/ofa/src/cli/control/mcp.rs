//! `ofa mcp`: serve the control commands over MCP stdio, or print client config.
use super::{Args, CliError, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpCommand {
    Serve,
    Config { client: Option<McpClient> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpClient {
    ClaudeCode,
    ClaudeDesktop,
    Cursor,
    Codex,
}

impl McpClient {
    pub const ALL: &[Self] = &[
        Self::ClaudeCode,
        Self::ClaudeDesktop,
        Self::Cursor,
        Self::Codex,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::ClaudeDesktop => "claude-desktop",
            Self::Cursor => "cursor",
            Self::Codex => "codex",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::ClaudeDesktop => "Claude Desktop",
            Self::Cursor => "Cursor",
            Self::Codex => "Codex",
        }
    }
}

pub(super) fn mcp(args: &mut Args) -> Result<McpCommand, CliError> {
    let verb = args.verb();
    match verb.as_ref().and_then(|v| v.to_str()) {
        None => Ok(McpCommand::Serve),
        Some("config") => {
            let client = args
                .text_option("--client")?
                .map(|value| match value.as_str() {
                    "claude-code" => Ok(McpClient::ClaudeCode),
                    "claude-desktop" => Ok(McpClient::ClaudeDesktop),
                    "cursor" => Ok(McpClient::Cursor),
                    "codex" => Ok(McpClient::Codex),
                    _ => Err(CliError::InvalidValue("--client")),
                })
                .transpose()?;
            Ok(McpCommand::Config { client })
        }
        Some(_) => Err(unknown("mcp", verb.unwrap_or_default())),
    }
}
