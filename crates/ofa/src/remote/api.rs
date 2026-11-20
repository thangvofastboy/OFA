//! The phone's API: routes, authentication, and the limits around them. It
//! answers from a [`Backend`], which the app implements by asking its UI
//! thread, so everything here is plain data in and out and tests with a stub.
//!
//! Every request must name a permitted `Host`, which stops a web page on
//! another origin reaching OFA through DNS rebinding. State-changing requests
//! must be JSON and carry `X-OFA-Remote: 1`, which a cross-site form cannot
//! send. All but pairing need `Authorization: Bearer <device token>`. Ten
//! failed pairings or tokens within a minute close the door for a minute to
//! the address that made them, so one host cannot lock every phone out.
use super::{
    Error, assets,
    config::{Settings, permitted, tailnet_or_loopback},
    desk,
    devices::{Device, Store},
    files, health,
    http::{FILE_PATH, IMAGE_PATH, MAX_BODY, Method, Reply, Request, Response, Stream},
    lockout::Lockout,
    pane_attach::{Attachable, Attaches, Size},
    screen::MAX_PANE_ID,
    share,
    stream::{self, Slot, Terminal, Timing},
    tab_rename,
    terminal::{self, Input, Screen},
};
use crate::{
    controls::Command,
    navigation::{NavigationTarget, OwnedNavigationTarget},
};
use serde_json::{Value, json};
use std::{
    net::IpAddr,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, atomic::AtomicUsize},
    time::Instant,
};

/// The live feed: a stream of state and terminal changes.
const STREAM_PATH: &str = "/api/stream";
/// Set to `1` on the feed to ask for the terminal as well.
const TERMINAL_HEADER: &str = "x-ofa-terminal";
/// Set to `focused` to see only the focused pane rather than the whole tab.
const PANE_HEADER: &str = "x-ofa-pane";
/// The longest profile name the phone may send.
const MAX_PROFILE_NAME: usize = 64;
/// The most lines one scroll request moves: enough to reach the top of a long
/// history in one go, within the u16 a wheel event carries.
const MAX_SCROLL: i64 = 5_000;
/// A click's limits: the rows the phone keeps, and a row's text, which is a
/// few hundred cells at most.
const MAX_CLICK_ROWS: u64 = 500;
const MAX_CLICK_OFFSET: u64 = 4_096;
const MAX_CLICK_TEXT: usize = 4_096;
/// The longest screen revision a click may name; a real one is far shorter.
const MAX_CLICK_REVISION: usize = 256;

fn pane_only(request: &Request) -> bool {
    request.header(PANE_HEADER) == Some("focused")
}

const MAX_IDS: usize = 50;
const MAX_CODE: usize = 12;
const MAX_NAME: usize = 80;
const MAX_MESSAGE: usize = 200;

/// A picture's format, from its content type, checked against its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageKind {
    Jpeg,
    Png,
    Webp,
}

impl ImageKind {
    fn from_mime(mime: &str) -> Option<Self> {
        match mime.split(';').next().map(str::trim) {
            Some("image/jpeg") => Some(Self::Jpeg),
            Some("image/png") => Some(Self::Png),
            Some("image/webp") => Some(Self::Webp),
            _ => None,
        }
    }

    /// Whether `bytes` start as this format's files do.
    pub(crate) fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Jpeg => bytes.starts_with(&[0xff, 0xd8, 0xff]),
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Webp => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        }
    }
}

/// A picture the phone sends to a pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) kind: ImageKind,
    pub(crate) bytes: Vec<u8>,
    /// The pane to paste into; the focused one without it.
    pub(crate) pane: Option<String>,
}

/// Why the app could not answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The app is busy with an earlier call.
    Busy,
    /// The app did not answer in time, or has nothing to answer from.
    Unavailable,
    /// The app declined, with the reason it gives.
    Refused(String),
}

