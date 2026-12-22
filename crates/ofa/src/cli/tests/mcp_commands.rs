use super::*;
use control::{ControlCommand, Invocation, McpClient, McpCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

#[test]
fn mcp_serves_by_default_and_prints_the_setup_of_a_client() {
    let serve = ControlCommand::Mcp(McpCommand::Serve);
    assert_eq!(command(&["mcp"]), serve);
    assert_eq!(command(&["mcp", "serve"]), serve);
    assert_eq!(
        command(&["mcp", "config"]),
        ControlCommand::Mcp(McpCommand::Config { client: None })
    );
    for client in McpClient::ALL {
        assert_eq!(
            command(&["mcp", "config", "--client", client.key()]),
            ControlCommand::Mcp(McpCommand::Config {
                client: Some(*client)
            })
        );
    }
    assert_eq!(
        command(&["mcp", "--client", "codex", "config"]),
        ControlCommand::Mcp(McpCommand::Config {
            client: Some(McpClient::Codex)
        })
    );
}

#[test]
fn mcp_takes_the_shared_options_and_help() {
    assert_eq!(
        parse(&["mcp", "config", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Mcp(McpCommand::Config { client: None }),
            json: true,
            window: None,
        }
    );
    assert_eq!(
        command(&["mcp", "--help"]),
        ControlCommand::Help(Some("mcp"))
    );
}

#[test]
fn mcp_rejects_unknown_verbs_clients_and_misplaced_options() {
    for args in [
        &["mcp", "config", "--client", "vim"][..],
        &["mcp", "--client", "cursor"],
        &["mcp", "serve", "--client", "cursor"],
        &["mcp", "config", "extra"],
        &["mcp", "config", "--client"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
    assert!(matches!(
        parse(&["mcp", "start"]),
        Err(CliError::UnknownCommand { family: "mcp", .. })
    ));
}
