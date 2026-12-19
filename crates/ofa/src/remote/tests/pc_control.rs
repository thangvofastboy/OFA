use super::api::{HOST, Stub, request};
use crate::controls::Command;
use crate::remote::{
    api::Api,
    config::Settings,
    desk,
    devices::Store,
    devloop::pc::{AppSnapshot, state_json, validate_theme_name},
    http::Method,
};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc, time::Instant};

struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    fn new(secret: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let settings = match secret {
            Some(secret) => Settings::parse(&format!(
                "enabled = true\nallow_terminal = true\nterminal_secret = \"{secret}\""
            ))
            .unwrap(),
            None => Settings {
                allow_terminal: true,
                ..Settings::default()
            },
        };
        let api = Api::new(settings, store.clone(), stub.clone());
        let now = Instant::now();
        let code = store.begin_pairing(now).unwrap();
        let pair_body = json!({ "code": code.digits, "name": "Phone" }).to_string();
        let paired = api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&pair_body)),
            now,
            1_700_000_000,
        );
        let paired: Value = serde_json::from_slice(&paired.body).unwrap();
        Self {
            api,
            now,
            stub,
            token: paired["token"].as_str().unwrap().to_owned(),
            _dir: dir,
        }
    }

    fn call(
        &self,
        method: Method,
        path: &str,
        json_body: Option<&str>,
        secret: Option<&str>,
    ) -> u16 {
        let mut req = request(method, path, HOST, Some(&self.token), json_body);
        if let Some(secret) = secret {
            req.headers
                .push(("x-ofa-terminal-secret".to_owned(), secret.to_owned()));
        }
        self.api.handle(&req, self.now, 1_700_000_000).status
    }
}

#[test]
fn allowed_commands_are_unique_round_trip_and_non_destructive() {
    let mut names = HashSet::new();
    for &(name, cmd) in desk::ALLOWED {
        assert!(names.insert(name), "duplicate allowed command name: {name}");
        assert_eq!(desk::command(name), Some(cmd));
        assert!(
            !matches!(
                cmd,
                Command::ClosePane
                    | Command::CloseTab
                    | Command::CloseWorkspace
                    | Command::CloseWindow
                    | Command::RemoveWorktree
                    | Command::Detach
                    | Command::Quit
            ),
            "destructive command exposed in desk::ALLOWED: {name}"
        );
    }
}

#[test]
fn theme_validation_and_app_state_snapshot_enforce_bounds_and_fields() {
    assert_eq!(validate_theme_name("  Nord  ").as_deref(), Ok("Nord"));
    assert_eq!(
        validate_theme_name("light:Catppuccin Latte,dark:Dracula").as_deref(),
        Ok("light:Catppuccin Latte,dark:Dracula")
    );
    assert!(validate_theme_name("").is_err());
    assert!(validate_theme_name("   ").is_err());
    assert!(validate_theme_name("bad\ntheme").is_err());
    assert!(validate_theme_name(&"a".repeat(257)).is_err());
    assert!(validate_theme_name("light:A").is_err());

    let snap = AppSnapshot {
        config: Default::default(),
        sidebar_visible: false,
        status_bar_visible: true,
        zen_mode: true,
        ide_mode: false,
        explorer_visible: true,
        fullscreen: false,
        interface: "ide",
        font_size: 16.0,
        theme: "Nord".to_owned(),
        caffeine: "indefinite",
        focused_host: Some("Local".to_owned()),
    };
    let json = state_json(snap);
    assert_eq!(json["sidebar_visible"], false);
    assert_eq!(json["status_bar_visible"], true);
    assert_eq!(json["zen_mode"], true);
    assert_eq!(json["ide_mode"], false);
    assert_eq!(json["explorer_visible"], true);
    assert_eq!(json["interface"], "ide");
    assert_eq!(json["theme"], "Nord");
    assert_eq!(json["caffeine"], "indefinite");
    assert_eq!(json["focused_host"], "Local");
    assert!(
        json["themes"]
            .as_array()
            .is_some_and(|list| !list.is_empty())
    );
}

