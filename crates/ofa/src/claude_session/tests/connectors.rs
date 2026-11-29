//! The three MCP config scopes, what of them is kept, and the merge with
//! `claude mcp list`.
use super::*;
use crate::claude_session::connectors::{
    Connector, Scope, Transport, configured, merge, parse_project, parse_state,
};
use crate::extensions::{Server, ServerStatus};

const SECRET: &str = "sk-live-do-not-show";

fn state() -> Value {
    json!({
        "oauthAccount": { "emailAddress": "someone@example.com", "accountUuid": SECRET },
        "userID": SECRET,
        "mcpServers": {
            "github": { "type": "http", "url": format!("https://x/?token={SECRET}"),
                "headers": { "Authorization": format!("Bearer {SECRET}") } },
            "files": { "command": "npx", "args": ["-y", SECRET], "env": { "TOKEN": SECRET } }
        },
        "projects": {
            "/work/app": { "allowedTools": [], "mcpServers": {
                "events": { "type": "sse", "url": "https://e" } } },
            "/work/other": { "mcpServers": { "elsewhere": { "command": "x" } } }
        }
    })
}

fn row(name: &str, scope: Scope, transport: Transport) -> Connector {
    Connector {
        name: name.to_owned(),
        scope,
        status: None,
        transport,
    }
}

#[test]
fn the_state_file_gives_the_user_scope_and_this_folders_local_scope() {
    let rows = parse_state(state().to_string().as_bytes(), "/work/app").unwrap();
    assert_eq!(
        rows,
        [
            row("files", Scope::User, Transport::Stdio),
            row("github", Scope::User, Transport::Http),
            row("events", Scope::Local, Transport::Sse),
        ]
    );
    let none = parse_state(br#"{"numStartups": 3}"#, "/work/app").unwrap();
    assert!(none.is_empty());
}

#[test]
fn no_secret_in_a_config_reaches_a_row() {
    let rows = parse_state(state().to_string().as_bytes(), "/work/app").unwrap();
    let shown = format!("{rows:?}");
    assert!(!shown.contains(SECRET), "{shown}");
    assert!(!shown.contains("example.com"), "{shown}");
}

#[test]
fn a_project_mcp_json_gives_the_project_scope() {
    let bytes = json!({ "mcpServers": {
        "db": { "type": "stdio", "command": "db-mcp", "env": { "PASSWORD": SECRET } },
        "web": { "type": "streamable-http", "url": "https://w" },
        "odd": { "type": "carrier-pigeon" },
        "bare": {}
    } });
    let rows = parse_project(bytes.to_string().as_bytes()).unwrap();
    assert_eq!(
        rows,
        [
            row("bare", Scope::Project, Transport::Unknown),
            row("db", Scope::Project, Transport::Stdio),
            row("odd", Scope::Project, Transport::Unknown),
            row("web", Scope::Project, Transport::Http),
        ]
    );
    assert!(!format!("{rows:?}").contains(SECRET));
}

#[test]
fn a_name_loses_its_control_characters_and_is_bounded() {
    let long = "n".repeat(500);
    let bytes = json!({ "mcpServers": { "a\u{1b}[31mb": {}, long.clone(): {} } });
    let rows = parse_project(bytes.to_string().as_bytes()).unwrap();
    assert_eq!(rows[0].name, "a[31mb");
    assert_eq!(rows[1].name.chars().count(), 128);
}

#[test]
fn a_malformed_config_is_an_error_not_an_empty_list() {
    assert!(parse_project(b"{ nope").is_err());
    assert!(parse_state(br#"{"mcpServers": []}"#, "/w").is_err());
}

fn names(configured: &crate::claude_session::connectors::Configured) -> Vec<(&str, Scope)> {
    configured
        .connectors
        .iter()
        .map(|row| (row.name.as_str(), row.scope))
        .collect()
}

#[test]
fn files_are_read_within_a_bound_and_missing_ones_add_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join(".claude.json");
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let empty = configured(&state_file, Some(&repo), "/work/app");
    assert!(empty.connectors.is_empty() && empty.notes.is_empty());
    fs::write(&state_file, state().to_string()).unwrap();
    fs::write(
        repo.join(".mcp.json"),
        json!({ "mcpServers": { "db": { "command": "x" } } }).to_string(),
    )
    .unwrap();
    let found = configured(&state_file, Some(&repo), "/work/app");
    assert!(found.notes.is_empty());
    assert_eq!(
        names(&found),
        [
            ("files", Scope::User),
            ("github", Scope::User),
            ("events", Scope::Local),
            ("db", Scope::Project),
        ]
    );
}

#[test]
fn a_big_state_file_up_to_8_mib_is_read_and_a_larger_one_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join(".claude.json");
    let padded = |size: usize| {
        let mut bytes = br#"{"mcpServers":{"files":{"command":"x"}},"pad":""#.to_vec();
        bytes.extend(std::iter::repeat_n(b'x', size));
        bytes.extend_from_slice(b"\"}");
        bytes
    };
    fs::write(&state_file, padded(7 * 1024 * 1024)).unwrap();
    let found = configured(&state_file, None, "/w");
    assert!(found.notes.is_empty(), "{:?}", found.notes);
    assert_eq!(names(&found), [("files", Scope::User)]);
    fs::write(&state_file, padded(8 * 1024 * 1024)).unwrap();
    let refused = configured(&state_file, None, "/w");
    assert!(refused.connectors.is_empty());
    assert!(matches!(refused.notes[..], [Error::TooLarge { .. }]));
}

#[test]
fn a_bad_state_file_keeps_the_project_scope_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join(".claude.json");
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(&state_file, b"{ nope").unwrap();
    fs::write(
        repo.join(".mcp.json"),
        json!({ "mcpServers": { "db": { "command": "x" } } }).to_string(),
    )
    .unwrap();
    let found = configured(&state_file, Some(&repo), "/w");
    assert_eq!(names(&found), [("db", Scope::Project)]);
    assert!(matches!(found.notes[..], [Error::Parse { .. }]));
    assert!(std::error::Error::source(&found.notes[0]).is_some());
    // The live list still merges onto what is left.
    let live = [Server {
        name: "github".into(),
        target: "https://x".into(),
        status: ServerStatus::Connected,
    }];
    let merged = merge(found.connectors, &live);
    assert_eq!(merged.len(), 2);
    // And the other way round: a bad `.mcp.json` keeps the state's scopes.
    fs::write(&state_file, state().to_string()).unwrap();
    fs::write(repo.join(".mcp.json"), b"{ nope").unwrap();
    let found = configured(&state_file, Some(&repo), "/work/app");
    assert_eq!(found.connectors.len(), 3);
    assert!(matches!(found.notes[..], [Error::Parse { .. }]));
}

