//! The phone's API: routes, authentication, and the limits around them. It
//! answers from a [`Backend`], which the app implements by asking its UI
//! thread, so everything here is plain data in and out and tests with a stub.
//!
//! Every request must name a permitted `Host`, which stops a web page on
//! another origin reaching OFA through DNS rebinding. State-changing requests
//! must be JSON and carry `X-OFA-Remote: 1`, which a cross-site form cannot
//! send. All but pairing need `Authorization: Bearer <device token>`. Ten
//! failed pairings or tokens within a minute close the door for a minute.
use super::{
    Error, assets,
    config::{Settings, permitted, tailnet_or_loopback},
    desk,
    devices::{Device, Store},
    http::{MAX_BODY, Method, Reply, Request, Response, Stream},
    screen::MAX_PANE_ID,
    stream::{self, Slot, Terminal, Timing},
    terminal::{self, Input, Screen},
};
use crate::{
    controls::Command,
    navigation::{NavigationTarget, OwnedNavigationTarget},
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    net::IpAddr,
    sync::{Arc, Mutex, PoisonError, atomic::AtomicUsize},
    time::{Duration, Instant},
};

/// The live feed: a stream of state and terminal changes.
const STREAM_PATH: &str = "/api/stream";
/// Set to `1` on the feed to ask for the terminal as well.
const TERMINAL_HEADER: &str = "x-ofa-terminal";
/// Set to `focused` to see only the focused pane rather than the whole tab.
const PANE_HEADER: &str = "x-ofa-pane";
/// The longest profile name the phone may send.
const MAX_PROFILE_NAME: usize = 64;
/// The most lines one scroll request moves.
const MAX_SCROLL: i64 = 200;

fn pane_only(request: &Request) -> bool {
    request.header(PANE_HEADER) == Some("focused")
}

const LOCK_AFTER: usize = 10;
const WINDOW: Duration = Duration::from_secs(60);
const MAX_IDS: usize = 50;
const MAX_CODE: usize = 12;
const MAX_NAME: usize = 80;
const MAX_MESSAGE: usize = 200;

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
    /// Reads plan usage again.
    fn refresh_usage(&self) -> Result<Value, Failure>;
    /// Switches the Claude account Claude Code starts from to profile `name`.
    fn switch_profile(&self, name: &str) -> Result<Value, Failure>;
}

#[derive(Default)]
struct Lockout {
    failures: VecDeque<Instant>,
    until: Option<Instant>,
}

pub(crate) struct Api {
    backend: Arc<dyn Backend>,
    lockout: Mutex<Lockout>,
    settings: Settings,
    store: Arc<Store>,
    streams: Arc<AtomicUsize>,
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
            backend,
            lockout: Mutex::new(Lockout::default()),
            settings,
            store,
            streams: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn host_permitted(&self, request: &Request) -> bool {
        request
            .header("host")
            .is_some_and(|host| host_allowed(&self.settings, host))
    }

    /// The paired phone behind the request's token. A missing or unknown token
    /// counts toward the lockout.
    fn authenticate(&self, request: &Request, now: Instant) -> Result<Device, Response> {
        if self.locked(now) {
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
                self.fail(now);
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

    fn locked(&self, now: Instant) -> bool {
        let lockout = self.lockout.lock().unwrap_or_else(PoisonError::into_inner);
        lockout.until.is_some_and(|until| now < until)
    }

    fn fail(&self, now: Instant) {
        let mut lockout = self.lockout.lock().unwrap_or_else(PoisonError::into_inner);
        lockout
            .failures
            .retain(|at| now.duration_since(*at) < WINDOW);
        lockout.failures.push_back(now);
        if lockout.failures.len() >= LOCK_AFTER {
            lockout.failures.clear();
            lockout.until = Some(now + WINDOW);
        }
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
                let _ = stream::run(&api, &device.name, terminal, Timing::LIVE, out, present);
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
            let json = request
                .header("content-type")
                .is_some_and(|value| value.to_ascii_lowercase().starts_with("application/json"));
            if !json || request.header("x-ofa-remote") != Some("1") {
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
            ("/api/agents", true) => self.backend.agents(),
            ("/api/stop", false) => self.backend.stop(),
            ("/api/decide", false) => return self.decide(request),
            ("/api/terminal", true) => return self.screen(request, now),
            ("/api/terminal/input", false) => return self.type_in(request, now),
            ("/api/terminal/focus", false) => return self.focus(request, now),
            ("/api/command", false) => return self.create(request, now),
            ("/api/terminal/scroll", false) => return self.scroll(request, now),
            ("/api/usage/refresh", false) => self.backend.refresh_usage(),
            ("/api/profile", false) => return self.switch_profile(request),
            ("/api/unpair", false) => {
                self.store.revoke(&device.id);
                let saved = self.store.save();
                return json_response(200, &json!({ "unpaired": true, "saved": saved.is_ok() }));
            }
            ("/api/overview" | "/api/queue" | "/api/agents" | "/api/terminal", false) => {
                return error(405, "method", "Use GET");
            }
            (
                "/api/stop"
                | "/api/decide"
                | "/api/unpair"
                | "/api/terminal/input"
                | "/api/terminal/focus"
                | "/api/terminal/scroll"
                | "/api/usage/refresh"
                | "/api/profile"
                | "/api/command",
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
        if self.locked(now) {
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
                self.fail(now);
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
                    self.fail(now);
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
                "Send {\"lines\"}: 1 to 200, negative to scroll down",
            );
        };
        match self.backend.scroll(lines) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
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