#[test]
fn pc_control_routes_check_methods_validation_and_secret() {
    let secret = "secret-key-for-pc-control";
    let phone = Phone::new(Some(secret));

    assert_eq!(phone.call(Method::Get, "/api/app/state", None, None), 200);
    assert_eq!(
        phone.call(Method::Post, "/api/app/state", Some("{}"), Some(secret)),
        405
    );

    assert_eq!(phone.call(Method::Get, "/api/app/bell", None, None), 405);
    assert_eq!(
        phone.call(Method::Post, "/api/app/bell", Some("{}"), None),
        403
    );
    assert_eq!(
        phone.call(Method::Post, "/api/app/bell", Some("{}"), Some(secret)),
        200
    );

    assert_eq!(phone.call(Method::Get, "/api/app/theme", None, None), 405);
    assert_eq!(
        phone.call(
            Method::Post,
            "/api/app/theme",
            Some(r#"{"theme":"Nord"}"#),
            None
        ),
        403
    );
    assert_eq!(
        phone.call(
            Method::Post,
            "/api/app/theme",
            Some(r#"{"theme":"   "}"#),
            Some(secret)
        ),
        400
    );
    assert_eq!(
        phone.call(
            Method::Post,
            "/api/app/theme",
            Some(r#"{"theme":"Nord"}"#),
            Some(secret)
        ),
        200
    );

    let recorded = phone.stub.calls.lock().unwrap().clone();
    assert!(recorded.iter().any(|c| c == "devloop AppState"));
    assert!(recorded.iter().any(|c| c == "devloop AppBell"));
    assert!(recorded.iter().any(|c| c == "devloop AppTheme(\"Nord\")"));
}

#[test]
fn tab_and_agent_close_duplicate_and_browser_focus_routes_validate_and_gate() {
    let secret = "secret-key-for-lifecycle";
    let phone = Phone::new(Some(secret));

    for path in [
        "/api/app/focus",
        "/api/app/browser/open",
        "/api/tabs/close",
        "/api/tabs/duplicate",
        "/api/agents/close",
        "/api/agents/duplicate",
    ] {
        assert_eq!(
            phone.call(Method::Get, path, None, Some(secret)),
            405,
            "{path}"
        );
        assert_eq!(
            phone.call(Method::Post, path, Some("{}"), None),
            403,
            "{path}"
        );
    }

    assert_eq!(
        phone.call(Method::Post, "/api/app/focus", Some("{}"), Some(secret)),
        200
    );
    assert_eq!(
        phone.call(
            Method::Post,
            "/api/app/browser/open",
            Some(r#"{"url":"javascript:alert(1)"}"#),
            Some(secret)
        ),
        400
    );
    assert_eq!(
        phone.call(
            Method::Post,
            "/api/app/browser/open",
            Some(r#"{"url":"https://example.com"}"#),
            Some(secret)
        ),
        200
    );
    assert_eq!(
        phone.call(
            Method::Post,
            "/api/app/browser/open",
            Some("{}"),
            Some(secret)
        ),
        200
    );

    for (path, field) in [
        ("/api/tabs/close", "tab_id"),
        ("/api/tabs/duplicate", "tab_id"),
        ("/api/agents/close", "pane_id"),
        ("/api/agents/duplicate", "pane_id"),
    ] {
        assert_eq!(
            phone.call(Method::Post, path, Some("{}"), Some(secret)),
            400,
            "{path}"
        );
        let empty = format!(r#"{{"{field}":""}}"#);
        assert_eq!(
            phone.call(Method::Post, path, Some(&empty), Some(secret)),
            400,
            "{path}"
        );
        let bad_host = format!(r#"{{"{field}":"x1","host_id":""}}"#);
        assert_eq!(
            phone.call(Method::Post, path, Some(&bad_host), Some(secret)),
            400,
            "{path}"
        );
        let ok = format!(r#"{{"{field}":"x1"}}"#);
        assert_eq!(
            phone.call(Method::Post, path, Some(&ok), Some(secret)),
            200,
            "{path}"
        );
    }

    let recorded = phone.stub.calls.lock().unwrap().clone();
    assert!(recorded.iter().any(|c| c == "devloop AppFocus"));
    assert!(
        recorded
            .iter()
            .any(|c| c.contains("AppBrowserOpen(Some(\"https://example.com\"))"))
    );
    assert!(recorded.iter().any(|c| c.contains("AppBrowserOpen(None)")));
    assert!(
        recorded
            .iter()
            .any(|c| c.contains("CloseTab") && c.contains("x1"))
    );
    assert!(
        recorded
            .iter()
            .any(|c| c.contains("DuplicateTab") && c.contains("x1"))
    );
    assert!(
        recorded
            .iter()
            .any(|c| c.contains("CloseAgent") && c.contains("x1"))
    );
    assert!(
        recorded
            .iter()
            .any(|c| c.contains("DuplicateAgent") && c.contains("x1"))
    );
}