/// What the phone's calls ask of the app.
pub(crate) trait Backend: Send + Sync {
    fn agents(&self) -> Result<Value, Failure>;
    /// Approves or rejects the waiting proposals `ids` of the active company.
    fn decide(&self, ids: &[i64], approve: bool) -> Result<Value, Failure>;
    fn overview(&self) -> Result<Value, Failure>;
    fn queue(&self) -> Result<Value, Failure>;
    /// The autopilot's emergency stop.
    fn stop(&self) -> Result<Value, Failure>;
    /// The focused terminal, or `None` when its revision is still `known`.
    /// With `pane_only`, only the focused pane rather than the whole tab.
    fn screen(&self, known: Option<&str>, pane_only: bool) -> Result<Option<Screen>, Failure>;
    /// Types `input` into the pane `pane`, or the focused one without it.
    fn type_in(&self, input: Input, pane: Option<String>) -> Result<Value, Failure>;
    /// Switches the computer to a workspace, tab or agent pane.
    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure>;
    /// Runs one of the commands in `desk::ALLOWED`: open a workspace, tab or split.
    fn run(&self, command: Command) -> Result<Value, Failure>;
    /// Scrolls the focused pane, up into its history when `lines` is positive.
    fn scroll(&self, lines: i16) -> Result<Value, Failure>;
    /// Clicks at UTF-16 `offset` of row `row` of the terminal the phone was
    /// shown, `text` being that row as it showed it and `revision` that screen's.
    fn click(
        &self,
        row: u16,
        offset: u32,
        text: &str,
        revision: &str,
        pane_only: bool,
    ) -> Result<Value, Failure>;
    /// Reads plan usage again.
    fn refresh_usage(&self) -> Result<Value, Failure>;
    /// This machine's listening ports, to open as web pages on the phone.
    fn ports(&self) -> Result<Value, Failure>;
    /// Pastes a picture into the pane `pane`, or the focused one, as the
    /// computer's own image paste does.
    fn send_image(&self, image: Image) -> Result<Value, Failure>;
    /// Pastes the file at `path`, which the phone sent, into the pane `pane`
    /// or the focused one, as dropping it on the terminal does.
    fn paste_file(&self, path: PathBuf, pane: Option<String>) -> Result<Value, Failure>;
    /// Switches the Claude account Claude Code starts from to profile `name`.
    fn switch_profile(&self, name: &str) -> Result<Value, Failure>;
    /// The focused checkout's uncommitted changes, as `review::changes`
    /// lists them; a code change is as private as the terminal.
    fn changes(&self) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
    /// The focused pane a phone may attach to; `None` keeps it on [`Backend::screen`].
    fn attachable(&self) -> Option<Attachable> {
        None
    }
    /// Renames the tab `tab_id` of this machine's session to `name`, which the
    /// route has already trimmed and bounded.
    fn rename_tab(&self, _tab_id: &str, _name: &str) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
}

pub(crate) struct Api {
    attaches: Attaches,
    backend: Arc<dyn Backend>,
    health: health::Health,
    lockout: Mutex<Lockout>,
    /// When the phone last scrolled; the live feed samples faster after it.
    scrolled: Mutex<Option<Instant>>,
    settings: Settings,
    store: Arc<Store>,
    streams: Arc<AtomicUsize>,
    shares: share::Shares,
}

fn json_response(status: u16, body: &Value) -> Response {
    Response {
        body: body.to_string().into_bytes(),
        headers: vec![
            ("Content-Type", "application/json".to_owned()),
            ("Cache-Control", "no-store".to_owned()),
            ("X-Content-Type-Options", "nosniff".to_owned()),
            ("Referrer-Policy", "no-referrer".to_owned()),
        ],
        status,
    }
}

fn error(status: u16, code: &str, message: &str) -> Response {
    json_response(status, &json!({ "error": code, "message": message }))
}

/// The refusal for a `Host` this server does not serve.
fn host_refused() -> Response {
    error(403, "host", "This address is not one OFA serves")
}

/// The terminal's JSON, as the phone reads it, with `unchanged` false.
pub(super) fn screen_body(screen: &Screen) -> Value {
    json!({
        "unchanged": false,
        "revision": screen.revision,
        "cols": screen.cols,
        "rows": screen.rows,
        "screen": screen.ansi,
        "theme": screen.colors.to_json(),
    })
}

/// Whether the `Host` header names this server by an address or name it
/// accepts, on the port it listens on.
pub(super) fn host_allowed(settings: &Settings, host: &str) -> bool {
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        (inside, after.strip_prefix(':'))
    } else {
        match host.split_once(':') {
            Some((name, port)) if !port.contains(':') => (name, Some(port)),
            Some(_) => return false,
            None => (host, None),
        }
    };
    let port_ok = match port {
        Some(port) => port.parse::<u16>().is_ok_and(|port| port == settings.port),
        None => settings.port == 80,
    };
    if !port_ok {
        return false;
    }
    match name.parse::<IpAddr>() {
        Ok(ip) => permitted(ip),
        Err(_) => {
            name.eq_ignore_ascii_case("localhost")
                || settings
                    .allowed_hosts
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(name))
        }
    }
}

