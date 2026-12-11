use super::*;
use control::{ControlCommand, McpClient, McpCommand};

fn command(args: &[&str]) -> ControlCommand {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

#[test]
fn parses_mcp_serve_and_config_clients() {
    assert_eq!(command(&["mcp"]), ControlCommand::Mcp(McpCommand::Serve));
    assert_eq!(
        command(&["mcp", "config"]),
        ControlCommand::Mcp(McpCommand::Config { client: None })
    );
    assert_eq!(
        command(&["mcp", "config", "--client", "claude-code"]),
        ControlCommand::Mcp(McpCommand::Config {
            client: Some(McpClient::ClaudeCode)
        })
    );
    assert_eq!(
        command(&["mcp", "config", "--client", "codex"]),
        ControlCommand::Mcp(McpCommand::Config {
            client: Some(McpClient::Codex)
        })
    );
    assert!(LaunchOptions::parse(["mcp", "config", "--client", "unknown"]).is_err());
}
