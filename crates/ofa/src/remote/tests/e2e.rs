//! The real server, the real API, and a phone's whole conversation over a
//! socket: pair, read, decide, stop, forget.
use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Handler, bind, serve},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Fixed;

impl Backend for Fixed {
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({ "workspaces": [{ "label": "app", "branch": "main", "status": "working" }] }))
    }

    fn decide(&self, ids: &[i64], approve: bool) -> Result<Value, Failure> {
        Ok(json!({ "accepted": ids.len(), "approve": approve }))
    }

    fn overview(&self) -> Result<Value, Failure> {
        Ok(json!({ "company": "Shop", "mode": "auto", "waiting": 1 }))
    }

    fn queue(&self) -> Result<Value, Failure> {
        Ok(json!({ "items": [{ "id": 4, "label": "Dispatch", "reason": "ready" }] }))
    }

    fn stop(&self) -> Result<Value, Failure> {
        Ok(json!({ "message": "stopped" }))
    }

    fn screen(&self, _known: Option<&str>, _pane_only: bool) -> Result<Option<Screen>, Failure> {
        Ok(None)
    }

    fn type_in(&self, _input: Input, _pane: Option<String>) -> Result<Value, Failure> {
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

    fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
}

/// One request, one connection; the status and the JSON body.
fn call(
    address: SocketAddr,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> (u16, Value) {
    let body = body.map(Value::to_string);
    let mut text = format!(
        // One request per connection: without `close` the server keeps it open.
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
        address.port()
    );
    if let Some(token) = token {
        text.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if let Some(body) = &body {
        text.push_str(&format!(
            "Content-Type: application/json\r\nX-OFA-Remote: 1\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    text.push_str("\r\n");
    text.push_str(body.as_deref().unwrap_or(""));
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(text.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
    let json = answer
        .split_once("\r\n\r\n")
        .map_or(Value::Null, |(_, body)| {
            serde_json::from_str(body).unwrap_or(Value::Null)
        });
    (status, json)
}

#[test]
fn a_phone_pairs_reads_decides_stops_and_forgets_over_a_socket() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = Settings {
        allow_approve: true,
        port: address.port(),
        ..Settings::default()
    };
    let api = Arc::new(Api::new(settings, store.clone(), Arc::new(Fixed)));
    let answering = api.clone();
    let handler =
        Handler::new(move |request| answering.reply(request, Instant::now(), 1_700_000_000))
            .admitting(move |request| api.admit(request, Instant::now()));
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let thread = std::thread::spawn(move || {
        serve(
            &listener,
            crate::remote::http::Listener::Main,
            &Arc::default(),
            &handler,
            &serving,
        )
    });

    let (status, page) = call(address, "GET", "/", None, None);
    assert_eq!((status, page), (200, Value::Null));
    assert_eq!(
        call(address, "GET", "/api/overview", Some("nope"), None).0,
        401
    );

    let code = store.begin_pairing(Instant::now()).unwrap();
    let (status, paired) = call(
        address,
        "POST",
        "/api/pair",
        None,
        Some(&json!({ "code": code.digits, "name": "Pixel" })),
    );
    assert_eq!(status, 200, "{paired}");
    let token = paired["token"].as_str().unwrap().to_owned();

    let (_, overview) = call(address, "GET", "/api/overview", Some(&token), None);
    assert_eq!(
        (overview["company"].as_str(), overview["approve"].as_bool()),
        (Some("Shop"), Some(true))
    );
    assert_eq!(overview["device"], "Pixel");
    let (_, queue) = call(address, "GET", "/api/queue", Some(&token), None);
    assert_eq!(queue["items"][0]["id"], 4);
    let (_, agents) = call(address, "GET", "/api/agents", Some(&token), None);
    assert_eq!(agents["workspaces"][0]["status"], "working");
    let (status, decided) = call(
        address,
        "POST",
        "/api/decide",
        Some(&token),
        Some(&json!({ "ids": [4], "approve": true })),
    );
    assert_eq!((status, decided["accepted"].as_i64()), (200, Some(1)));
    let (_, stopped) = call(address, "POST", "/api/stop", Some(&token), Some(&json!({})));
    assert_eq!(stopped["message"], "stopped");

    let (status, _) = call(
        address,
        "POST",
        "/api/unpair",
        Some(&token),
        Some(&json!({})),
    );
    assert_eq!(status, 200);
    assert_eq!(
        call(address, "GET", "/api/overview", Some(&token), None).0,
        401
    );
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}
