//! A device's kind comes from where it paired, never from what it sends: a
//! pairing on the peer listener is a peer, whose token works only there and
//! whose writes need the terminal secret set and sent. Unapproved, SSH-origin
//! and peer devices live in a second file an older OFA never reads, so a
//! downgrade drops them, and approval is what opens the rest of the routes.
use super::api::{HOST, Stub, request};
use crate::remote::{
    Error,
    api::Api,
    config::Settings,
    devices::{Kind, MAX_DEVICES, Origin, Store},
    http::{Listener, Method, Request},
    report::Report,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::{IpAddr, Ipv4Addr},
    path::Path,
    sync::Arc,
    time::Instant,
};

const SECRET: &str = "a-long-enough-secret-key";
const MAIN_FILE: &str = "remote-devices.json";
const EXT_FILE: &str = "remote-devices-ext.json";

fn on(mut request: Request, listener: Listener) -> Request {
    request.listener = listener;
    request.peer = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
    request
}

struct Host {
    api: Api,
    dir: tempfile::TempDir,
    now: Instant,
    store: Arc<Store>,
}

impl Host {
    fn new(settings: Settings) -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self::in_dir(settings, dir)
    }

    fn in_dir(settings: Settings, dir: tempfile::TempDir) -> Self {
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let api = Api::new(settings, store.clone(), Arc::new(Stub::default()));
        Self {
            api,
            dir,
            now: Instant::now(),
            store,
        }
    }

    /// Pairs through `listener` with `extra` fields in the body; the token.
    fn pair(&self, listener: Listener, extra: &Value) -> String {
        let code = self.store.begin_pairing(self.now).unwrap();
        let mut body = json!({ "code": code.digits, "name": "Device" });
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        let body = body.to_string();
        let answer = self.api.handle(
            &on(
                request(Method::Post, "/api/pair", HOST, None, Some(&body)),
                listener,
            ),
            self.now,
            1_700_000_000,
        );
        assert_eq!(
            answer.status,
            200,
            "{}",
            String::from_utf8_lossy(&answer.body)
        );
        let paired: Value = serde_json::from_slice(&answer.body).unwrap();
        paired["token"].as_str().unwrap().to_owned()
    }

    fn call(
        &self,
        listener: Listener,
        method: Method,
        path: &str,
        token: &str,
        secret: Option<&str>,
    ) -> (u16, Value) {
        let body = (method == Method::Post).then_some("{}");
        let mut request = on(request(method, path, HOST, Some(token), body), listener);
        if let Some(secret) = secret {
            request
                .headers
                .push(("x-ofa-terminal-secret".into(), secret.into()));
        }
        let answer = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
        (answer.status, body)
    }

    fn file(&self, name: &str) -> Value {
        let path = self.dir.path().join(name);
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Value::Null)
    }
}

fn with_secret() -> Settings {
    Settings {
        terminal_secret: toml::from_str::<Settings>(&format!("terminal_secret = \"{SECRET}\""))
            .unwrap()
            .terminal_secret,
        ..Settings::default()
    }
}

