//! The phone's terminal: the grid as ANSI, what a phone may type, and the gates
//! that keep a phone off a shell unless the user allowed it on a safe address.
use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    terminal::{Colors, Input, Screen, event, parse_input, render},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use herdr_client::protocol::{
    CellData, ClientKeyCode, ClientPaneInputEvent, CursorState, FrameData,
};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";
pub(super) const LAN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 25));

fn cell(symbol: &str, fg: u32, bg: u32, modifier: u16) -> CellData {
    CellData {
        symbol: symbol.to_owned(),
        fg,
        bg,
        modifier,
        skip: false,
        hyperlink: None,
    }
}

fn frame(cells: Vec<CellData>, width: u16, height: u16) -> FrameData {
    FrameData {
        cells,
        width,
        height,
        cursor: None,
        hyperlinks: Vec::new(),
        graphics: Vec::new(),
    }
}

#[test]
fn a_box_border_stays_in_its_column_after_symbols_the_phone_may_size_differently() {
    let cells = ["│", "✓", "a", "📋", "", "│"]
        .iter()
        .map(|symbol| {
            let mut next = cell(symbol, 0, 0, 0);
            next.skip = symbol.is_empty();
            next
        })
        .collect();
    let screen = render(&frame(cells, 6, 1), "1:1".to_owned(), Colors::default());

    assert!(
        screen.ansi.starts_with("\x1b[?25l\x1b[?7l"),
        "autowrap stays off"
    );
    // Each cell after a non-ASCII one is pinned to the daemon's column; ASCII
    // after ASCII is not, so plain text stays compact.
    assert!(screen.ansi.contains("│\x1b[2G✓\x1b[3Ga📋\x1b[6G│"));
}

#[test]
fn rows_are_placed_and_colors_use_the_daemon_encoding() {
    let mut wide = cell("漢", 0x0200_ff00, 0, 1);
    wide.symbol = "漢".to_owned();
    let mut continuation = cell("", 0, 0, 0);
    continuation.skip = true;
    let mut cells = vec![wide, continuation];
    cells.push(cell("\x1b", 0, 0, 0));
    cells.push(cell("x", 0x0100_00c8, 9, 0));
    cells.push(cell("y", 9, 0, 0));
    cells.push(cell("z", 0, 0, 0));
    let mut shaped = frame(cells, 3, 2);
    shaped.cursor = Some(CursorState {
        x: 2,
        y: 1,
        visible: true,
        shape: 0,
    });
    let screen = render(&shaped, "7:9".to_owned(), Colors::default());

    assert!(
        screen
            .ansi
            .starts_with("\x1b[?25l\x1b[?7l\x1b[1;1H\x1b[0;1;38;2;0;255;0m漢\x1b[3G")
    );
    // The escape byte in the pane is drawn as a space, so the phone runs nothing.
    assert!(screen.ansi.contains("\x1b[0m \x1b[0m\x1b[K"));
    assert!(!screen.ansi.contains("\x1b]"));
    // Indexed 200 on bright-black background (named 9), then named 9 as bright-black text.
    assert!(screen.ansi.contains("\x1b[0;38;5;200;100mx"));
    assert!(screen.ansi.contains("\x1b[0;90my"));
    assert!(screen.ansi.contains("\x1b[2;1H"));
    assert!(screen.ansi.ends_with("\x1b[2;3H\x1b[?25h"));
    assert_eq!(
        (screen.cols, screen.rows, screen.revision.as_str()),
        (3, 2, "7:9")
    );
}

#[test]
fn named_colors_map_to_the_sixteen_ansi_codes() {
    let row = vec![
        cell("a", 1, 0, 0),
        cell("b", 9, 0, 0),
        cell("c", 0, 8, 0),
        cell("d", 16, 0, 0),
    ];
    let screen = render(&frame(row, 4, 1), String::new(), Colors::default());
    assert!(screen.ansi.contains("\x1b[0;30ma"));
    assert!(screen.ansi.contains("\x1b[0;90mb"));
    assert!(screen.ansi.contains("\x1b[0;47mc"));
    assert!(screen.ansi.contains("\x1b[0;97md"));
}

