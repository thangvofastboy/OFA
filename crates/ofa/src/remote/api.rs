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
    devices::Store,
    http::{MAX_BODY, Method, Request, Response},
    terminal::{self, Input, Screen},
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    net::IpAddr,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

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
    fn screen(&self, known: Option<&str>) -> Result<Option<Screen>, Failure>;
    /// Types `input` into the focused pane.
    fn type_in(&self, input: Input) -> Result<Value, Failure>;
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
        }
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

    /// Answers `request`; `now` and `unix` are the clock, passed in.
    pub(crate) fn handle(&self, request: &Request, now: Instant, unix: i64) -> Response {
        let allowed = request
            .header("host")
            .is_some_and(|host| host_allowed(&self.settings, host));
        if !allowed {
            return error(403, "host", "This address is not one OFA serves");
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
        if self.locked(now) {
            return error(429, "locked", "Too many failed attempts; wait a minute");
        }
        let token = request
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim);
        let Some(device) =
            token.and_then(|token| self.store.authenticate(token, now, request.peer))
        else {
            self.fail(now);
            return error(401, "unauthorized", "Pair this phone again");
        };
        self.authorized(request, &device, now)
    }

    fn authorized(
        &self,
        request: &Request,
        device: &super::devices::Device,
        now: Instant,
    ) -> Response {
        let get = request.method == Method::Get;
        let result = match (request.path.as_str(), get) {
            ("/api/overview", true) => self.backend.overview().map(|mut overview| {
                overview["approve"] = self.settings.allow_approve.into();
                overview["device"] = device.name.clone().into();
                overview
            }),
            ("/api/queue", true) => self.backend.queue(),
            ("/api/agents", true) => self.backend.agents(),
            ("/api/stop", false) => self.backend.stop(),
            ("/api/decide", false) => return self.decide(request),
            ("/api/terminal", true) => return self.screen(request, now),
            ("/api/terminal/input", false) => return self.type_in(request, now),
            ("/api/unpair", false) => {
                self.store.revoke(&device.id);
                let saved = self.store.save();
                return json_response(200, &json!({ "unpaired": true, "saved": saved.is_ok() }));
            }
            ("/api/overview" | "/api/queue" | "/api/agents" | "/api/terminal", false) => {
                return error(405, "method", "Use GET");
            }
            ("/api/stop" | "/api/decide" | "/api/unpair" | "/api/terminal/input", true) => {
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
        match self.backend.screen(request.header("x-ofa-screen")) {
            Ok(None) => json_response(200, &json!({ "unchanged": true })),
            Ok(Some(screen)) => json_response(
                200,
                &json!({
                    "unchanged": false,
                    "revision": screen.revision,
                    "cols": screen.cols,
                    "rows": screen.rows,
                    "screen": screen.ansi,
                    "theme": screen.colors.to_json(),
                }),
            ),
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
        match self.backend.type_in(input) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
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