impl Api {
    pub(crate) fn new(settings: Settings, store: Arc<Store>, backend: Arc<dyn Backend>) -> Self {
        Self {
            attaches: Attaches::default(),
            backend,
            health: health::Health::local(),
            lockout: Mutex::new(Lockout::default()),
            scrolled: Mutex::new(None),
            settings,
            store,
            streams: Arc::new(AtomicUsize::new(0)),
            shares: share::Shares::default(),
        }
    }

    /// Replaces the sampler behind `/api/health`, which tests do not want
    /// reading the real machine.
    #[cfg(test)]
    pub(super) fn with_health(mut self, health: health::Health) -> Self {
        self.health = health;
        self
    }

    fn host_permitted(&self, request: &Request) -> bool {
        request
            .header("host")
            .is_some_and(|host| host_allowed(&self.settings, host))
    }

    /// The paired phone behind the request's token. A missing or unknown token
    /// counts toward the lockout.
    fn authenticate(&self, request: &Request, now: Instant) -> Result<Device, Response> {
        if self.locked(now, request.peer) {
            return Err(error(
                429,
                "locked",
                "Too many failed attempts; wait a minute",
            ));
        }
        let token = request
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim);
        match token.and_then(|token| self.store.authenticate(token, now, request.peer)) {
            Some(device) => Ok(device),
            None => {
                self.fail(now, request.peer);
                Err(error(401, "unauthorized", "Pair this phone again"))
            }
        }
    }

    /// The overview tab's data for the phone named `device`.
    pub(super) fn overview_for(&self, device: &str) -> Result<Value, Failure> {
        self.backend.overview().map(|mut overview| {
            overview["approve"] = self.settings.allow_approve.into();
            overview["device"] = device.into();
            overview
        })
    }

    pub(super) fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }

    pub(super) fn last_scroll(&self) -> Option<Instant> {
        *self.scrolled.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn locked(&self, now: Instant, peer: Option<IpAddr>) -> bool {
        self.lockout
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .locked(now, peer)
    }

    fn fail(&self, now: Instant, peer: Option<IpAddr>) {
        self.lockout
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fail(now, peer);
    }

    /// Answers `request` or, for the live feed, starts it. `now` and `unix` are
    /// the clock, passed in.
    pub(crate) fn reply(self: &Arc<Self>, request: &Request, now: Instant, unix: i64) -> Reply {
        if request.method != Method::Get || request.path != STREAM_PATH {
            return Reply::Response(self.handle(request, now, unix));
        }
        match self.open_stream(request, now) {
            Ok(run) => Reply::Stream(run),
            Err(response) => Reply::Response(response),
        }
    }

    /// Checks the feed's request as any call's, then returns what writes it.
    /// Its terminal part is judged here, once, against the request's secret.
    fn open_stream(self: &Arc<Self>, request: &Request, now: Instant) -> Result<Stream, Response> {
        if !self.host_permitted(request) {
            return Err(host_refused());
        }
        let device = self.authenticate(request, now)?;
        let Some(slot) = Slot::take(&self.streams) else {
            return Err(error(503, "busy", "Too many live views are open"));
        };
        let terminal = if request.header(TERMINAL_HEADER) == Some("1") {
            match self.terminal_gate(request, now) {
                Ok(()) => Terminal::On {
                    pane_only: pane_only(request),
                },
                Err(refused) => Terminal::Refused(refused),
            }
        } else {
            Terminal::Off
        };
        let api = self.clone();
        Ok(Box::new(
            move |out: &mut dyn std::io::Write, present: &mut dyn FnMut() -> bool| {
                let _slot = slot;
                // A phone forgotten while its feed is open loses it at the next
                // turn, as its token stops working for every other call.
                let mut present = || api.store.is_paired(&device.id) && present();
                let _ = stream::run(
                    &api,
                    &device.name,
                    terminal,
                    Timing::LIVE,
                    out,
                    &mut present,
                );
            },
        ))
    }

    /// Answers `request`; `now` and `unix` are the clock, passed in.
    pub(crate) fn handle(&self, request: &Request, now: Instant, unix: i64) -> Response {
        if !self.host_permitted(request) {
            return host_refused();
        }
        if let Some(asset) = assets::find(&request.path) {
            return match request.method {
                Method::Get => asset.response(),
                Method::Post => error(405, "method", "Use GET"),
            };
        }
        if !request.path.starts_with("/api/") {
            return error(404, "not_found", "Not found");
        }
        if request.method == Method::Post {
            // A picture is sent as its bytes; every other write as JSON. Both
            // need the custom header a cross-site form cannot send.
            let kind = request.header("content-type").map(str::to_ascii_lowercase);
            let allowed = if request.path == IMAGE_PATH {
                kind.as_deref().and_then(ImageKind::from_mime).is_some()
            } else if request.path == FILE_PATH {
                kind.is_some_and(|kind| kind.starts_with("application/octet-stream"))
            } else {
                kind.is_some_and(|kind| kind.starts_with("application/json"))
            };
            if !allowed || request.header("x-ofa-remote") != Some("1") {
                return error(400, "bad_request", "Send JSON with the X-OFA-Remote header");
            }
        }
        if request.path == "/api/pair" {
            return match request.method {
                Method::Post => self.pair(request, now, unix),
                Method::Get => error(405, "method", "Use POST"),
            };
        }
        match self.authenticate(request, now) {
            Ok(device) => self.authorized(request, &device, now),
            Err(response) => response,
        }
    }

    fn authorized(&self, request: &Request, device: &Device, now: Instant) -> Response {
        let get = request.method == Method::Get;
        let result = match (request.path.as_str(), get) {
            ("/api/overview", true) => self.overview_for(&device.name),
            ("/api/queue", true) => self.backend.queue(),
            ("/api/health", true) => {
                return match self.health.read(now) {
                    Some(reading) => json_response(200, &reading),
                    None => error(503, "unavailable", "This computer's load could not be read"),
                };
            }
            ("/api/agents", true) => self.backend.agents(),
            ("/api/stop", false) => self.backend.stop(),
            ("/api/decide", false) => return self.decide(request),
            ("/api/terminal", true) => return self.screen(request, now),
            ("/api/terminal/input", false) => return self.type_in(request, now),
            ("/api/terminal/focus", false) => return self.focus(request, now),
            ("/api/command", false) => return self.create(request, now),
            ("/api/tabs/rename", false) => return self.rename_tab(request, now),
            (IMAGE_PATH, false) => return self.image(request, now),
            (FILE_PATH, false) => return self.file(request, now),
            ("/api/ports", true) => return self.ports(request, now),
            ("/api/changes", true) => {
                if let Err(response) = self.terminal_gate(request, now) {
                    return response;
                }
                self.backend.changes()
            }
            ("/api/share", false) => return self.share(request, now, true),
            ("/api/unshare", false) => return self.share(request, now, false),
            ("/api/terminal/scroll", false) => return self.scroll(request, now),
            ("/api/terminal/click", false) => return self.click(request, now),
            ("/api/usage/refresh", false) => self.backend.refresh_usage(),
            ("/api/profile", false) => return self.switch_profile(request),
            ("/api/unpair", false) => {
                self.store.revoke(&device.id);
                let saved = self.store.save();
                return json_response(200, &json!({ "unpaired": true, "saved": saved.is_ok() }));
            }
            (
                "/api/overview" | "/api/queue" | "/api/agents" | "/api/terminal" | "/api/changes"
                | "/api/health",
                false,
            ) => {
                return error(405, "method", "Use GET");
            }
            (
                "/api/stop"
                | "/api/decide"
                | "/api/unpair"
                | "/api/terminal/input"
                | "/api/terminal/focus"
                | "/api/terminal/scroll"
                | "/api/terminal/click"
                | "/api/usage/refresh"
                | "/api/profile"
                | "/api/command"
                | "/api/tabs/rename"
                | "/api/share"
                | "/api/unshare"
                | IMAGE_PATH
                | FILE_PATH,
                true,
            ) => {
                return error(405, "method", "Use POST");
            }
            _ => return error(404, "not_found", "Not found"),
        };
        match result {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    fn pair(&self, request: &Request, now: Instant, unix: i64) -> Response {
        if self.locked(now, request.peer) {
            return error(429, "locked", "Too many failed attempts; wait a minute");
        }
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"code\", \"name\"}");
        };
        let (Some(code), name) = (
            body.get("code").and_then(Value::as_str),
            body.get("name").and_then(Value::as_str).unwrap_or(""),
        ) else {
            return error(400, "bad_request", "Send {\"code\", \"name\"}");
        };
        if code.len() > MAX_CODE || name.chars().count() > MAX_NAME {
            return error(400, "bad_request", "That is too long");
        }
        match self.store.redeem(code, name, now, unix) {
            Ok((token, device)) => {
                let saved = self.store.save().is_ok();
                json_response(
                    200,
                    &json!({
                        "token": token,
                        "device": { "id": device.id, "name": device.name },
                        "saved": saved,
                    }),
                )
            }
            Err(Error::DeviceLimit { .. }) => error(
                403,
                "device_limit",
                "Too many phones are paired; remove one in OFA",
            ),
            Err(_) => {
                self.fail(now, request.peer);
                error(401, "bad_code", "That code is wrong or has expired")
            }
        }
    }

    fn decide(&self, request: &Request) -> Response {
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"ids\", \"approve\"}");
        };
        let approve = body.get("approve").and_then(Value::as_bool);
        let ids: Option<Vec<i64>> = body
            .get("ids")
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .map(|id| id.as_i64().filter(|id| *id > 0))
                    .collect()
            })
            .unwrap_or(None);
        let (Some(approve), Some(mut ids)) = (approve, ids) else {
            return error(400, "bad_request", "Send {\"ids\", \"approve\"}");
        };
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() || ids.len() > MAX_IDS {
            return error(400, "bad_request", "Name between 1 and 50 proposals");
        }
        if approve && !self.settings.allow_approve {
            return error(
                403,
                "approvals_disabled",
                "Approving from a phone is off; set allow_approve = true in ofa-remote.toml",
            );
        }
        match self.backend.decide(&ids, approve) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}