fn ids(file: &Value) -> Vec<String> {
    file["devices"]
        .as_array()
        .map(|devices| {
            devices
                .iter()
                .map(|device| device["id"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_pairing_on_the_peer_listener_is_a_peer_kept_in_the_second_file() {
    let host = Host::new(Settings::default());
    host.pair(Listener::Main, &json!({}));
    host.pair(Listener::Peer, &json!({}));
    let devices = host.store.devices();
    let phone = devices.iter().find(|d| d.kind == Kind::Phone).unwrap();
    let peer = devices.iter().find(|d| d.kind == Kind::Peer).unwrap();
    assert_eq!((peer.origin, peer.approved), (Origin::Screen, true));
    assert_eq!(ids(&host.file(MAIN_FILE)), std::slice::from_ref(&phone.id));
    assert_eq!(ids(&host.file(EXT_FILE)), std::slice::from_ref(&peer.id));
    assert_eq!(host.file(EXT_FILE)["devices"][0]["kind"], "peer");
}

#[test]
fn an_older_reader_of_the_first_file_sees_only_screen_paired_phones_in_its_format() {
    let host = Host::new(Settings::default());
    host.pair(Listener::Main, &json!({}));
    host.pair(Listener::Peer, &json!({}));
    let main = host.file(MAIN_FILE);
    let devices = main["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 1);
    let keys: Vec<&str> = devices[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    // Today's keys exactly: an older OFA ignores extra keys and would take an
    // unapproved device for a full phone.
    assert_eq!(keys, ["created", "id", "name", "token_sha256"]);
}

#[test]
fn the_device_cap_spans_both_files() {
    let host = Host::new(Settings::default());
    for _ in 0..MAX_DEVICES - 1 {
        host.pair(Listener::Main, &json!({}));
    }
    host.pair(Listener::Peer, &json!({}));
    let code = host.store.begin_pairing(host.now).unwrap();
    assert!(matches!(
        host.store.redeem(&code.digits, "x", host.now, 1),
        Err(Error::DeviceLimit { .. })
    ));
    let reopened = Store::open(Some(host.dir.path().to_owned()));
    assert_eq!(reopened.devices().len(), MAX_DEVICES);
}

#[test]
fn a_device_cannot_choose_its_kind_origin_or_approval() {
    let host = Host::new(Settings::default());
    host.pair(
        Listener::Main,
        &json!({ "kind": "peer", "origin": "ssh", "approved": false }),
    );
    let device = &host.store.devices()[0];
    assert_eq!(
        (device.kind, device.origin, device.approved),
        (Kind::Phone, Origin::Screen, true)
    );
}

#[test]
fn a_peer_token_works_only_on_the_peer_listener() {
    let host = Host::new(Settings::default());
    let token = host.pair(Listener::Peer, &json!({}));
    let (status, body) = host.call(Listener::Main, Method::Get, "/api/overview", &token, None);
    assert_eq!(
        (status, body["error"].clone()),
        (401, json!("unauthorized"))
    );
    let (status, _) = host.call(Listener::Peer, Method::Get, "/api/overview", &token, None);
    assert_eq!(status, 200);
}

#[test]
fn a_peer_write_needs_the_secret_set_and_sent_even_on_a_tailnet_bind() {
    let tailnet = Settings {
        bind: "100.101.102.103".parse().unwrap(),
        ..Settings::default()
    };
    let host = Host::new(tailnet);
    let peer = host.pair(Listener::Peer, &json!({}));
    let (status, body) = host.call(Listener::Peer, Method::Post, "/api/stop", &peer, None);
    assert_eq!(
        (status, body["error"].clone()),
        (403, json!("secret_required"))
    );
    // A phone's write on the same bind is unchanged.
    let phone = host.pair(Listener::Main, &json!({}));
    let (status, _) = host.call(Listener::Main, Method::Post, "/api/stop", &phone, None);
    assert_ne!(status, 403);

    let host = Host::new(with_secret());
    let peer = host.pair(Listener::Peer, &json!({}));
    for given in [None, Some("wrong-secret-key-value")] {
        let (status, body) = host.call(Listener::Peer, Method::Post, "/api/stop", &peer, given);
        assert_eq!(
            (status, body["error"].clone()),
            (403, json!("terminal_secret"))
        );
    }
    let (status, _) = host.call(
        Listener::Peer,
        Method::Post,
        "/api/stop",
        &peer,
        Some(SECRET),
    );
    assert_ne!(status, 403);
    // Reads need no secret.
    let (status, _) = host.call(Listener::Peer, Method::Get, "/api/overview", &peer, None);
    assert_eq!(status, 200);
}

/// Writes a second file holding one unapproved SSH-paired peer whose token
/// is `token`.
fn unapproved_peer(dir: &Path, token: &str) {
    let digest: String = Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let ext = json!({ "devices": [{
        "approved": false,
        "created": 1,
        "id": "ssh-peer",
        "kind": "peer",
        "name": "Peer",
        "origin": "ssh",
        "token_sha256": digest,
    }]});
    std::fs::write(dir.join(EXT_FILE), ext.to_string()).unwrap();
}

#[test]
fn an_unapproved_device_gets_only_the_any_routes_until_approved() {
    let dir = tempfile::tempdir().unwrap();
    unapproved_peer(dir.path(), "peer-token");
    let host = Host::in_dir(with_secret(), dir);
    let device = &host.store.devices()[0];
    assert_eq!(
        (device.kind, device.origin, device.approved),
        (Kind::Peer, Origin::Ssh, false)
    );
    let call = |method, path| host.call(Listener::Peer, method, path, "peer-token", Some(SECRET));
    let (status, body) = call(Method::Post, "/api/decide");
    assert_eq!(
        (status, body["error"].clone()),
        (403, json!("needs_approval"))
    );
    // A group path asked with a method it has no row for is the strictest.
    let (status, body) = call(Method::Get, "/api/tasks/7/cancel");
    assert_eq!(
        (status, body["error"].clone()),
        (403, json!("needs_approval"))
    );
    assert_eq!(call(Method::Get, "/api/overview").0, 200);
    assert_ne!(call(Method::Post, "/api/stop").0, 403);

    assert!(host.store.approve("ssh-peer"));
    let (status, body) = call(Method::Post, "/api/decide");
    assert_ne!(body["error"], json!("needs_approval"), "{status}");
    // Approved, it stays in the second file.
    host.store.save().unwrap();
    assert_eq!(ids(&host.file(EXT_FILE)), ["ssh-peer"]);
    assert!(ids(&host.file(MAIN_FILE)).is_empty());
}

#[test]
fn a_damaged_second_file_drops_its_devices_and_keeps_the_phones() {
    let host = Host::new(Settings::default());
    host.pair(Listener::Main, &json!({}));
    host.pair(Listener::Peer, &json!({}));
    std::fs::write(host.dir.path().join(EXT_FILE), b"{damaged").unwrap();
    let reopened = Store::open(Some(host.dir.path().to_owned()));
    let devices = reopened.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].kind, Kind::Phone);
}

#[test]
fn the_first_file_only_ever_holds_approved_screen_paired_phones() {
    let dir = tempfile::tempdir().unwrap();
    let main = json!({ "devices": [{
        "approved": false,
        "created": 1,
        "id": "edited",
        "kind": "peer",
        "name": "Phone",
        "origin": "ssh",
        "token_sha256": "00",
    }]});
    std::fs::write(dir.path().join(MAIN_FILE), main.to_string()).unwrap();
    let store = Store::open(Some(dir.path().to_owned()));
    let device = &store.devices()[0];
    assert_eq!(
        (device.kind, device.origin, device.approved),
        (Kind::Phone, Origin::Screen, true)
    );
}

#[test]
fn remote_status_reports_kind_approval_and_the_peer_port() {
    let dir = tempfile::tempdir().unwrap();
    unapproved_peer(dir.path(), "peer-token");
    let settings = dir.path().join("ofa-remote.toml");
    std::fs::write(&settings, "enabled = true\npeer_link = true\n").unwrap();
    let report = Report::from(Some(&settings), Some(dir.path().to_owned()));
    assert_eq!(report.peer_port, Some(7879));
    assert!(report.peer_link);
    let peer = &report.phones[0];
    assert_eq!((peer.kind, peer.approved), (Kind::Peer, false));
    assert!(
        report.describe().contains("not approved"),
        "{}",
        report.describe()
    );
}