#[test]
fn live_status_merges_by_name_and_adds_what_only_it_lists() {
    let rows = vec![
        row("github", Scope::User, Transport::Http),
        row("db", Scope::Project, Transport::Stdio),
        row("github", Scope::Local, Transport::Http),
    ];
    let live = [
        Server {
            name: "github".into(),
            target: "https://x".into(),
            status: ServerStatus::Connected,
        },
        Server {
            name: "claude.ai Linear".into(),
            target: "https://l".into(),
            status: ServerStatus::NeedsAuth,
        },
    ];
    let merged = merge(rows, &live);
    let statuses: Vec<_> = merged
        .iter()
        .map(|row| (row.name.as_str(), row.scope, row.status))
        .collect();
    assert_eq!(
        statuses,
        [
            ("github", Scope::User, Some(ServerStatus::Connected)),
            ("db", Scope::Project, None),
            ("github", Scope::Local, Some(ServerStatus::Connected)),
            (
                "claude.ai Linear",
                Scope::Live,
                Some(ServerStatus::NeedsAuth)
            ),
        ]
    );
    assert!(merge(Vec::new(), &[]).is_empty());
}

#[test]
fn the_live_list_runs_in_the_panes_folder_under_its_sessions_config() {
    use crate::claude_session::locate::ConfigDir;
    use crate::extensions::{ConfigEnv, Place};
    let config = ConfigDir {
        dir: "/p/.sessions/work".into(),
        origin: ConfigOrigin::Profile("work".into()),
    };
    let mut asked = None;
    let servers = crate::claude_session::connectors::live(
        &config,
        Path::new("/work/app"),
        |at: Place<'_>| {
            asked = Some((
                at.cwd.map(Path::to_owned),
                matches!(at.config, ConfigEnv::Dir(dir) if dir == Path::new("/p/.sessions/work")),
            ));
            Ok(
                "Checking MCP server health...\n\ngithub: https://x (HTTP) - \u{2713} Connected\n"
                    .to_owned(),
            )
        },
    )
    .unwrap();
    assert_eq!(asked, Some((Some("/work/app".into()), true)));
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].status, ServerStatus::Connected);
    let failed = crate::claude_session::connectors::live(&config, Path::new("/w"), |_| {
        Err(crate::extensions::Error::Missing("claude"))
    })
    .unwrap_err();
    assert!(matches!(
        failed,
        Error::Extensions(crate::extensions::Error::Missing("claude"))
    ));
}