impl Api {
    /// The terminal is served only when allowed. A phone holding a token can
    /// type into a shell, so a local network address also needs the secret key
    /// (`terminal_secret`); where a key is set it is required on every
    /// address, and a wrong one counts toward the lockout.
    fn terminal_gate(&self, request: &Request, now: Instant) -> Result<(), Response> {
        if !self.settings.allow_terminal {
            return Err(error(
                403,
                "terminal_disabled",
                "The terminal is off; set allow_terminal = true in ofa-remote.toml",
            ));
        }
        let secret = &self.settings.terminal_secret;
        if !tailnet_or_loopback(self.settings.bind) && !secret.is_set() {
            return Err(error(
                403,
                "terminal_network",
                "A local network address needs terminal_secret in ofa-remote.toml",
            ));
        }
        if secret.is_set() {
            // A missing key is the page asking for one, not a guess.
            let given = request.header("x-ofa-terminal-secret");
            if !given.is_some_and(|given| secret.matches(given)) {
                if given.is_some() {
                    self.fail(now, request.peer);
                }
                return Err(error(
                    403,
                    "terminal_secret",
                    "Enter the terminal secret key",
                ));
            }
        }
        Ok(())
    }

    fn screen(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        // A phone that names its grid gets the pane at that size, when the
        // window reaches its daemon on this machine.
        if let Some(size) = request.header("x-ofa-size").and_then(Size::parse)
            && let Some(attachable) = self.backend.attachable()
        {
            return match self
                .attaches
                .serve(attachable, size, request.header("x-ofa-cursor"))
            {
                Ok(value) => json_response(200, &value),
                Err(failure) => failure_response(failure),
            };
        }
        match self
            .backend
            .screen(request.header("x-ofa-screen"), pane_only(request))
        {
            Ok(None) => json_response(200, &json!({ "unchanged": true })),
            Ok(Some(screen)) => json_response(200, &screen_body(&screen)),
            Err(failure) => failure_response(failure),
        }
    }

