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
mod favorite;
mod pane;
mod pr_log;
mod pr_merge;
mod prompt;
mod transfer;

pub(super) use pane::{herdr_pane_id, optional_host_id};
pub(crate) use transfer::{Image, ImageKind};

use super::{
    Error, assets,
    chat::ChatFeed,
    cleanup,
    config::{PhoneCleanup, Settings, permitted, tailnet_or_loopback},
    devices::{Device, Store},
    health,
    http::{FILE_PATH, IMAGE_PATH, MAX_BODY, Method, Reply, Request, Response, Stream},
    last_reply::LastReply,
    lockout::Lockout,
    pane_attach::{Attachable, Attaches},
    pr, processes,
    screen::MAX_PANE_ID,
    share,
    stream::{self, Slot, Terminal, Timing},
    terminal::{Input, Screen},
    wake,
};
use crate::{
    agent_prompt::{Choose, Prompt},
    cleanup::{PhoneRequest, ScanRef},
    controls::Command,
    navigation::OwnedNavigationTarget,
    pull_request::MergeMethod,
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
/// Set to `1` on the feed to ask for machine health updates as well.
const HEALTH_HEADER: &str = "x-ofa-health";
/// Set to `focused` to see only the focused pane rather than the whole tab.
const PANE_HEADER: &str = "x-ofa-pane";
/// The longest profile name the phone may send.
const MAX_PROFILE_NAME: usize = 64;

fn pane_only(request: &Request) -> bool {
    request.header(PANE_HEADER) == Some("focused")
}

const MAX_IDS: usize = 50;
const MAX_CODE: usize = 12;
const MAX_NAME: usize = 80;
pub(super) const MAX_MESSAGE: usize = 200;

/// Why the app could not answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The app is busy with an earlier call.
    Busy,
    /// The app did not answer in time, or has nothing to answer from.
    Unavailable,
    /// The resource requested was not found.
    NotFound(String),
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
    /// Types `inputs` in order into `pane` (optionally on `host`), or the
    /// focused one. The app sends them as one message, so all or none arrive;
    /// this default, for test backends, types them one by one on this host.
    fn type_all_on(
        &self,
        inputs: Vec<Input>,
        pane: Option<String>,
        _host: Option<&str>,
    ) -> Result<Value, Failure> {
        let mut answer = Value::Null;
        for input in inputs {
            answer = self.type_in(input, pane.clone())?;
        }
        Ok(answer)
    }
    /// Switches the computer to a workspace, tab or agent pane.
    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure>;
    /// Switches the computer to a workspace, tab or agent pane, optionally on `host`.
    fn focus_on(
        &self,
        target: OwnedNavigationTarget,
        _host: Option<&str>,
    ) -> Result<Value, Failure> {
        self.focus(target)
    }
    /// Runs one of the commands in `desk::ALLOWED`: open a workspace, tab or split.
    fn run(&self, command: Command) -> Result<Value, Failure>;
    /// Opens a new tab in the focused workspace and focuses it, optionally named `name`.
    fn create_tab(&self, _name: Option<&str>) -> Result<Value, Failure> {
        self.run(Command::Tab)
    }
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
    /// The focused workspace's pull request and its checks, `null` without one.
    fn pull_request(&self) -> Result<Value, Failure> {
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
    /// Renames the tab `tab_id` (optionally on `host`) to `name`.
    fn rename_tab_on(
        &self,
        tab_id: &str,
        name: &str,
        _host: Option<&str>,
    ) -> Result<Value, Failure> {
        self.rename_tab(tab_id, name)
    }
    /// What the Claude Code agent in `pane_id` last said, read from its
    /// transcript on this computer: `None` when it has no such reply (another
    /// kind of agent, no transcript). A session on another machine is refused.
    fn last_reply(&self, _pane_id: &str) -> Result<Option<LastReply>, Failure> {
        Err(Failure::Unavailable)
    }
    /// Structured chat transcript of the Claude Code agent in `pane_id`.
    fn chat(&self, _pane_id: &str) -> Result<Option<ChatFeed>, Failure> {
        Err(Failure::Unavailable)
    }
    /// Stars or unstars the agent in `pane_id` on this computer: `false`
    /// when none runs there, which the route answers as not found.
    fn favorite(&self, _pane_id: &str, _favorite: bool) -> Result<bool, Failure> {
        Ok(false)
    }
    /// Stars or unstars the agent in `pane_id`, optionally on `host`.
    fn favorite_on(
        &self,
        pane_id: &str,
        favorite: bool,
        _host: Option<&str>,
    ) -> Result<bool, Failure> {
        self.favorite(pane_id, favorite)
    }
    /// The menu the agent in `pane_id` waits on, read from the cells the
    /// computer's window shows; `None` when it shows none. Only the focused
    /// pane is read: any other is refused.
    fn prompt(&self, _pane_id: &str) -> Result<Option<Prompt>, Failure> {
        Err(Failure::Unavailable)
    }
    /// Answers the menu `pane_id` waits on with `choose`, after reading it
    /// again; refused when it is no longer the question the phone showed.
    fn choose(&self, _pane_id: &str, _choose: Choose) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
    /// Opens the computer's Clean up drawer, to be reviewed and confirmed at
    /// the computer. It never removes anything.
    fn ask_cleanup(&self) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
    /// What a phone reads of the Clean up drawer: its state, the lines it
    /// may tick and the scan they came from. Never opens or scans.
    fn cleanup_view(&self) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
    /// Starts the phone's pick once the drawer's countdown runs out, and
    /// returns its seconds. The window checks every guard itself.
    fn cleanup_remove(&self, _request: PhoneRequest) -> Result<u64, cleanup::Error> {
        Err(Failure::Unavailable.into())
    }
    /// Stops the countdown of the removal `scan` named, in whichever window.
    fn cleanup_cancel(&self, _scan: ScanRef) -> Result<(), cleanup::Error> {
        Err(Failure::Unavailable.into())
    }
    /// Runs AI or rule-based safe auto-selection for the phone's Clean up list.
    fn cleanup_ai_pick(&self) -> Result<Value, cleanup::Error> {
        Err(Failure::Unavailable.into())
    }
    /// Where each listed agent of `entries` is read, settled on the UI thread.
    fn peek_targets(
        &self,
        _entries: &[super::peek::Entry],
    ) -> Result<Vec<super::peek::Resolved>, Failure> {
        Err(Failure::Unavailable)
    }
    /// The agent task hub's calls, past `tasks::route`'s gate and checks.
    fn tasks(&self, _call: super::tasks::Call) -> Result<Value, super::tasks::Error> {
        Err(Failure::Unavailable.into())
    }
    /// Handles a Phase-3 dev-loop request (`caffeine`, `claude_activity`, `checkpoints`, etc.).
    fn devloop(&self, _call: super::devloop::Call) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
    /// The end of the log of check `index` of the list `/api/pr` sent, read
    /// from GitHub off the UI thread.
    fn pr_log(&self, _index: usize) -> Result<Value, pr::Error> {
        Err(Failure::Unavailable.into())
    }
    /// Merges the focused pull request at `head` by `method` for the phone
    /// named `device`, once the route has checked `allow_merge`.
    fn pr_merge(
        &self,
        _head: &str,
        _method: MergeMethod,
        _device: &str,
    ) -> Result<Value, pr::Error> {
        Err(Failure::Unavailable.into())
    }
}

pub(crate) struct Api {
    attaches: Attaches,
    backend: Arc<dyn Backend>,
    /// When a phone last opened the Clean up drawer or started a removal.
    cleanup: cleanup::Cooldowns,
    health: health::Health,
    lockout: Mutex<Lockout>,
    /// One phone log read at a time.
    log_reading: pr_log::Once,
    /// One phone merge at a time.
    merging: pr_log::Once,
    /// Agents' screens lately read for the phones' grids.
    peeks: crate::agent_peek::Cache,
    processes: processes::Processes,
    /// When the phone last scrolled, typed or tapped the terminal; the live
    /// feed samples faster after it, so the echo shows without the idle tick.
    recent_input: Mutex<Option<Instant>>,
    settings: Settings,
    store: Arc<Store>,
    streams: Arc<AtomicUsize>,
    shares: share::Shares,
    /// Reads the wake details of the card OFA listens on, at the moment a
    /// phone asks; tests replace it.
    wake: fn(IpAddr) -> Option<wake::Wake>,
}

pub(super) fn json_response(status: u16, body: &Value) -> Response {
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

pub(super) fn error(status: u16, code: &str, message: &str) -> Response {
    json_response(status, &json!({ "error": code, "message": message }))
}

/// Refuses a write without the content type its route takes or the custom
/// header a cross-site form cannot send. A picture is sent as its bytes, a
/// file as octets, every other write as JSON.
fn write_headers(request: &Request) -> Result<(), Response> {
    if request.method != Method::Post {
        return Ok(());
    }
    let kind = request.header("content-type").map(str::to_ascii_lowercase);
    let allowed = if request.path == IMAGE_PATH {
        kind.as_deref().and_then(ImageKind::from_mime).is_some()
    } else if request.path == FILE_PATH {
        kind.is_some_and(|kind| kind.starts_with("application/octet-stream"))
    } else {
        kind.is_some_and(|kind| kind.starts_with("application/json"))
    };
    if !allowed || request.header("x-ofa-remote") != Some("1") {
        return Err(error(
            400,
            "bad_request",
            "Send JSON with the X-OFA-Remote header",
        ));
    }
    Ok(())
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
        "scroll_offset": screen.scroll_offset,
        "scroll_max": screen.scroll_max,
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
        super::tasks::arm();
        let shares = share::Shares::new({
            let store = store.clone();
            move |id| store.is_paired(id)
        });
        Self {
            attaches: Attaches::default(),
            backend,
            cleanup: cleanup::Cooldowns::default(),
            health: health::Health::local(),
            lockout: Mutex::new(Lockout::default()),
            log_reading: pr_log::Once::default(),
            merging: pr_log::Once::default(),
            peeks: crate::agent_peek::Cache::default(),
            processes: processes::Processes::local(),
            recent_input: Mutex::new(None),
            settings,
            store,
            streams: Arc::new(AtomicUsize::new(0)),
            shares,
            wake: wake::detect,
        }
    }

    /// Replaces the interface reading behind the wake details, which tests do
    /// not want taken from the real machine.
    #[cfg(test)]
    pub(super) fn with_wake(mut self, wake: fn(IpAddr) -> Option<wake::Wake>) -> Self {
        self.wake = wake;
        self
    }

    /// The details a paired phone wakes this computer with, read from the
    /// interface the server is bound to: `null` when there are none.
    fn wake_info(&self) -> Value {
        (self.wake)(self.settings.bind).map_or(Value::Null, wake::Wake::to_json)
    }

    /// Replaces the sampler behind `/api/health`, which tests do not want
    /// reading the real machine.
    #[cfg(test)]
    pub(super) fn with_health(mut self, health: health::Health) -> Self {
        self.health = health;
        self
    }

    /// Replaces the sampler behind `/api/processes` for tests.
    #[cfg(test)]
    pub(super) fn with_processes(mut self, processes: processes::Processes) -> Self {
        self.processes = processes;
        self
    }

    /// Whether the terminal, and with it the task hub, is on.
    pub(super) fn allows_terminal(&self) -> bool {
        self.settings.allow_terminal
    }

    pub(super) fn health_read(&self, now: Instant) -> Option<Value> {
        self.health.read(now)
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
            overview["cleanup_request"] = (self.settings.phone_cleanup != PhoneCleanup::Off).into();
            overview["phone_cleanup"] = json!(self.settings.phone_cleanup);
            overview["device"] = device.into();
            overview
        })
    }

    pub(super) fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }

    pub(super) fn peeks(&self) -> &crate::agent_peek::Cache {
        &self.peeks
    }

    pub(super) fn last_input(&self) -> Option<Instant> {
        *self
            .recent_input
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn note_input(&self, now: Instant) {
        *self
            .recent_input
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(now);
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
        let include_health = request.header(HEALTH_HEADER) == Some("1");
        let api = self.clone();
        Ok(Box::new(
            move |out: &mut dyn std::io::Write, present: &mut dyn FnMut() -> bool| {
                let _slot = slot;
                // A phone forgotten while its feed is open loses it at the next
                // turn, as its token stops working for every other call.
                let mut present = || api.store.is_paired(&device.id) && present();
                let _ = stream::run_with(
                    &api,
                    &device.name,
                    terminal,
                    include_health,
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
        if let Err(response) = write_headers(request) {
            return response;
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
        if let Some(pane) = request
            .path
            .strip_prefix("/api/agents/")
            .and_then(|rest| rest.strip_suffix("/prompt"))
        {
            return self.prompt(request, pane, now);
        }
        if let Some(pane) = request
            .path
            .strip_prefix("/api/agents/")
            .and_then(|rest| rest.strip_suffix("/last-reply"))
        {
            return self.last_reply(request, pane, now);
        }
        if let Some(pane) = request
            .path
            .strip_prefix("/api/agents/")
            .and_then(|rest| rest.strip_suffix("/chat"))
        {
            return self.agent_chat(request, pane, now);
        }
        if let Some(index) = request.path.strip_prefix("/api/pr/log/") {
            return self.pr_log(request, index, now);
        }
        let result = match (request.path.as_str(), get) {
            ("/api/overview", true) => self.overview_for(&device.name),
            ("/api/queue", true) => self.backend.queue(),
            ("/api/health", true) => {
                return match self.health.read(now) {
                    Some(reading) => json_response(200, &reading),
                    None => error(503, "unavailable", "This computer's load could not be read"),
                };
            }
            ("/api/processes", true) => {
                return match self.processes.read(now) {
                    Some(reading) => json_response(200, &reading),
                    None => error(
                        503,
                        "unavailable",
                        "This computer's processes could not be read",
                    ),
                };
            }
            ("/api/agents", true) => self.backend.agents(),
            ("/api/notifications", true) => {
                super::tasks::scan(self.settings.allow_terminal);
                Ok(super::notices::snapshot())
            }
            ("/api/agents/favorite", false) => return self.favorite(request),
            ("/api/pr", true) => return self.pr_overview(),
            ("/api/pr/merge", false) => return self.pr_merge(request, device),
            ("/api/wake-info", true) => Ok(json!({ "wake": self.wake_info() })),
            ("/api/stop", false) => self.backend.stop(),
            ("/api/cleanup", true) => {
                let gate = || self.secret_gate(request, now);
                return cleanup::view(self.settings.phone_cleanup, self.backend(), gate);
            }
            ("/api/cleanup/ask" | "/api/cleanup/open", false) => {
                return self
                    .cleanup
                    .open(self.settings.phone_cleanup, self.backend(), now);
            }
            ("/api/cleanup/remove", false) => {
                let gate = || self.secret_gate(request, now);
                let setting = self.settings.phone_cleanup;
                return self.cleanup.remove(
                    setting,
                    self.backend(),
                    gate,
                    request,
                    &device.name,
                    now,
                );
            }
            ("/api/cleanup/cancel", false) => {
                let gate = || self.secret_gate(request, now);
                return cleanup::cancel(self.settings.phone_cleanup, self.backend(), gate, request);
            }
            ("/api/cleanup/ai-pick", false) => {
                let gate = || self.secret_gate(request, now);
                return cleanup::ai_pick(self.settings.phone_cleanup, self.backend(), gate);
            }
            ("/api/decide", false) => return self.decide(request),
            ("/api/terminal", true) => return self.screen(request, now),
            ("/api/terminal/input", false) => return self.type_in(request, now),
            ("/api/terminal/focus", false) => return self.focus(request, now),
            ("/api/command", false) => return self.create(request, now),
            ("/api/tabs/rename", false) => return self.rename_tab(request, now),
            (IMAGE_PATH, false) => return self.image(request, now),
            (FILE_PATH, false) => return self.file(request, now),
            ("/api/ports", true) => return self.ports(request, device, now),
            ("/api/changes", true) => {
                if let Err(response) = self.terminal_gate(request, now) {
                    return response;
                }
                self.backend.changes()
            }
            ("/api/share", false) => return self.share(request, device, now, true),
            ("/api/unshare", false) => return self.share(request, device, now, false),
            ("/api/terminal/scroll", false) => return self.scroll(request, now),
            ("/api/terminal/click", false) => return self.click(request, now),
            ("/api/usage/refresh", false) => self.backend.refresh_usage(),
            ("/api/profile", false) => return self.switch_profile(request),
            ("/api/unpair", false) => {
                self.store.revoke(&device.id);
                self.shares.forget_unpaired();
                let saved = self.store.save();
                return json_response(200, &json!({ "unpaired": true, "saved": saved.is_ok() }));
            }
            (
                "/api/overview" | "/api/queue" | "/api/agents" | "/api/notifications"
                | "/api/terminal" | "/api/changes" | "/api/health" | "/api/processes" | "/api/pr"
                | "/api/wake-info" | "/api/cleanup",
                false,
            ) => {
                return error(405, "method", "Use GET");
            }
            (
                "/api/stop"
                | "/api/agents/favorite"
                | "/api/cleanup/ask"
                | "/api/cleanup/open"
                | "/api/cleanup/remove"
                | "/api/cleanup/cancel"
                | "/api/cleanup/ai-pick"
                | "/api/decide"
                | "/api/pr/merge"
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
            _ => {
                if let Some(response) = super::tasks::route(self, request, now) {
                    return response;
                }
                if let Some(response) = super::devloop::route(self, request, now) {
                    return response;
                }
                if let Some(response) = super::peek::route(self, request, now) {
                    return response;
                }
                return error(404, "not_found", "Not found");
            }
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
                // A phone pairing again gets a new id. Pages its old id held end
                // only once that id is unpaired or revoked; while it is still
                // paired they stay its own, as a device name proves nothing.
                self.shares.forget_unpaired();
                let saved = self.store.save().is_ok();
                let mut paired = json!({ "id": device.id, "name": device.name });
                let wake = self.wake_info();
                if !wake.is_null() {
                    paired["wake"] = wake;
                }
                json_response(
                    200,
                    &json!({ "token": token, "device": paired, "saved": saved }),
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
    pub(super) fn terminal_gate(&self, request: &Request, now: Instant) -> Result<(), Response> {
        if !self.settings.allow_terminal {
            return Err(error(
                403,
                "terminal_disabled",
                "The terminal is off; set allow_terminal = true in ofa-remote.toml",
            ));
        }
        self.secret_gate(request, now)
    }

    /// The terminal's secret key without its `allow_terminal` check, for
    /// calls as weighty as typing into a shell, such as removing files: off
    /// a tailnet or loopback address the key is required, and a wrong one
    /// counts toward the lockout.
    pub(super) fn secret_gate(&self, request: &Request, now: Instant) -> Result<(), Response> {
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
}

/// A workspace, tab or pane id from the phone: a short non-empty string.
pub(super) fn bounded_id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= MAX_PANE_ID)
        .map(str::to_owned)
}

pub(super) fn parse_body(request: &Request) -> Option<Value> {
    if request.body.is_empty() || request.body.len() > MAX_BODY {
        return None;
    }
    serde_json::from_slice::<Value>(&request.body)
        .ok()
        .filter(Value::is_object)
}

pub(super) fn failure_response(failure: Failure) -> Response {
    match failure {
        Failure::Busy => error(503, "busy", "OFA is busy; try again"),
        Failure::Unavailable => error(504, "unavailable", "OFA did not answer in time"),
        Failure::NotFound(message) => {
            let message: String = message.chars().take(MAX_MESSAGE).collect();
            error(404, "not_found", &message)
        }
        Failure::Refused(message) => {
            let message: String = message.chars().take(MAX_MESSAGE).collect();
            error(409, "refused", &message)
        }
    }
}
