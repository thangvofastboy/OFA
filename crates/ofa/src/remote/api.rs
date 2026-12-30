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
mod claude_commands;
mod cleanup_routes;
pub(in crate::remote) mod control_relay;
mod favorite;
mod gate;
mod host;
mod pane;
mod peer_hello;
mod pr_log;
mod pr_merge;
mod prompt;
mod remote_confirm;
pub(in crate::remote) mod route_spec;
pub(in crate::remote) mod router;
mod transfer;
mod worktree;

pub(crate) use claude_commands::{ClaudeAnswer, ClaudeCall, ClaudeFailure, ClaudePane, Typed};
#[cfg(test)]
pub(super) use host::host_allowed;
use host::host_refused;
pub(super) use pane::{herdr_pane_id, optional_host_id};
pub(crate) use transfer::{Image, ImageKind};

use super::{
    Error, assets,
    chat::ChatFeed,
    cleanup, cleanup_auto,
    config::{PhoneCleanup, Settings, permitted},
    devices::{Codes, Device, Kind, Store},
    health,
    http::{FILE_PATH, IMAGE_PATH, Listener, MAX_BODY, Method, Reply, Request, Response, Stream},
    last_reply::LastReply,
    lockout::{Attempt, Lockout},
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
    housekeeping::{
        run::RunId,
        state::{SkipReason, State},
    },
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

    /// The target `action` names now, and what its confirm shows.
    fn resolve_confirm(
        &self,
        _action: crate::control::Action,
    ) -> Result<Result<super::confirmed::Resolved, super::confirmed::Unconfirmable>, Failure> {
        Err(Failure::Unavailable)
    }

    /// Runs a redeemed confirm for `device`, after a fresh look at its target.
    fn run_confirmed(
        &self,
        _target: super::confirmed::Confirmed,
        _device: &str,
    ) -> Result<Result<super::confirmed::Outcome, super::confirmed::Unconfirmable>, Failure> {
        Err(Failure::Unavailable)
    }

    /// The folders this machine's own panes are in; none unless the app says.
    fn open_folders(&self) -> Result<Vec<PathBuf>, Failure> {
        Ok(Vec::new())
    }

    /// Runs a relayed, classified command as `device`. Only the app runs
    /// one; any other backend refuses, so a test never reaches a real app.
    fn control(
        &self,
        _command: crate::cli::control::ControlCommand,
        _context: &crate::control::Context,
        _device: &str,
    ) -> crate::Result<crate::control::Output> {
        Err(crate::Error::ControlRejected {
            code: crate::control::ErrorCode::Unsupported,
            message: "This backend runs no commands".into(),
        })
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
    /// Starts a new worktree of `workspace`'s repository on `branch` (Herdr
    /// names one when it is empty), on this window's selected host.
    fn new_worktree(&self, _workspace: &str, _branch: &str) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
    }
    /// Renames the pane or workspace `id` (optionally on `host`) to `name`.
    fn rename_on(
        &self,
        _what: super::tab_rename::Renamed,
        _id: &str,
        _name: &str,
        _host: Option<&str>,
    ) -> Result<Value, Failure> {
        Err(Failure::Unavailable)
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
    /// The effective `[cleanup]`, read again. Blocks.
    fn cleanup_auto_config(&self) -> Result<crate::config::Cleanup, Failure> {
        Err(Failure::Unavailable)
    }
    /// Automatic clean up's state file, read again. Blocks.
    fn cleanup_auto_read(&self) -> Result<crate::housekeeping::state::Read, Failure> {
        Err(Failure::Unavailable)
    }
    /// Changes automatic clean up's state file. Blocks.
    fn cleanup_auto_update(&self, _change: &mut dyn FnMut(&mut State)) -> cleanup_auto::Saved {
        Err(cleanup_auto::Error::App(Failure::Unavailable))
    }
    /// Writes one automatic clean up key of the config file. Blocks.
    fn cleanup_auto_write(&self, _change: crate::config::AutoChange) -> cleanup_auto::Saved {
        Err(cleanup_auto::Error::App(Failure::Unavailable))
    }
    /// Starts the schedule's clean up now on this machine for phone `device`.
    fn cleanup_auto_run(&self, _device: &str) -> Result<Result<RunId, SkipReason>, Failure> {
        Err(Failure::Unavailable)
    }
    /// Cancels the automatic run `run`; false when it is not running.
    fn cleanup_auto_cancel(&self, _run: RunId) -> Result<bool, Failure> {
        Err(Failure::Unavailable)
    }
    /// Writes one junk process clean up key of the config file. Blocks.
    fn cleanup_junk_write(&self, _change: crate::config::JunkChange) -> cleanup_auto::Saved {
        Err(cleanup_auto::Error::App(Failure::Unavailable))
    }
    /// Looks for junk processes now on this machine for phone `device`;
    /// a run that finds something claims its id later.
    fn cleanup_junk_run(&self, _device: &str) -> Result<Result<(), SkipReason>, Failure> {
        Err(Failure::Unavailable)
    }
    /// Where each listed agent of `entries` is read, settled on the UI thread.
    fn peek_targets(
        &self,
        _entries: &[super::peek::Entry],
    ) -> Result<Vec<super::peek::Resolved>, Failure> {
        Err(Failure::Unavailable)
    }
    /// One step of typing a catalog command into a Claude pane.
    fn claude(&self, _call: ClaudeCall) -> Result<ClaudeAnswer, ClaudeFailure> {
        Err(Failure::Unavailable.into())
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
    /// The phone's previewed Claude commands, until sent or expired.
    claude_previews: claude_commands::Previews,
    /// When a phone last opened the Clean up drawer or started a removal.
    cleanup: cleanup::Cooldowns,
    health: health::Health,
    lockout: Mutex<Lockout>,
    /// One phone log read at a time.
    log_reading: pr_log::Once,
    /// Whether the user has logged in, for a headless launch; none never waits.
    #[cfg(target_os = "linux")]
    login: Option<super::headless::Login>,
    /// One phone merge at a time.
    merging: pr_log::Once,
    /// Agents' screens lately read for the phones' grids.
    peeks: crate::agent_peek::Cache,
    /// The peer link's identity, once read (`peer_hello`).
    peer_key: std::sync::OnceLock<ed25519_dalek::SigningKey>,
    processes: processes::Processes,
    /// When the phone last scrolled, typed or tapped the terminal; the live
    /// feed samples faster after it, so the echo shows without the idle tick.
    recent_input: Mutex<Option<Instant>>,
    /// The route tables requests are dispatched from; tests take a row out.
    routes: &'static [router::Table],
    settings: Settings,
    store: Arc<Store>,
    streams: Arc<AtomicUsize>,
    shares: share::Shares,
    /// Remote confirms asked for and not yet redeemed.
    tickets: super::confirm_ticket::Tickets,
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

impl Api {
    /// This API with the windows' typing lock, so a phone send and a
    /// palette send never type into the same prompt at once.
    pub(crate) fn sharing_typing(mut self, lock: crate::claude_commands::TypingLock) -> Self {
        self.claude_previews.share_typing(lock);
        self
    }

    pub(crate) fn new(settings: Settings, store: Arc<Store>, backend: Arc<dyn Backend>) -> Self {
        super::tasks::arm();
        let shares = share::Shares::new({
            let store = store.clone();
            move |id| store.is_paired(id)
        });
        Self {
            attaches: Attaches::default(),
            backend,
            claude_previews: claude_commands::Previews::default(),
            cleanup: cleanup::Cooldowns::default(),
            health: health::Health::local(),
            lockout: Mutex::new(Lockout::default()),
            log_reading: pr_log::Once::default(),
            #[cfg(target_os = "linux")]
            login: None,
            merging: pr_log::Once::default(),
            peeks: crate::agent_peek::Cache::default(),
            peer_key: std::sync::OnceLock::new(),
            processes: processes::Processes::local(),
            recent_input: Mutex::new(None),
            routes: router::TABLES,
            settings,
            store,
            streams: Arc::new(AtomicUsize::new(0)),
            shares,
            tickets: super::confirm_ticket::Tickets::default(),
            wake: wake::detect,
        }
    }

    /// This API waiting for `login` before the routes not marked for before
    /// login answer; `None` (a launch with a display) never waits.
    #[cfg(target_os = "linux")]
    pub(crate) fn waiting_on(mut self, login: Option<super::headless::Login>) -> Self {
        self.login = login;
        self
    }

    /// Whether the computer still waits for its user to log in.
    #[cfg(not(target_os = "linux"))]
    pub(super) fn waiting_for_login(&self) -> bool {
        false
    }

    /// Whether remote control is off until login: waiting, with the start at
    /// boot switch off or never confirmed.
    #[cfg(target_os = "linux")]
    pub(super) fn closed_until_login(&self) -> bool {
        self.waiting_for_login()
            && !self
                .login
                .as_ref()
                .is_some_and(super::headless::Login::remote_before_login)
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn closed_until_login(&self) -> bool {
        false
    }

    /// Whether the computer still waits for its user to log in.
    #[cfg(target_os = "linux")]
    pub(super) fn waiting_for_login(&self) -> bool {
        self.login
            .as_ref()
            .is_some_and(|login| login.state() == super::headless::LoginState::WaitingForLogin)
    }

    /// Monotonic counter incremented on every `LoginState` transition.
    #[cfg(target_os = "linux")]
    pub(super) fn login_epoch(&self) -> u64 {
        self.login.as_ref().map_or(0, super::headless::Login::epoch)
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn login_epoch(&self) -> u64 {
        0
    }

    /// Whether the app is switching between headless and a display.
    #[cfg(target_os = "linux")]
    pub(super) fn switching(&self) -> bool {
        self.login
            .as_ref()
            .is_some_and(super::headless::Login::switching)
    }

    /// Keeps `action` in the pre-login history while the computer waits for
    /// its user to log in.
    #[cfg(target_os = "linux")]
    pub(super) fn record_before_login(
        &self,
        action: super::prelogin_history::Action,
        device: Option<&str>,
        status: Option<u16>,
    ) {
        let Some(login) = self
            .login
            .as_ref()
            .filter(|login| login.state() == super::headless::LoginState::WaitingForLogin)
        else {
            return;
        };
        login.history().record(super::prelogin_history::Entry {
            action,
            at: chrono::Utc::now(),
            device: device.map(str::to_owned),
            status,
        });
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

    /// Replaces the route tables, so a test can leave a row out.
    #[cfg(test)]
    pub(super) fn with_routes(mut self, routes: &'static [router::Table]) -> Self {
        self.routes = routes;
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

    /// The paired phone behind the request's token. A missing or unknown token
    /// counts toward the lockout.
    fn authenticate(&self, request: &Request, now: Instant) -> Result<Device, Response> {
        if self.locked(now, request.peer, Attempt::Token) {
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
            // A peer's token works only on the peer listener, so a page or
            // process reaching the phone listener cannot use a stolen one.
            Some(device) if device.kind != Kind::Peer || request.listener == Listener::Peer => {
                Ok(device)
            }
            _ => {
                self.fail(now, request.peer, Attempt::Token);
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
            // A headless computer waiting for its user says so, for the phone's badge.
            if self.waiting_for_login() {
                overview["login"] = "waiting".into();
            }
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

    fn locked(&self, now: Instant, peer: Option<IpAddr>, attempt: Attempt) -> bool {
        self.lockout
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .locked(now, peer, attempt)
    }

    fn fail(&self, now: Instant, peer: Option<IpAddr>, attempt: Attempt) {
        self.lockout
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fail(now, peer, attempt);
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
        if !matches!(
            router::lookup(self.routes, STREAM_PATH, Method::Get),
            router::Lookup::Found { .. }
        ) {
            return Err(router::not_found());
        }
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
        if request.path == peer_hello::PATH {
            return self.peer_hello(request);
        }
        if request.path == "/api/pair" {
            // Before login only a code issued over SSH pairs (`AllowSshCode`).
            return match request.method {
                Method::Post => {
                    let response = self.pair(request, now, unix);
                    #[cfg(target_os = "linux")]
                    self.record_pair(request, response.status);
                    response
                }
                Method::Get => error(405, "method", "Use POST"),
            };
        }
        match self.authenticate(request, now) {
            Ok(device) => self.route(request, &device, now),
            Err(response) => response,
        }
    }

    /// Keeps a pairing attempt made before login, with the name it claimed,
    /// bounded as pairing bounds it.
    #[cfg(target_os = "linux")]
    fn record_pair(&self, request: &Request, status: u16) {
        let body = parse_body(request);
        let name = body
            .as_ref()
            .and_then(|body| body.get("name")?.as_str())
            .map(|name| name.chars().take(MAX_NAME).collect::<String>());
        self.record_before_login(
            super::prelogin_history::Action::Pair,
            name.as_deref(),
            Some(status),
        );
    }

    fn pair(&self, request: &Request, now: Instant, unix: i64) -> Response {
        if self.locked(now, request.peer, Attempt::Pair) {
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
        if self.closed_until_login() {
            return waiting_for_login();
        }
        let codes = match self.waiting_for_login() {
            true => Codes::SshOnly,
            false => Codes::Any,
        };
        match self
            .store
            .redeem_with(code, name, (now, unix), request.listener, codes)
        {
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
                self.fail(now, request.peer, Attempt::Pair);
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

/// What a call during a switch between headless and a display is told: try
/// again in about a second (the first switch to a display takes up to five).
#[cfg(target_os = "linux")]
pub(super) fn switching() -> Response {
    json_response(
        503,
        &json!({
            "error": "switching",
            "message": "OFA is switching displays; try again",
            "retry_after_ms": 1000,
        }),
    )
}

/// What a call refused until the user logs in is told.
pub(super) fn waiting_for_login() -> Response {
    error(
        503,
        "waiting_for_login",
        "The computer is waiting for its user to log in",
    )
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