#[test]
fn only_known_keys_and_plain_text_reach_a_pane() {
    let typed = |body: Value| parse_input(&body);
    assert_eq!(
        typed(json!({ "text": "ls -la" })),
        Ok(Input::Text("ls -la".to_owned()))
    );
    assert_eq!(
        typed(json!({ "key": "enter" })),
        Ok(Input::Key {
            code: ClientKeyCode::Enter,
            control: false,
        })
    );
    assert_eq!(
        typed(json!({ "key": "char", "char": "c", "ctrl": true })),
        Ok(Input::Key {
            code: ClientKeyCode::Char('c'),
            control: true,
        })
    );
    for refused in [
        json!({ "text": "" }),
        json!({ "text": "rm\n" }),
        json!({ "text": "x".repeat(257) }),
        json!({ "key": "char", "char": "c" }),
        json!({ "key": "char", "char": "C", "ctrl": true }),
        json!({ "key": "enter", "ctrl": true }),
        json!({ "key": "f0" }),
        json!({ "key": "f13" }),
        json!({}),
    ] {
        assert!(typed(refused.clone()).is_err(), "{refused}");
    }
}

#[test]
fn function_and_insert_keys_reach_a_pane() {
    let typed = |body: Value| parse_input(&body);
    assert_eq!(
        typed(json!({ "key": "insert" })),
        Ok(Input::Key {
            code: ClientKeyCode::Insert,
            control: false,
        })
    );
    for number in 1..=12u8 {
        assert_eq!(
            typed(json!({ "key": format!("f{number}") })),
            Ok(Input::Key {
                code: ClientKeyCode::F(number),
                control: false,
            })
        );
    }
}

#[test]
fn allow_terminal_is_read_and_defaults_off() {
    let settings = |text| Settings::parse(text).unwrap();
    assert!(!settings("enabled = true").allow_terminal);
    assert!(settings("allow_terminal = true").allow_terminal);
}

#[test]
fn ctrl_letters_become_control_key_presses() {
    let ClientPaneInputEvent::Key {
        code, modifiers, ..
    } = event(Input::Key {
        code: ClientKeyCode::Char('c'),
        control: true,
    })
    else {
        panic!("a key event");
    };
    assert_eq!((code, modifiers), (ClientKeyCode::Char('c'), 2));
    assert!(matches!(
        event(Input::Text("hi".to_owned())),
        ClientPaneInputEvent::TextCommit(text) if text == "hi"
    ));
}

/// One recorded click: row, offset, row text, screen revision, and whether
/// only the focused pane was shown.
pub(super) type Click = (u16, u32, String, String, bool);

/// Answers the terminal calls and records what was typed.
#[derive(Default)]
pub(super) struct Echo {
    pub(super) clicked: Mutex<Vec<Click>>,
    /// Each pane message that typed, as the daemon would receive it.
    pub(super) messages: Mutex<Vec<Vec<Input>>>,
    /// Refuses the input that would be this many typed, as a full queue would.
    pub(super) refuse_at: Mutex<Option<usize>>,
    pub(super) typed: Mutex<Vec<Input>>,
}

