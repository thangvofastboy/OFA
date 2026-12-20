#![allow(clippy::expect_used)]

use super::*;

#[test]
fn herdr_plugins_are_read_from_the_result_envelope() {
    let text = r#"{"id":"cli:plugin","result":{"plugins":[
        {"plugin_id":"annotate","name":"Annotate","version":"0.4.0","description":"Comment.","enabled":true,"extra":1},
        {"plugin_id":"off","enabled":false}]}}"#;
    let plugins = parse_herdr_plugins(text);
    assert_eq!(plugins.len(), 2);
    assert_eq!(plugins[0].name, "Annotate");
    assert!(plugins[0].enabled);
    assert_eq!(
        plugins[1].name, "off",
        "a missing name falls back to the id"
    );
    assert!(!plugins[1].enabled);
}

#[test]
fn unexpected_shapes_give_no_plugins_not_a_panic() {
    assert!(parse_herdr_plugins("not json").is_empty());
    assert!(parse_herdr_plugins(r#"{"result":{"plugins":"no"}}"#).is_empty());
    assert!(parse_claude_plugins(r#"{"id":"x"}"#).is_empty());
}

#[test]
fn claude_plugins_show_the_name_before_the_marketplace() {
    let text = r#"[{"id":"bencium@bencium-marketplace","version":"1.0.0","enabled":false}]"#;
    let plugins = parse_claude_plugins(text);
    assert_eq!(plugins[0].name, "bencium");
    assert_eq!(plugins[0].id, "bencium@bencium-marketplace");
    assert!(!plugins[0].enabled);
}

#[test]
fn mcp_servers_keep_names_with_spaces_and_their_status() {
    let text = "Checking MCP server health…\n\n\
        claude.ai Claude Docs: https://api.anthropic.com/v1/pages/mcp - ✔ Connected\n\
        claude.ai Linear: https://mcp.linear.app/mcp - ! Needs authentication\n\
        local: npx tool --flag - ✗ Failed to connect\n";
    let servers = parse_mcp_list(text);
    assert_eq!(servers.len(), 3);
    assert_eq!(servers[0].name, "claude.ai Claude Docs");
    assert_eq!(servers[0].target, "https://api.anthropic.com/v1/pages/mcp");
    assert_eq!(servers[0].status, ServerStatus::Connected);
    assert_eq!(servers[1].status, ServerStatus::NeedsAuth);
    assert_eq!(servers[2].target, "npx tool --flag");
    assert_eq!(servers[2].status, ServerStatus::Failed);
}

#[test]
fn a_skill_needs_a_name_in_its_front_matter() {
    let text = "---\nname: api-design\ndescription: \"Guides APIs.\"\n---\n# Body\n";
    let entry = parse::front_matter(text).expect("a skill");
    assert_eq!(entry.name, "api-design");
    assert_eq!(entry.description, "Guides APIs.");
    assert!(parse::front_matter("# no front matter\n").is_none());
    assert!(parse::front_matter("---\ndescription: only\n---\n").is_none());
}

#[test]
fn install_specs_and_ids_are_checked_before_any_command() {
    assert!(ops::validate_install("plannotator/herdr-annotate/lite").is_ok());
    assert!(ops::validate_install("owner/repo").is_ok());
    for bad in [
        "",
        "owner",
        "-x/repo",
        "a/b/c/d",
        "own er/repo",
        "o/r;rm",
        "a//b",
    ] {
        assert!(ops::validate_install(bad).is_err(), "{bad:?}");
    }
    assert!(apply(&Op::ClaudeInstall { id: "-y".into() }).is_err());
    assert!(apply(&Op::HerdrUninstall { id: "a b".into() }).is_err());
    assert!(
        apply(&Op::ClaudeEnable {
            id: "a@b@c".into(),
            enabled: true
        })
        .is_err()
    );
    assert!(
        apply(&Op::McpRemove {
            name: "x; rm -rf".into()
        })
        .is_err()
    );
    assert!(apply(&Op::ClaudeUpdate { id: "-y".into() }).is_err());
    assert!(apply(&Op::HerdrUpdate { id: "a b".into() }).is_err());
}

#[test]
fn a_failure_keeps_the_tools_last_error_line() {
    let text = "warning: slow\nplugin update requires --yes when stdin is not interactive\n\n";
    assert_eq!(
        cli::last_line(text),
        "plugin update requires --yes when stdin is not interactive"
    );
    assert_eq!(cli::last_line(""), "exited without a message");
    assert_eq!(cli::last_line(&"x".repeat(500)).len(), 200);
}

mod output;
mod place;