    fn type_in(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"text\"} or {\"key\"}");
        };
        let input = match terminal::parse_input(&body) {
            Ok(input) => input,
            Err(message) => return error(400, "bad_request", message),
        };
        let pane = match body.get("pane_id") {
            None => None,
            Some(id) => match bounded_id(id) {
                Some(id) => Some(id),
                None => return error(400, "bad_request", "pane_id must be a short id"),
            },
        };
        match self.backend.type_in(input, pane) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Moves the computer's focus to a workspace, tab or agent pane. It changes
    /// what the desktop shows, as typing changes what runs, so the terminal
    /// gate applies.
    fn focus(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let target = parse_body(request).and_then(|body| {
            let id = |key: &str| body.get(key).and_then(bounded_id);
            match (id("workspace_id"), id("tab_id"), id("pane_id")) {
                (Some(id), None, None) => Some(NavigationTarget::Workspace(id)),
                (None, Some(id), None) => Some(NavigationTarget::Tab(id)),
                (None, None, Some(id)) => Some(NavigationTarget::Pane(id)),
                _ => None,
            }
        });
        let Some(target) = target else {
            return error(
                400,
                "bad_request",
                "Send one of {\"workspace_id\"}, {\"tab_id\"}, {\"pane_id\"}",
            );
        };
        match self.backend.focus(target) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Renames a tab. It changes what the computer's tab strip shows, so it is
    /// as private as focusing or typing: the terminal's gate, not only a token.
    fn rename_tab(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"tab_id\", \"name\"}");
        };
        let Some(tab_id) = body.get("tab_id").and_then(bounded_id) else {
            return error(400, "bad_request", "tab_id must be a short id");
        };
        let name = match tab_rename::name(body.get("name")) {
            Ok(name) => name,
            Err(refusal) => return error(400, "bad_request", &refusal.to_string()),
        };
        match self.backend.rename_tab(&tab_id, &name) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Opens a workspace, tab or split on the computer, as its shortcut would.
    fn create(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let command = parse_body(request).and_then(|body| {
            body.get("command")
                .and_then(Value::as_str)
                .and_then(desk::command)
        });
        let Some(command) = command else {
            return error(
                400,
                "bad_request",
                "Send {\"command\"}: workspace, tab, split_right, split_down, next_tab or previous_tab",
            );
        };
        match self.backend.run(command) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Keeps a file from the phone on this machine, then pastes its path into
    /// a pane. The file is written here, off the UI thread, in a directory
    /// only this user reads; the newest [`files::KEEP`] stay.
    fn file(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        if request.body.is_empty() {
            return error(400, "bad_request", "Send the file's bytes");
        }
        let pane = match pane_header(request) {
            Ok(pane) => pane,
            Err(response) => return response,
        };
        let name = request.header("x-ofa-file-name").unwrap_or("file");
        let path = match files::keep(name, &request.body) {
            Ok(path) => path,
            Err(failure) => return error(507, "file", &failure.to_string()),
        };
        match self.backend.paste_file(path.clone(), pane) {
            Ok(value) => json_response(200, &value),
            Err(failure) => {
                // Not pasted, so not needed: it would only crowd out kept files.
                let _ = std::fs::remove_file(&path);
                failure_response(failure)
            }
        }
    }

    /// The listening ports, and which of them the phone has opened. A page of
    /// this machine is as private as its terminal, so the same gate applies.
    fn ports(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        match self.backend.ports() {
            Ok(mut value) => {
                let shared: Vec<Value> = self
                    .shares
                    .list()
                    .into_iter()
                    .map(|(port, public)| json!({ "port": port, "public": public }))
                    .collect();
                value["shared"] = shared.into();
                json_response(200, &value)
            }
            Err(failure) => failure_response(failure),
        }
    }

    /// Opens (`open`) or closes a relay from the remote-control address to a
    /// port of this machine, for the phone that asks and no one else.
    fn share(&self, request: &Request, now: Instant, open: bool) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let port = parse_body(request)
            .and_then(|body| body.get("port").and_then(Value::as_u64))
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0);
        let Some(port) = port else {
            return error(400, "bad_request", "Send {\"port\"}: 1 to 65535");
        };
        let Some(phone) = request.peer else {
            return error(403, "share", "Cannot tell which phone asked");
        };
        if !open {
            return match self.shares.close(port, phone) {
                Ok(closed) => json_response(200, &json!({ "closed": closed })),
                Err(failure) => error(403, "share", &failure.to_string()),
            };
        }
        // Only a server this machine's workspaces run, as /api/ports lists:
        // never a database or a service that listens on the loopback alone.
        let listed = self.backend.ports().is_ok_and(|ports| {
            ports["ports"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|entry| entry["port"].as_u64() == Some(u64::from(port)))
            })
        });
        if !listed {
            return error(403, "share", "Only a server a workspace runs can be opened");
        }
        match self.shares.open(self.settings.bind, port, phone) {
            Ok(public) => json_response(200, &json!({ "port": port, "public": public })),
            Err(failure) => error(409, "share", &failure.to_string()),
        }
    }

    /// Pastes the phone's picture into a pane. Its bytes must be the format the
    /// content type names; the pane, when given, a short id.
    fn image(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(kind) = request
            .header("content-type")
            .map(str::to_ascii_lowercase)
            .as_deref()
            .and_then(ImageKind::from_mime)
        else {
            return error(400, "bad_request", "Send a PNG, JPEG or WebP picture");
        };
        if request.body.is_empty() || !kind.matches(&request.body) {
            return error(400, "bad_request", "The picture is not the type it says");
        }
        let pane = match pane_header(request) {
            Ok(pane) => pane,
            Err(response) => return response,
        };
        let image = Image {
            kind,
            bytes: request.body.clone(),
            pane,
        };
        match self.backend.send_image(image) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Switches the Claude profile. The name is checked again by claude-swap's
    /// bridge before it reaches a command line; here it is only bounded.
    fn switch_profile(&self, request: &Request) -> Response {
        let name = parse_body(request).and_then(|body| {
            body.get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty() && name.len() <= MAX_PROFILE_NAME)
                .map(str::to_owned)
        });
        let Some(name) = name else {
            return error(400, "bad_request", "Send {\"name\"}");
        };
        match self.backend.switch_profile(&name) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    fn scroll(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let lines = parse_body(request)
            .and_then(|body| body.get("lines").and_then(Value::as_i64))
            .filter(|lines| *lines != 0 && lines.abs() <= MAX_SCROLL)
            .and_then(|lines| i16::try_from(lines).ok());
        let Some(lines) = lines else {
            return error(
                400,
                "bad_request",
                "Send {\"lines\"}: 1 to 5000, negative to scroll down",
            );
        };
        match self.backend.scroll(lines) {
            Ok(value) => {
                *self.scrolled.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
                json_response(200, &value)
            }
            Err(failure) => failure_response(failure),
        }
    }

    /// Clicks where the phone tapped, as the computer's mouse would. A click
    /// is input into a pane, so the terminal gate applies.
    fn click(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let tap = parse_body(request).and_then(|body| {
            let row = body.get("row").and_then(Value::as_u64)?;
            let offset = body.get("offset").and_then(Value::as_u64)?;
            let text = body.get("text").and_then(Value::as_str)?;
            let revision = body.get("revision").and_then(Value::as_str)?;
            if row >= MAX_CLICK_ROWS
                || offset > MAX_CLICK_OFFSET
                || text.len() > MAX_CLICK_TEXT
                || revision.len() > MAX_CLICK_REVISION
            {
                return None;
            }
            Some((
                u16::try_from(row).ok()?,
                u32::try_from(offset).ok()?,
                text.to_owned(),
                revision.to_owned(),
            ))
        });
        let Some((row, offset, text, revision)) = tap else {
            return error(
                400,
                "bad_request",
                "Send {\"row\", \"offset\", \"text\", \"revision\"}: row below 500, offset to 4096",
            );
        };
        match self
            .backend
            .click(row, offset, &text, &revision, pane_only(request))
        {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}

/// The pane a picture or file goes to, from `X-OFA-Pane-Id`; none for the
/// focused one.
fn pane_header(request: &Request) -> Result<Option<String>, Response> {
    match request.header("x-ofa-pane-id") {
        None => Ok(None),
        Some(id) if !id.is_empty() && id.len() <= MAX_PANE_ID => Ok(Some(id.to_owned())),
        Some(_) => Err(error(
            400,
            "bad_request",
            "X-OFA-Pane-Id must be a short id",
        )),
    }
}

/// A workspace, tab or pane id from the phone: a short non-empty string.
fn bounded_id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= MAX_PANE_ID)
        .map(str::to_owned)
}

fn parse_body(request: &Request) -> Option<Value> {
    if request.body.is_empty() || request.body.len() > MAX_BODY {
        return None;
    }
    serde_json::from_slice::<Value>(&request.body)
        .ok()
        .filter(Value::is_object)
}

fn failure_response(failure: Failure) -> Response {
    match failure {
        Failure::Busy => error(503, "busy", "OFA is busy; try again"),
        Failure::Unavailable => error(504, "unavailable", "OFA did not answer in time"),
        Failure::Refused(message) => {
            let message: String = message.chars().take(MAX_MESSAGE).collect();
            error(409, "refused", &message)
        }
    }
}