impl Backend for Echo {
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn decide(&self, _ids: &[i64], _approve: bool) -> Result<Value, Failure> {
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

    fn screen(&self, known: Option<&str>, _pane_only: bool) -> Result<Option<Screen>, Failure> {
        if known == Some("1:1") {
            return Ok(None);
        }
        Ok(Some(Screen {
            ansi: "\x1b[1;1Hok".to_owned(),
            colors: Colors {
                background: 0x070d1c,
                palette: [0xf87171; 16],
                ..Default::default()
            },
            cols: 80,
            revision: "1:1".to_owned(),
            rows: 24,
            scroll_max: 0,
            scroll_offset: 0,
        }))
    }

    fn type_in(&self, input: Input, _pane: Option<String>) -> Result<Value, Failure> {
        let mut typed = self.typed.lock().unwrap();
        if *self.refuse_at.lock().unwrap() == Some(typed.len()) {
            return Err(Failure::Refused("queue full".to_owned()));
        }
        typed.push(input);
        Ok(json!({ "queued": true }))
    }

    fn type_all_on(
        &self,
        inputs: Vec<Input>,
        pane: Option<String>,
        _host: Option<&str>,
    ) -> Result<Value, Failure> {
        for input in inputs.iter().cloned() {
            self.type_in(input, pane.clone())?;
        }
        self.messages.lock().unwrap().push(inputs);
        Ok(json!({ "queued": true }))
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

    fn refresh_usage(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn ports(&self) -> Result<Value, Failure> {
        Ok(json!({ "ports": [] }))
    }

    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn send_image(&self, _: Image) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn click(
        &self,
        row: u16,
        offset: u32,
        text: &str,
        revision: &str,
        pane_only: bool,
    ) -> Result<Value, Failure> {
        let click = (row, offset, text.to_owned(), revision.to_owned(), pane_only);
        self.clicked.lock().unwrap().push(click);
        Ok(json!({ "queued": true }))
    }
}

pub(super) struct Fixture {
    pub(super) api: Api,
    pub(super) echo: Arc<Echo>,
    pub(super) now: Instant,
    store: Arc<Store>,
    _dir: tempfile::TempDir,
}

pub(super) fn fixture(settings: Settings) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let echo = Arc::new(Echo::default());
    Fixture {
        api: Api::new(settings, store.clone(), echo.clone()),
        echo,
        now: Instant::now(),
        store,
        _dir: dir,
    }
}

pub(super) fn request(
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Request {
    let mut headers = vec![("host".to_owned(), HOST.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    let body = match body {
        Some(body) => {
            headers.push(("content-type".to_owned(), "application/json".to_owned()));
            headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
            body.to_string().into_bytes()
        }
        None => Vec::new(),
    };
    Request {
        body,
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Fixture {
    pub(super) fn pair(&self) -> String {
        let code = self.store.begin_pairing(self.now).unwrap();
        let body = json!({ "code": code.digits, "name": "Test phone" });
        let answer = self.api.handle(
            &request(Method::Post, "/api/pair", None, Some(&body)),
            self.now,
            1_700_000_000,
        );
        let answer: Value = serde_json::from_slice(&answer.body).unwrap();
        answer["token"].as_str().unwrap().to_owned()
    }

    pub(super) fn send(&self, request: &Request) -> (u16, Value) {
        let response = self.api.handle(request, self.now, 1_700_000_000);
        (
            response.status,
            serde_json::from_slice(&response.body).unwrap_or(Value::Null),
        )
    }
}

pub(super) fn open(bind: IpAddr) -> Settings {
    Settings {
        allow_terminal: true,
        bind,
        enabled: true,
        ..Settings::default()
    }
}

#[test]
fn the_terminal_is_off_unless_the_user_allows_it() {
    let fixture = fixture(Settings::default());
    let token = fixture.pair();
    let (status, body) = fixture.send(&request(Method::Get, "/api/terminal", Some(&token), None));
    assert_eq!(status, 403);
    assert_eq!(body["error"], "terminal_disabled");
    let typed = json!({ "text": "ls" });
    let (status, _) = fixture.send(&request(
        Method::Post,
        "/api/terminal/input",
        Some(&token),
        Some(&typed),
    ));
    assert_eq!(status, 403);
    assert!(fixture.echo.typed.lock().unwrap().is_empty());
}

#[test]
fn a_local_network_address_needs_a_secret_key_to_serve_the_terminal() {
    let fixture = fixture(open(LAN));
    let token = fixture.pair();
    let (status, body) = fixture.send(&request(Method::Get, "/api/terminal", Some(&token), None));
    assert_eq!(status, 403);
    assert_eq!(body["error"], "terminal_network");
}

pub(super) const KEY: &str = "correct-horse-battery";

pub(super) fn keyed(bind: IpAddr) -> Settings {
    Settings::parse(&format!(
        "enabled = true\nallow_terminal = true\nbind = \"{bind}\"\nterminal_secret = \"{KEY}\""
    ))
    .unwrap()
}

pub(super) fn with_key(mut request: Request, key: &str) -> Request {
    request
        .headers
        .push(("x-ofa-terminal-secret".to_owned(), key.to_owned()));
    request
}

#[test]
fn a_secret_key_opens_the_terminal_on_a_local_network_and_a_wrong_one_does_not() {
    let fixture = fixture(keyed(LAN));
    let token = fixture.pair();
    let get = || request(Method::Get, "/api/terminal", Some(&token), None);
    for _ in 0..12 {
        let (status, body) = fixture.send(&get());
        assert_eq!((status, &body["error"]), (403, &json!("terminal_secret")));
    }
    let (status, _) = fixture.send(&with_key(get(), "wrong-wrong-wrong-x"));
    assert_eq!(status, 403);
    let typed = json!({ "text": "ls" });
    let input = request(
        Method::Post,
        "/api/terminal/input",
        Some(&token),
        Some(&typed),
    );
    assert_eq!(fixture.send(&input).0, 403);
    assert!(fixture.echo.typed.lock().unwrap().is_empty());
    assert_eq!(fixture.send(&with_key(get(), KEY)).0, 200);
    assert_eq!(fixture.send(&with_key(input, KEY)).0, 200);
}

#[test]
fn wrong_secret_keys_lock_the_api_out() {
    let fixture = fixture(keyed(LAN));
    let token = fixture.pair();
    for _ in 0..10 {
        fixture.send(&with_key(
            request(Method::Get, "/api/terminal", Some(&token), None),
            "guess-guess-guess-1",
        ));
    }
    let (status, _) = fixture.send(&with_key(
        request(Method::Get, "/api/terminal", Some(&token), None),
        KEY,
    ));
    assert_eq!(status, 429);
}

#[test]
fn a_secret_key_must_be_long_enough_and_stays_out_of_debug() {
    assert!(Settings::parse("terminal_secret = \"short\"").is_err());
    let settings = keyed(LAN);
    assert!(!format!("{settings:?}").contains(KEY));
    assert!(
        Settings::default().terminal_secret.matches("") && !settings.terminal_secret.matches("")
    );
}

#[test]
fn tailscale_serves_a_screen_skips_an_unchanged_one_and_takes_input() {
    let fixture = fixture(open(IpAddr::V4(Ipv4Addr::new(100, 66, 48, 9))));
    let token = fixture.pair();
    let (status, body) = fixture.send(&request(Method::Get, "/api/terminal", Some(&token), None));
    assert_eq!(status, 200);
    assert_eq!(body["revision"], "1:1");
    assert_eq!(body["screen"], "\x1b[1;1Hok");

    let mut again = request(Method::Get, "/api/terminal", Some(&token), None);
    again
        .headers
        .push(("x-ofa-screen".to_owned(), "1:1".to_owned()));
    let (status, body) = fixture.send(&again);
    assert_eq!((status, &body["unchanged"]), (200, &json!(true)));

    let key = json!({ "key": "char", "char": "c", "ctrl": true });
    let (status, _) = fixture.send(&request(
        Method::Post,
        "/api/terminal/input",
        Some(&token),
        Some(&key),
    ));
    assert_eq!(status, 200);
    let bad = json!({ "key": "rm" });
    let (status, _) = fixture.send(&request(
        Method::Post,
        "/api/terminal/input",
        Some(&token),
        Some(&bad),
    ));
    assert_eq!(status, 400);
    assert_eq!(
        *fixture.echo.typed.lock().unwrap(),
        vec![Input::Key {
            code: ClientKeyCode::Char('c'),
            control: true,
        }]
    );
}

#[test]
fn only_tailscale_ula_and_loopback_skip_the_terminal_secret() {
    use super::super::config::tailnet_or_loopback;
    for ok in [
        "::1",
        "127.0.0.1",
        "100.100.1.1",
        "fd7a:115c:a1e0::1",
        "fd7a:115c:a1e0:ab12::1",
    ] {
        assert!(tailnet_or_loopback(ok.parse().unwrap()), "{ok}");
    }
    for bad in [
        "fd7a::1",
        "fd7a:115c:a1e1::1",
        "fd00::1",
        "192.168.1.25",
        "100.128.0.1",
    ] {
        assert!(!tailnet_or_loopback(bad.parse().unwrap()), "{bad}");
    }
}

#[test]
fn a_screen_carries_the_theme_colors_as_hex() {
    let fixture = fixture(open(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let token = fixture.pair();
    let (status, body) = fixture.send(&request(Method::Get, "/api/terminal", Some(&token), None));
    assert_eq!(status, 200);
    assert_eq!(body["theme"]["background"], "#070d1c");
    let palette = body["theme"]["palette"].as_array().unwrap();
    assert_eq!(palette.len(), 16);
    assert!(palette.iter().all(|c| c == "#f87171"));
    for key in ["background", "cursor", "foreground"] {
        let color = body["theme"][key].as_str().unwrap();
        assert!(color.len() == 7 && color.starts_with('#'), "{key}: {color}");
    }
}
