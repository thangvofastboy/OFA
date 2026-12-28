//! Opening an agent's terminal from the phone: focusing its pane, scrolling
//! it, seeing only that pane, and refreshing plan usage.
use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    screen::crop,
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use herdr_client::protocol::{CellData, CursorState, FrameData, SurfaceRect};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";

/// Records each call the routes make of the app.
#[derive(Default)]
struct Calls(Mutex<Vec<String>>);

impl Calls {
    fn note(&self, call: String) -> Result<Value, Failure> {
        self.0.lock().unwrap().push(call);
        Ok(json!({ "queued": true }))
    }

    fn taken(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl Backend for Calls {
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

    fn screen(&self, _: Option<&str>, pane_only: bool) -> Result<Option<Screen>, Failure> {
        self.note(format!("screen pane_only={pane_only}"))?;
        Ok(None)
    }

    fn type_in(&self, _: Input, _pane: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure> {
        self.note(format!("focus {target:?}"))
    }

    fn run(&self, command: Command) -> Result<Value, Failure> {
        self.note(format!("run {command:?}"))
    }

    fn scroll(&self, lines: i16) -> Result<Value, Failure> {
        self.note(format!("scroll {lines}"))
    }

    fn refresh_usage(&self) -> Result<Value, Failure> {
        self.note("refresh_usage".to_owned())
    }

    fn changes(&self) -> Result<Value, Failure> {
        self.note("changes".to_owned())?;
        Ok(json!({ "branch": "main", "files": [], "more": 0 }))
    }

    fn ports(&self) -> Result<Value, Failure> {
        self.note("ports".to_owned())?;
        Ok(json!({ "ports": [{ "port": 3000, "process": "node", "workspace": "web" }] }))
    }

    fn paste_file(&self, path: std::path::PathBuf, pane: Option<String>) -> Result<Value, Failure> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        let _ = std::fs::remove_file(&path);
        self.note(format!(
            "file {} {pane:?}",
            name.split_once('-').map_or("", |(_, rest)| rest)
        ))
    }

    fn switch_profile(&self, name: &str) -> Result<Value, Failure> {
        self.note(format!("switch_profile {name}"))
    }

    fn send_image(&self, image: Image) -> Result<Value, Failure> {
        self.note(format!(
            "image {:?} {} {:?}",
            image.kind,
            image.bytes.len(),
            image.pane
        ))
    }

    fn click(
        &self,
        row: u16,
        offset: u32,
        _: &str,
        _: &str,
        pane_only: bool,
    ) -> Result<Value, Failure> {
        self.note(format!("click {row} {offset} {pane_only}"))
    }
}

struct Phone {
    api: Api,
    calls: Arc<Calls>,
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

fn phone(allow_terminal: bool) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let calls = Arc::new(Calls::default());
    let settings = Settings {
        allow_terminal,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), calls.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let paired = api.handle(
        &request(
            Method::Post,
            "/api/pair",
            None,
            Some(&json!({ "code": code.digits, "name": "Phone" })),
            &[],
        ),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        calls,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn picture(phone: &Phone, kind: &str, bytes: &[u8], pane: Option<&str>) -> u16 {
    let mut request = request(
        Method::Post,
        "/api/terminal/image",
        Some(&phone.token),
        None,
        &[],
    );
    request
        .headers
        .push(("content-type".to_owned(), kind.to_owned()));
    request
        .headers
        .push(("x-ofa-remote".to_owned(), "1".to_owned()));
    if let Some(pane) = pane {
        request
            .headers
            .push(("x-ofa-pane-id".to_owned(), pane.to_owned()));
    }
    request.body = bytes.to_vec();
    phone.api.handle(&request, phone.now, 1_700_000_000).status
}

fn file(phone: &Phone, name: &str, bytes: &[u8]) -> u16 {
    let mut request = request(
        Method::Post,
        "/api/terminal/file",
        Some(&phone.token),
        None,
        &[],
    );
    request.headers.push((
        "content-type".to_owned(),
        "application/octet-stream".to_owned(),
    ));
    request
        .headers
        .push(("x-ofa-remote".to_owned(), "1".to_owned()));
    request
        .headers
        .push(("x-ofa-file-name".to_owned(), name.to_owned()));
    request.body = bytes.to_vec();
    phone.api.handle(&request, phone.now, 1_700_000_000).status
}

fn request(
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
    extra: &[(&str, &str)],
) -> Request {
    let mut headers = vec![("host".to_owned(), HOST.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    headers.extend(
        extra
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );
    let body = body.map_or_else(Vec::new, |body| {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
        body.to_string().into_bytes()
    });
    Request {
        body,
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    fn post(&self, path: &str, body: &Value) -> u16 {
        let request = request(Method::Post, path, Some(&self.token), Some(body), &[]);
        self.api.handle(&request, self.now, 1_700_000_000).status
    }
}

#[test]
fn focusing_and_scrolling_pass_checked_values_to_the_app() {
    let phone = phone(true);
    assert_eq!(
        phone.post("/api/terminal/focus", &json!({ "pane_id": "p-7" })),
        200
    );
    assert_eq!(
        phone.post("/api/terminal/scroll", &json!({ "lines": -5 })),
        200
    );
    assert_eq!(phone.calls.taken(), ["focus Pane(\"p-7\")", "scroll -5"]);
}

#[test]
fn bad_focus_and_scroll_requests_never_reach_the_app() {
    let phone = phone(true);
    let long = "p".repeat(129);
    for body in [
        json!({}),
        json!({ "pane_id": "" }),
        json!({ "pane_id": long }),
        json!({ "pane_id": 7 }),
    ] {
        assert_eq!(phone.post("/api/terminal/focus", &body), 400, "{body}");
    }
    for body in [
        json!({ "lines": 0 }),
        json!({ "lines": 5001 }),
        json!({ "lines": -5001 }),
        json!({ "lines": "up" }),
    ] {
        assert_eq!(phone.post("/api/terminal/scroll", &body), 400, "{body}");
    }
    assert!(phone.calls.taken().is_empty());
}

#[test]
fn focusing_and_scrolling_need_the_terminal_allowed() {
    let phone = phone(false);
    assert_eq!(
        phone.post("/api/terminal/focus", &json!({ "pane_id": "p-7" })),
        403
    );
    assert_eq!(
        phone.post("/api/terminal/scroll", &json!({ "lines": 3 })),
        403
    );
    assert!(phone.calls.taken().is_empty());
}

#[test]
fn usage_refresh_is_a_post_any_paired_phone_may_make() {
    let phone = phone(false);
    assert_eq!(phone.post("/api/usage/refresh", &json!({})), 200);
    let get = request(
        Method::Get,
        "/api/usage/refresh",
        Some(&phone.token),
        None,
        &[],
    );
    assert_eq!(phone.api.handle(&get, phone.now, 1_700_000_000).status, 405);
    assert_eq!(phone.calls.taken(), ["refresh_usage"]);
}

#[test]
fn the_pane_header_asks_for_only_the_focused_pane() {
    let phone = phone(true);
    for (extra, expected) in [
        (vec![], "screen pane_only=false"),
        (vec![("x-ofa-pane", "focused")], "screen pane_only=true"),
    ] {
        let get = request(
            Method::Get,
            "/api/terminal",
            Some(&phone.token),
            None,
            &extra,
        );
        assert_eq!(phone.api.handle(&get, phone.now, 1_700_000_000).status, 200);
        assert_eq!(phone.calls.taken(), [expected]);
    }
}

fn cell(symbol: &str) -> CellData {
    CellData {
        symbol: symbol.to_owned(),
        fg: 0,
        bg: 0,
        modifier: 0,
        skip: false,
        hyperlink: None,
    }
}

/// A 4×3 frame whose cells name their own position, `xy`.
fn grid(cursor: (u16, u16)) -> FrameData {
    FrameData {
        cells: (0..3)
            .flat_map(|y| (0..4).map(move |x| cell(&format!("{x}{y}"))))
            .collect(),
        width: 4,
        height: 3,
        cursor: Some(CursorState {
            x: cursor.0,
            y: cursor.1,
            visible: true,
            shape: 0,
        }),
        hyperlinks: Vec::new(),
        graphics: Vec::new(),
    }
}

#[test]
fn cropping_keeps_only_the_panes_cells_and_moves_the_cursor_into_it() {
    let rect = SurfaceRect {
        x: 1,
        y: 1,
        width: 2,
        height: 2,
    };
    let pane = crop(&grid((2, 2)), rect);
    let symbols: Vec<&str> = pane.cells.iter().map(|cell| cell.symbol.as_str()).collect();
    assert_eq!((pane.width, pane.height), (2, 2));
    assert_eq!(symbols, ["11", "21", "12", "22"]);
    let cursor = pane.cursor.unwrap();
    assert_eq!((cursor.x, cursor.y), (1, 1));
    assert!(crop(&grid((0, 0)), rect).cursor.is_none());
}

#[test]
fn a_rect_past_the_frames_edge_is_clipped_not_read_out_of_bounds() {
    let rect = SurfaceRect {
        x: 3,
        y: 2,
        width: 10,
        height: 10,
    };
    let pane = crop(&grid((0, 0)), rect);
    assert_eq!((pane.width, pane.height, pane.cells.len()), (1, 1, 1));
    assert_eq!(pane.cells[0].symbol, "32");
    let outside = crop(
        &grid((0, 0)),
        SurfaceRect {
            x: 9,
            y: 9,
            width: 2,
            height: 2,
        },
    );
    assert_eq!(
        (outside.width, outside.height, outside.cells.len()),
        (0, 0, 0)
    );
}

#[test]
fn switching_profile_passes_a_bounded_name_and_refuses_the_rest() {
    let phone = phone(false);
    assert_eq!(phone.post("/api/profile", &json!({ "name": "work" })), 200);
    for body in [
        json!({}),
        json!({ "name": "" }),
        json!({ "name": "p".repeat(65) }),
    ] {
        assert_eq!(phone.post("/api/profile", &body), 400, "{body}");
    }
    assert_eq!(phone.calls.taken(), ["switch_profile work"]);
}

#[test]
fn focus_takes_exactly_one_of_a_workspace_tab_or_pane() {
    let phone = phone(true);
    assert_eq!(
        phone.post("/api/terminal/focus", &json!({ "workspace_id": "w1" })),
        200
    );
    assert_eq!(
        phone.post("/api/terminal/focus", &json!({ "tab_id": "t1" })),
        200
    );
    assert_eq!(
        phone.post(
            "/api/terminal/focus",
            &json!({ "tab_id": "t1", "pane_id": "p1" })
        ),
        400
    );
    assert_eq!(
        phone.calls.taken(),
        ["focus Workspace(\"w1\")", "focus Tab(\"t1\")"]
    );
}

#[test]
fn only_commands_that_open_or_move_can_be_run_from_a_phone() {
    let phone = phone(true);
    let safe_commands = [
        "workspace",
        "tab",
        "split_right",
        "split_down",
        "next_tab",
        "previous_tab",
        "toggle_sidebar",
        "toggle_status_bar",
        "toggle_zen_mode",
        "toggle_ide_mode",
        "toggle_interface",
        "increase_font_size",
        "decrease_font_size",
        "zoom",
        "palette",
        "settings",
        "themes",
        "open_orchestrator",
    ];
    for name in safe_commands {
        assert_eq!(
            phone.post("/api/command", &json!({ "command": name })),
            200,
            "{name}"
        );
    }
    for name in [
        "close_tab",
        "close_pane",
        "close_workspace",
        "close_window",
        "remove_worktree",
        "detach",
        "quit",
        "",
    ] {
        assert_eq!(
            phone.post("/api/command", &json!({ "command": name })),
            400,
            "{name}"
        );
    }
    assert_eq!(phone.calls.taken().len(), safe_commands.len());
    let locked = self::phone(false);
    assert_eq!(
        locked.post("/api/command", &json!({ "command": "tab" })),
        403
    );
}

const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0, 16];

#[test]
fn a_picture_reaches_the_app_only_when_its_bytes_are_the_type_it_says() {
    let phone = phone(true);
    assert_eq!(picture(&phone, "image/jpeg", JPEG, Some("p-1")), 200);
    assert_eq!(picture(&phone, "image/png", JPEG, None), 400);
    assert_eq!(picture(&phone, "image/gif", JPEG, None), 400);
    assert_eq!(picture(&phone, "image/jpeg", b"", None), 400);
    assert_eq!(picture(&phone, "image/jpeg", JPEG, Some("")), 400);
    assert_eq!(phone.calls.taken(), ["image Jpeg 6 Some(\"p-1\")"]);
}

#[test]
fn a_picture_needs_the_terminal_allowed() {
    let phone = phone(false);
    assert_eq!(picture(&phone, "image/jpeg", JPEG, None), 403);
    assert!(phone.calls.taken().is_empty());
}

#[test]
fn ports_and_sharing_need_the_terminal_allowed() {
    let phone = phone(false);
    let get = request(Method::Get, "/api/ports", Some(&phone.token), None, &[]);
    assert_eq!(phone.api.handle(&get, phone.now, 1_700_000_000).status, 403);
    assert_eq!(phone.post("/api/share", &json!({ "port": 3000 })), 403);
    assert!(phone.calls.taken().is_empty());
}

#[test]
fn the_ports_list_says_which_pages_are_shared() {
    let phone = phone(true);
    let get = request(Method::Get, "/api/ports", Some(&phone.token), None, &[]);
    let answer = phone.api.handle(&get, phone.now, 1_700_000_000);
    assert_eq!(answer.status, 200);
    let body: Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(body["ports"][0]["port"], 3000);
    assert_eq!(body["shared"], json!([]));
}

#[test]
fn sharing_checks_the_port_and_needs_to_know_the_phone() {
    let phone = phone(true);
    for body in [
        json!({}),
        json!({ "port": 0 }),
        json!({ "port": 70_000 }),
        json!({ "port": "x" }),
    ] {
        assert_eq!(phone.post("/api/share", &body), 400, "{body}");
    }
    // The test's requests carry no peer address, so no relay can be bound to it.
    assert_eq!(phone.post("/api/share", &json!({ "port": 3000 })), 403);
    // Closing needs to know the phone too: only the one that opened a page closes it.
    assert_eq!(phone.post("/api/unshare", &json!({ "port": 3000 })), 403);
}

#[test]
fn a_sent_file_is_kept_under_a_clean_name_and_pasted() {
    let phone = phone(true);
    assert_eq!(file(&phone, "../my report.pdf", b"%PDF"), 200);
    assert_eq!(phone.calls.taken(), ["file _my_report.pdf None"]);
    assert_eq!(file(&phone, "empty.txt", b""), 400);
    assert!(phone.calls.taken().is_empty());
}

#[test]
fn a_file_needs_the_terminal_allowed() {
    let phone = phone(false);
    assert_eq!(file(&phone, "a.txt", b"x"), 403);
    assert!(phone.calls.taken().is_empty());
}

#[test]
fn changes_need_the_terminal_allowed_and_a_get() {
    let refused = phone(false);
    let get = request(Method::Get, "/api/changes", Some(&refused.token), None, &[]);
    assert_eq!(
        refused.api.handle(&get, refused.now, 1_700_000_000).status,
        403
    );
    assert!(refused.calls.taken().is_empty());

    let phone = phone(true);
    let get = request(Method::Get, "/api/changes", Some(&phone.token), None, &[]);
    let answer = phone.api.handle(&get, phone.now, 1_700_000_000);
    assert_eq!(answer.status, 200);
    let body: Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(body["branch"], "main");
    assert_eq!(phone.post("/api/changes", &json!({})), 405);
}
