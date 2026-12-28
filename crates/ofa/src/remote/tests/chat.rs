use crate::{
    controls::Command,
    navigation::OwnedNavigationTarget,
    remote::{
        api::{Api, Backend, Failure, Image},
        chat::{self, ChatEntry, ChatFeed},
        config::Settings,
        devices::Store,
        http::{Method, Request},
        terminal::{Input, Screen},
    },
};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Instant,
};

fn lines(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for value in values {
        out.extend_from_slice(value.to_string().as_bytes());
        out.push(b'\n');
    }
    out
}

#[test]
fn parses_user_assistant_tools_notes_and_skips_noise() {
    let mut side = json!({
        "type": "assistant",
        "isSidechain": true,
        "message": { "id": "m0", "content": [{ "type": "text", "text": "subagent" }] }
    });
    side["isSidechain"] = json!(true);
    let mut meta = json!({
        "type": "user",
        "isMeta": true,
        "message": { "content": "hidden meta" }
    });
    meta["isMeta"] = json!(true);

    let transcript = lines(&[
        json!({ "type": "user", "message": { "content": "<command-name>/compact</command-name>" } }),
        json!({ "type": "user", "message": { "content": "Fix the bug" } }),
        side,
        meta,
        json!({
            "type": "assistant",
            "message": {
                "id": "m1",
                "model": "claude-sonnet",
                "content": [
                    { "type": "text", "text": "Checking files" },
                    { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "cargo test" } },
                    { "type": "tool_use", "id": "t2", "name": "Read", "input": { "file_path": "src/main.rs" } }
                ]
            }
        }),
        json!({
            "type": "user",
            "message": {
                "content": [
                    { "type": "tool_result", "tool_use_id": "t1", "is_error": false },
                    { "type": "tool_result", "tool_use_id": "t2", "is_error": true }
                ]
            }
        }),
        json!({
            "type": "assistant",
            "message": { "id": "m2", "model": "claude-sonnet", "content": [{ "type": "text", "text": "Done." }] }
        }),
    ]);

    let feed = chat::parse(&transcript);
    assert_eq!(
        feed.messages,
        vec![
            ChatEntry::Note {
                text: "/compact".into()
            },
            ChatEntry::User {
                text: "Fix the bug".into()
            },
            ChatEntry::Assistant {
                text: "Checking files".into()
            },
            ChatEntry::Tool {
                name: "Bash".into(),
                detail: "cargo test".into(),
                outcome: "done",
            },
            ChatEntry::Tool {
                name: "Read".into(),
                detail: "src/main.rs".into(),
                outcome: "failed",
            },
            ChatEntry::Assistant {
                text: "Done.".into()
            },
        ]
    );
}

#[test]
fn bounds_messages_and_ignores_corrupt_lines() {
    let mut raw = b"not json\n".to_vec();
    for i in 0..80 {
        raw.extend_from_slice(
            json!({ "type": "user", "message": { "content": format!("msg {i}") } })
                .to_string()
                .as_bytes(),
        );
        raw.push(b'\n');
    }
    let feed = chat::parse(&raw);
    assert_eq!(feed.messages.len(), 60);
    assert_eq!(
        feed.messages.first(),
        Some(&ChatEntry::User {
            text: "msg 20".into()
        })
    );
}

struct ChatStub(Option<ChatFeed>);

impl Backend for ChatStub {
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn decide(&self, _: &[i64], _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn overview(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn queue(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn stop(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn screen(&self, _: Option<&str>, _: bool) -> Result<Option<Screen>, Failure> {
        Ok(None)
    }
    fn type_in(&self, _: Input, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn focus(&self, _: OwnedNavigationTarget) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn run(&self, _: Command) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn scroll(&self, _: i16) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn refresh_usage(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn ports(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn send_image(&self, _: Image) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn chat(&self, _: &str) -> Result<Option<ChatFeed>, Failure> {
        Ok(self.0.clone())
    }
}

#[test]
fn chat_route_checks_terminal_gate_and_revision_header() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store
        .redeem(&code.digits, "Phone", now, 1_700_000_000)
        .unwrap();

    let feed = ChatFeed {
        revision: "rev-abc".into(),
        messages: vec![ChatEntry::Assistant {
            text: "Ready".into(),
        }],
    };
    let settings = Settings {
        allow_terminal: true,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        ..Settings::default()
    };
    let api = Api::new(settings, store, Arc::new(ChatStub(Some(feed))));

    let req = |method, rev: Option<&str>| Request {
        body: Vec::new(),
        headers: [
            Some(("host".into(), "127.0.0.1:7878".into())),
            Some(("authorization".into(), format!("Bearer {token}"))),
            (method == Method::Post).then(|| ("content-type".into(), "application/json".into())),
            (method == Method::Post).then(|| ("x-ofa-remote".into(), "1".into())),
            rev.map(|r| ("x-ofa-chat-rev".into(), r.into())),
        ]
        .into_iter()
        .flatten()
        .collect(),
        method,
        path: "/api/agents/pane-1/chat".into(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    };

    assert_eq!(
        api.handle(&req(Method::Post, None), now, 1_700_000_000)
            .status,
        405
    );

    let full = api.handle(&req(Method::Get, None), now, 1_700_000_000);
    assert_eq!(full.status, 200);
    let body: Value = serde_json::from_slice(&full.body).unwrap();
    assert_eq!(body["unchanged"], false);
    assert_eq!(body["revision"], "rev-abc");
    assert_eq!(body["messages"][0]["text"], "Ready");

    let same = api.handle(&req(Method::Get, Some("rev-abc")), now, 1_700_000_000);
    assert_eq!(same.status, 200);
    let body: Value = serde_json::from_slice(&same.body).unwrap();
    assert_eq!(body["unchanged"], true);
}
