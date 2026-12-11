use super::*;
use crate::cli::control::McpClient;
use std::path::Path;

#[test]
fn each_client_gets_the_executable_in_its_own_format() {
    let path = Path::new("/opt/OFA/ofa.AppImage");
    assert_eq!(
        setup::snippet_for(McpClient::ClaudeCode, path, setup::Shell::Posix),
        "claude mcp add ofa -- /opt/OFA/ofa.AppImage mcp"
    );
    let desktop: Value =
        serde_json::from_str(&setup::snippet(McpClient::ClaudeDesktop, path)).unwrap();
    assert_eq!(
        desktop,
        json!({ "mcpServers": { "ofa": { "command": path, "args": ["mcp"] } } })
    );
    assert_eq!(
        setup::snippet(McpClient::Codex, path),
        "[mcp_servers.ofa]\ncommand = \"/opt/OFA/ofa.AppImage\"\nargs = [\"mcp\"]"
    );
}

#[test]
fn paths_with_spaces_or_quotes_stay_one_word() {
    let path = Path::new("/home/me/My Apps/it's/ofa");
    assert_eq!(
        setup::snippet_for(McpClient::ClaudeCode, path, setup::Shell::Posix),
        r"claude mcp add ofa -- '/home/me/My Apps/it'\''s/ofa' mcp"
    );
    let codex = setup::snippet(
        McpClient::Codex,
        Path::new("C:\\Program Files\\OFA\\ofa.exe"),
    );
    assert!(
        codex.contains(r#"command = "C:\\Program Files\\OFA\\ofa.exe""#),
        "{codex}"
    );
}

#[test]
fn windows_shells_get_a_double_quoted_path() {
    let path = Path::new("C:\\Program Files\\OFA\\ofa.exe");
    assert_eq!(
        setup::snippet_for(McpClient::ClaudeCode, path, setup::Shell::Windows),
        r#"claude mcp add ofa -- "C:\Program Files\OFA\ofa.exe" mcp"#
    );
    assert_eq!(
        setup::Shell::CURRENT,
        if cfg!(windows) {
            setup::Shell::Windows
        } else {
            setup::Shell::Posix
        }
    );
}

/// `ofa mcp config` keys each client's snippet by the name `--client` takes.
#[test]
fn config_lists_every_client_or_the_one_asked_for() {
    let output = setup::config(None).unwrap();
    let (text, data) = output.parts();
    for client in McpClient::ALL {
        assert!(data["clients"][client.key()].is_string(), "{data}");
        assert!(text.contains(client.label()), "{text}");
    }
    assert_eq!(data["args"], json!(["mcp"]));
    let one = setup::config(Some(McpClient::Cursor)).unwrap();
    let clients = one.parts().1["clients"].as_object().unwrap();
    assert_eq!(clients.keys().collect::<Vec<_>>(), ["cursor"]);
}

#[test]
fn a_codex_command_escapes_every_control_toml_refuses() {
    let codex = setup::snippet(McpClient::Codex, Path::new("/opt/a\u{7f}b\u{1}c/ofa"));
    assert!(
        codex.contains(r#"command = "/opt/a\u007Fb\u0001c/ofa""#),
        "{codex}"
    );
    assert!(!codex.contains('\u{7f}') && !codex.contains('\u{1}'));
}
