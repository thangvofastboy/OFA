//! A paired phone and automatic clean up: `GET /api/cleanup` carries its
//! `auto` field, and `POST /api/cleanup/auto`, `/auto/run` and
//! `/auto/cancel` change it, run it now and cancel it. Every POST is behind
//! `phone_cleanup = "confirm_on_phone"` and the terminal secret.
//!
//! A phone never turns SSH devices on, and its run now covers this machine
//! only. The first time a phone, by its paired `Device.id` (never the name it
//! gave), turns a scope on, the reply is a `409` with what may be deleted
//! and a nonce; repeating the call with that nonce stamps the scope with
//! that device id and arms it. The nonce is single-use, bound to the device
//! id and the scopes, kept in memory and good for [`NONCE_FOR`]. The server
//! cannot prove the phone showed the text: the nonce only proves a second,
//! deliberate call made after it was fetched.
use super::{
    api::{Backend, Failure, error, failure_response, json_response, parse_body},
    cleanup::{Cooldowns, confirm_gate},
    config::PhoneCleanup,
    devices,
    http::{Request, Response},
};
use crate::{
    config::{AUTO_EVERY_HOURS, AutoChange, AutoScopes, Cleanup},
    control::AutoStatus,
    housekeeping::{
        Trigger,
        run::{self, ActiveRun, RunId},
        schedule,
        state::{Found, Granter, Read, Scope, SkipReason, State},
    },
    i18n::{tr, trf},
    window::automatic_countdown_secs,
};
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// The paths [`Cooldowns::auto_route`] answers.
pub(super) const ROUTES: [&str; 3] = [SETTINGS, RUN, CANCEL];
const CANCEL: &str = "/api/cleanup/auto/cancel";
const RUN: &str = "/api/cleanup/auto/run";
const SETTINGS: &str = "/api/cleanup/auto";

/// Why automatic clean up's setting or state was not saved.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    /// The app did not take the call.
    #[error("OFA did not take the automatic clean up call")]
    App(Failure),
    #[error("Automatic clean up's setting or state was not saved")]
    Save(#[source] Box<crate::Error>),
    // keep-sorted end
}

/// What saving a change of automatic clean up gives.
pub(crate) type Saved = Result<(), Error>;

impl Error {
    /// Another OFA version wrote the state file, which this one leaves alone.
    pub(super) fn other_version(&self) -> bool {
        let Self::Save(error) = self else {
            return false;
        };
        matches!(
            **error,
            crate::Error::Housekeeping(crate::housekeeping::Error::OtherVersion)
        )
    }
}

/// How long a confirm nonce is good for.
pub(super) const NONCE_FOR: Duration = Duration::from_secs(120);
/// How long `GET /api/cleanup` reuses the config and state it read.
pub(super) const VIEW_FOR: Duration = Duration::from_secs(3);
/// The records the phone's view carries, newest first.
pub(super) const PHONE_RECORDS: usize = 5;
/// The most nonces kept at once; the oldest goes first. One per paired
/// device is the most a phone can need.
const MAX_NONCES: usize = 16;
/// The most characters of an SSH device's name the view carries.
const MAX_HOST_CHARS: usize = 300;
/// The longest nonce a body may carry.
const MAX_NONCE_LEN: usize = 64;

/// A nonce issued to one device for turning `scopes` on.
#[derive(Debug)]
struct Nonce<S> {
    issued: Instant,
    scopes: S,
    value: String,
}

/// The confirm nonces, one per device id, for automatic clean up's scopes
/// or, in their own set, junk process clean up's.
#[derive(Debug, Default)]
pub(super) struct Nonces<S = AutoScopes>(Mutex<HashMap<String, Nonce<S>>>);

impl<S: Copy + PartialEq> Nonces<S> {
    /// A fresh nonce for `device` turning `scopes` on, replacing any it had.
    pub(super) fn issue(&self, device: &str, scopes: S, now: Instant) -> Option<String> {
        let value = devices::random_hex::<16>().ok()?;
        let mut nonces = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        nonces.retain(|_, nonce| now.saturating_duration_since(nonce.issued) < NONCE_FOR);
        while nonces.len() >= MAX_NONCES && !nonces.contains_key(device) {
            let Some(oldest) = nonces
                .iter()
                .min_by_key(|(_, nonce)| nonce.issued)
                .map(|(device, _)| device.clone())
            else {
                break;
            };
            nonces.remove(&oldest);
        }
        nonces.insert(
            device.to_owned(),
            Nonce {
                issued: now,
                scopes,
                value: value.clone(),
            },
        );
        Some(value)
    }

    /// Spends `device`'s nonce: whether it is `value`, for exactly `scopes`,
    /// and not expired. Any use spends it, a wrong one included.
    pub(super) fn spend(&self, device: &str, value: &str, scopes: S, now: Instant) -> bool {
        let mut nonces = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(nonce) = nonces.remove(device) else {
            return false;
        };
        devices::same(nonce.value.as_bytes(), value.as_bytes())
            && nonce.scopes == scopes
            && now.saturating_duration_since(nonce.issued) < NONCE_FOR
    }
}

/// What a phone asks of `POST /api/cleanup/auto`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    after_scan: Option<bool>,
    confirm: Option<String>,
    every_hours: Option<u64>,
    ssh: Option<bool>,
}

impl Asked {
    /// The body, or `None` when it is not one: an unknown field, a value of
    /// the wrong type, or nothing asked.
    fn parse(body: &Value) -> Option<Self> {
        let mut asked = Self::default();
        for (key, value) in body.as_object()? {
            match key.as_str() {
                "after_scan" => asked.after_scan = Some(value.as_bool()?),
                "confirm" => {
                    let nonce = value
                        .as_str()
                        .filter(|nonce| nonce.len() <= MAX_NONCE_LEN)?;
                    asked.confirm = Some(nonce.to_owned());
                }
                "every_hours" => asked.every_hours = Some(value.as_u64()?),
                "ssh" => asked.ssh = Some(value.as_bool()?),
                _ => return None,
            }
        }
        let asks = asked.after_scan.is_some() || asked.every_hours.is_some() || asked.ssh.is_some();
        asks.then_some(asked)
    }

    /// The config edits it makes to `before`, in the order they are written.
    fn changes(&self, before: &Cleanup) -> Vec<AutoChange> {
        let mut changes = Vec::new();
        if let Some(on) = self.after_scan.filter(|on| *on != before.auto_after_scan) {
            changes.push(AutoChange::AfterScan(on));
        }
        if let Some(hours) = self
            .every_hours
            .filter(|hours| *hours != before.auto_every_hours)
        {
            changes.push(AutoChange::EveryHours(hours));
        }
        if let Some(on) = self.ssh.filter(|on| *on != before.auto_ssh) {
            changes.push(AutoChange::Ssh(on));
        }
        changes
    }

    /// The scopes it turns on; never SSH devices.
    fn turns_on(&self) -> AutoScopes {
        AutoScopes {
            after_scan: self.after_scan == Some(true),
            schedule: self.every_hours.is_some_and(|hours| hours > 0),
            ssh: false,
        }
    }
}

/// The scopes in `scopes`, one at a time.
fn each(scopes: AutoScopes) -> impl Iterator<Item = Scope> {
    [
        (Scope::AfterScan, scopes.after_scan),
        (Scope::Schedule, scopes.schedule),
        (Scope::Ssh, scopes.ssh),
    ]
    .into_iter()
    .filter_map(|(scope, on)| on.then_some(scope))
}

fn scopes_of(scopes: impl IntoIterator<Item = Scope>) -> AutoScopes {
    let mut all = AutoScopes::default();
    for scope in scopes {
        match scope {
            Scope::AfterScan => all.after_scan = true,
            Scope::Schedule => all.schedule = true,
            Scope::Ssh => all.ssh = true,
        }
    }
    all
}

/// Whether `device` confirmed `scope` from this phone before.
fn stamped(state: &State, scope: Scope, device: &str) -> bool {
    let consent = &state.consent.files;
    let scope = match scope {
        Scope::AfterScan => &consent.after_scan,
        Scope::Schedule => &consent.schedule,
        Scope::Ssh => &consent.ssh,
    };
    scope.phones.contains_key(device)
}

/// What the phone shows before it confirms `scopes`, in the computer's
/// language: the same words as the Settings confirm.
fn confirm_text(scopes: AutoScopes, cleanup: &Cleanup) -> Value {
    let mut deletes = Vec::new();
    if scopes.after_scan {
        deletes.push(tr("After each scan you start").to_owned());
    }
    if scopes.schedule {
        deletes.push(trf(
            "Every {} hours, on its own",
            &[&cleanup.auto_every_hours],
        ));
    }
    deletes.push(trf(
        "It may delete what the AI picks as safe: build caches and artifacts, dev tool caches, logs, merged worktrees, and unused Docker images and build cache. Up to {} GiB per run, after a countdown you can stop.",
        &[&cleanup.auto_max_gib],
    ));
    if scopes.schedule {
        deletes.push(
            tr("Before a scheduled clean up deletes anything, OFA warns on the desktop, even with notifications off.")
                .to_owned(),
        );
    }
    let title = tr("Turn on automatic clean up?");
    let never = [tr(
        "It never deletes anything in a project or folder a terminal pane is in, system files that need root, the Trash, temp folders, snap data, or Docker containers and volumes, and it never stops a container.",
    )];
    json!({ "title": title, "deletes": deletes, "never": never })
}

/// The flags `[cleanup]` holds, which any paired phone may read.
pub(super) fn flags(cleanup: &Cleanup) -> Value {
    json!({
        "after_scan": cleanup.auto_after_scan,
        "every_hours": cleanup.auto_every_hours,
        "ssh": cleanup.auto_ssh,
    })
}

/// The whole `auto` field, for a phone past the gate: the flags, each
/// scope's consent, the next run, the last skip, the run in progress and
/// the last [`PHONE_RECORDS`] records.
pub(super) fn view(
    cleanup: &Cleanup,
    read: &Read,
    running: Option<ActiveRun>,
    now: Instant,
) -> Value {
    let (host, countdown_left) = running.as_ref().map_or((None, None), |run| {
        let host = run
            .host
            .as_deref()
            .map(|host| host.chars().take(MAX_HOST_CHARS).collect::<String>());
        let left = run
            .countdown_until
            .map(|until| until.saturating_duration_since(now).as_secs());
        (host, left)
    });
    let status = AutoStatus::new(
        read,
        cleanup,
        running,
        chrono::Utc::now(),
        schedule::since_launch(),
    );
    let phone_running = status.running.as_ref().map(|run| {
        json!({
            "run": run.id,
            "phase": run.phase,
            "host": host,
            "trigger": run.trigger,
            "countdown_left": countdown_left,
        })
    });
    let mut view = flags(cleanup);
    if let Some(fields) = view.as_object_mut() {
        let more: [(&str, Value); 8] = [
            (
                "consent",
                json!({
                    "after_scan": status.after_scan,
                    "schedule": status.schedule,
                    "ssh": status.ssh,
                }),
            ),
            ("delay_secs", json!(status.delay_secs)),
            (
                "history",
                json!(&status.history[..PHONE_RECORDS.min(status.history.len())]),
            ),
            ("last_skip", json!(status.last_skip)),
            ("max_gib", json!(status.max_gib)),
            ("next_due", json!(status.next)),
            ("running", json!(phone_running)),
            ("state_file", json!(status.state_file)),
        ];
        fields.extend(more.map(|(key, value)| (key.to_owned(), value)));
    }
    view
}

/// The config and the state file as last read for the `auto` field, so a
/// phone polling `GET /api/cleanup` reads the disk at most once per
/// [`VIEW_FOR`]. The run in progress is always read live.
#[derive(Debug, Default)]
pub(super) struct ViewCache(Mutex<Option<Cached>>);

#[derive(Debug)]
struct Cached {
    at: Instant,
    cleanup: Cleanup,
    /// None until a view past the gate needed it.
    read: Option<Read>,
}

impl ViewCache {
    /// The `auto` field as the gate allows: the whole view, else the flags.
    /// `None` when the config cannot be read.
    pub(super) fn field(&self, backend: &dyn Backend, whole: bool, now: Instant) -> Option<Value> {
        self.render(backend, whole, now, |cleanup, read| match read {
            Some(read) => view(cleanup, read, run::active(), now),
            None => flags(cleanup),
        })
    }

    /// `render` of the config and, when `whole`, the state file, read at
    /// most once per [`VIEW_FOR`]. `None` when either cannot be read.
    pub(super) fn render(
        &self,
        backend: &dyn Backend,
        whole: bool,
        now: Instant,
        render: impl FnOnce(&Cleanup, Option<&Read>) -> Value,
    ) -> Option<Value> {
        let mut cached = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let fresh = cached.as_ref().is_some_and(|cached| {
            now.saturating_duration_since(cached.at) < VIEW_FOR && (!whole || cached.read.is_some())
        });
        if !fresh {
            let cleanup = backend.cleanup_auto_config().ok()?;
            let read = if whole {
                Some(backend.cleanup_auto_read().ok()?)
            } else {
                None
            };
            *cached = Some(Cached {
                at: now,
                cleanup,
                read,
            });
        }
        let cached = cached.as_ref()?;
        Some(render(
            &cached.cleanup,
            cached.read.as_ref().filter(|_| whole),
        ))
    }

    /// Forgets what was read, after a change was written.
    pub(super) fn clear(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

fn too_soon() -> Response {
    error(
        429,
        "too_soon",
        "Automatic clean up was changed a moment ago; wait before the next",
    )
}

fn not_saved() -> Response {
    error(
        503,
        "not_saved",
        "Automatic clean up's setting could not be saved on the computer",
    )
}

fn other_version() -> Response {
    error(
        409,
        "other_version",
        "Automatic clean up's state was written by another OFA version, or could not be read; turn it on in Settings > Clean up on the computer",
    )
}

impl Cooldowns {
    /// Answers `path`, one of [`ROUTES`], for paired phone `device`.
    #[expect(clippy::too_many_arguments, reason = "one route's whole context")]
    pub(super) fn auto_route(
        &self,
        path: &str,
        get: bool,
        setting: PhoneCleanup,
        backend: &dyn Backend,
        gate: impl FnOnce() -> Result<(), Response>,
        request: &Request,
        device: &str,
        now: Instant,
    ) -> Response {
        if get {
            return error(405, "method", "Use POST");
        }
        match path {
            SETTINGS => self.auto(setting, backend, gate, request, device, now),
            RUN => self.run_now(setting, backend, gate, request, device, now),
            _ => cancel(setting, backend, gate, request),
        }
    }

    /// `POST /api/cleanup/auto`: turns scopes off, changes the interval, or
    /// turns scopes on, with the nonce confirm the first time `device` does.
    /// Only a call that changed something keeps the slot.
    pub(super) fn auto(
        &self,
        setting: PhoneCleanup,
        backend: &dyn Backend,
        gate: impl FnOnce() -> Result<(), Response>,
        request: &Request,
        device: &str,
        now: Instant,
    ) -> Response {
        if let Err(denied) = confirm_gate(setting, gate) {
            return denied;
        }
        let Some(asked) = parse_body(request).as_ref().and_then(Asked::parse) else {
            return error(
                400,
                "bad_request",
                "Send {\"after_scan\"?: bool, \"every_hours\"?: hours, \"ssh\"?: false, \"confirm\"?: nonce}",
            );
        };
        if asked.ssh == Some(true) {
            return error(
                403,
                "ssh_at_computer",
                "Turn SSH devices on in Settings > Clean up on the computer",
            );
        }
        if let Some(hours) = asked.every_hours
            && hours != 0
            && !AUTO_EVERY_HOURS.contains(&hours)
        {
            return error(
                400,
                "bad_request",
                &format!(
                    "every_hours is 0 (off) or {} to {}",
                    AUTO_EVERY_HOURS.start(),
                    AUTO_EVERY_HOURS.end()
                ),
            );
        }
        let Some(taken) = self.auto.take(now) else {
            return too_soon();
        };
        self.apply(&asked, backend, device, now)
            .unwrap_or_else(|response| {
                taken.give_back();
                response
            })
    }

    /// Ok when it changed something, so the call keeps its cooldown slot;
    /// Err for a refusal, or a 200 that changed nothing.
    fn apply(
        &self,
        asked: &Asked,
        backend: &dyn Backend,
        device: &str,
        now: Instant,
    ) -> Result<Response, Response> {
        let (Ok(before), Ok(read)) = (backend.cleanup_auto_config(), backend.cleanup_auto_read())
        else {
            return Err(failure_response(Failure::Unavailable));
        };
        let mut after = before.clone();
        let changes = asked.changes(&before);
        for change in &changes {
            change.apply(&mut after);
        }
        let scopes_after = after.auto_scopes();
        // Scopes asked on that do not act yet.
        let armed = read.state.active(scopes_after);
        let wanted: Vec<Scope> = each(asked.turns_on())
            .filter(|scope| !each(armed).any(|on| on == *scope))
            .collect();
        if changes.is_empty() && wanted.is_empty() {
            let auto = self
                .view
                .field(backend, true, now)
                .unwrap_or_else(|| flags(&after));
            return Err(json_response(200, &json!({ "auto": auto })));
        }
        if !wanted.is_empty() && matches!(read.found, Found::OtherVersion | Found::Unreadable) {
            return Err(other_version());
        }
        let (known, new): (Vec<Scope>, Vec<Scope>) = wanted
            .iter()
            .partition(|scope| stamped(&read.state, **scope, device));
        let confirming = scopes_of(new.iter().copied());
        if confirming.any() {
            let confirmed = asked
                .confirm
                .as_deref()
                .is_some_and(|nonce| self.nonces.spend(device, nonce, confirming, now));
            if !confirmed {
                return Err(self.confirm_needed(device, confirming, &after, now));
            }
        }
        // From here the files change: what the view read is stale.
        self.view.clear();
        // A turn-off disarms before its key goes, so a failed disarm changes
        // nothing.
        if before.auto_scopes().newly_on(scopes_after).any() {
            let disarmed = backend.cleanup_auto_update(&mut |state: &mut State| {
                state.follow_cleanup(scopes_after, after.junk_scopes());
            });
            // Another version's file arms nothing here, so there is
            // nothing to disarm.
            if let Err(error) = disarmed
                && !error.other_version()
            {
                return Err(not_saved());
            }
        }
        for change in changes {
            if backend.cleanup_auto_write(change).is_err() {
                return Err(not_saved());
            }
        }
        if !wanted.is_empty() {
            let at = chrono::Utc::now();
            let granter = Granter::Phone(device.to_owned());
            let armed = backend.cleanup_auto_update(&mut |state: &mut State| {
                state.follow_cleanup(scopes_after, after.junk_scopes());
                for scope in &new {
                    let _ = state.grant(*scope, &granter, at);
                }
                for scope in &known {
                    let _ = state.phone_turn_on(*scope, device);
                }
            });
            match armed {
                Ok(()) => {}
                Err(error) if error.other_version() => return Err(other_version()),
                Err(_) => return Err(not_saved()),
            }
        }
        let auto = self
            .view
            .field(backend, true, now)
            .unwrap_or_else(|| flags(&after));
        Ok(json_response(200, &json!({ "auto": auto })))
    }

    /// The `409` that asks the phone to show what may be deleted and confirm.
    fn confirm_needed(
        &self,
        device: &str,
        scopes: AutoScopes,
        after: &Cleanup,
        now: Instant,
    ) -> Response {
        let Some(nonce) = self.nonces.issue(device, scopes, now) else {
            return failure_response(Failure::Unavailable);
        };
        let names: Vec<&str> = each(scopes)
            .map(|scope| match scope {
                Scope::AfterScan => "after_scan",
                Scope::Schedule => "schedule",
                Scope::Ssh => "ssh",
            })
            .collect();
        json_response(
            409,
            &json!({
                "error": "confirm_needed",
                "confirm_needed": true,
                "nonce": nonce,
                "scopes": names,
                "text": confirm_text(scopes, after),
                "expires_in": NONCE_FOR.as_secs(),
            }),
        )
    }

    /// `POST /api/cleanup/auto/run`: runs the schedule's clean up now on this
    /// machine, never on SSH devices, recorded with `device`'s id. Needs the
    /// schedule on and confirmed. Skips the interval, the startup grace and
    /// the battery guard, because a person asked.
    pub(super) fn run_now(
        &self,
        setting: PhoneCleanup,
        backend: &dyn Backend,
        gate: impl FnOnce() -> Result<(), Response>,
        request: &Request,
        device: &str,
        now: Instant,
    ) -> Response {
        if let Err(denied) = confirm_gate(setting, gate) {
            return denied;
        }
        if !request.body.is_empty() && parse_body(request).is_none_or(|body| !empty(&body)) {
            return error(400, "bad_request", "Send {}");
        }
        let Some(taken) = self.run.take(now) else {
            return error(
                429,
                "too_soon",
                "A clean up was started a moment ago; wait before the next",
            );
        };
        let response = start(backend, device);
        if response.status != 202 {
            taken.give_back();
        }
        response
    }
}

pub(super) fn empty(body: &Value) -> bool {
    body.as_object().is_some_and(Map::is_empty)
}

fn start(backend: &dyn Backend, device: &str) -> Response {
    let (Ok(cleanup), Ok(read)) = (backend.cleanup_auto_config(), backend.cleanup_auto_read())
    else {
        return failure_response(Failure::Unavailable);
    };
    let scopes = cleanup.auto_scopes();
    if !scopes.schedule {
        return reason(
            "schedule_off",
            "Turn the schedule on first; a run now runs its clean up",
        );
    }
    if !read.state.active(scopes).schedule {
        return reason(
            "not_confirmed",
            "The schedule is on in the config file but not confirmed; confirm in Settings > Clean up or turn it on from this phone",
        );
    }
    match backend.cleanup_auto_run(device) {
        Ok(Ok(run)) => {
            let trigger = Trigger::PhoneRunNow {
                device_id: device.to_owned(),
            };
            let starts_in = automatic_countdown_secs(&trigger, cleanup.auto_delay_secs);
            // The countdown waits for the scan and the pick first.
            json_response(
                202,
                &json!({ "run": run, "starts_in": starts_in, "after_scan_and_pick": true }),
            )
        }
        Ok(Err(skip)) => {
            let (code, message) = skipped(skip);
            reason(code, message)
        }
        Err(failure) => failure_response(failure),
    }
}

/// A `409` with its `reason`.
pub(super) fn reason(code: &str, message: &str) -> Response {
    json_response(
        409,
        &json!({ "error": code, "reason": code, "message": message }),
    )
}

/// What a phone is told for a run now the computer did not start.
pub(super) fn skipped(skip: SkipReason) -> (&'static str, &'static str) {
    match skip {
        SkipReason::Busy => ("busy", "Another clean up is running on the computer"),
        SkipReason::Countdown => ("countdown", "A clean up is counting down on the computer"),
        SkipReason::DrawerOpen => (
            "drawer_open",
            "The Clean up drawer is open on the computer; close it first",
        ),
        SkipReason::NoLocalPeer => (
            "not_local",
            "No OFA window shows this computer's own Herdr session",
        ),
        SkipReason::NotConfirmed => (
            "not_confirmed",
            "Automatic clean up is not confirmed; confirm in Settings > Clean up",
        ),
        // A run now skips the battery guard; this is never answered.
        SkipReason::OnBattery => ("on_battery", "The computer runs on battery"),
        SkipReason::OtherProcess => (
            "other_process",
            "Another OFA on this computer is running a clean up",
        ),
        SkipReason::RunsAsRoot => (
            "runs_as_root",
            "OFA runs as root on the computer, and junk clean up never does",
        ),
        SkipReason::Unsupported => (
            "unsupported",
            "Junk clean up is not supported on the computer's platform",
        ),
    }
}

/// `POST /api/cleanup/auto/cancel`: cancels the automatic run `run` names,
/// in any phase and whatever window runs it. No cooldown.
pub(super) fn cancel(
    setting: PhoneCleanup,
    backend: &dyn Backend,
    gate: impl FnOnce() -> Result<(), Response>,
    request: &Request,
) -> Response {
    if let Err(denied) = confirm_gate(setting, gate) {
        return denied;
    }
    let run: Option<RunId> = parse_body(request)
        .filter(|body| body.as_object().is_some_and(|fields| fields.len() == 1))
        .and_then(|body| serde_json::from_value(body.get("run")?.clone()).ok());
    let Some(run) = run else {
        return error(400, "bad_request", "Send {\"run\"}");
    };
    match backend.cleanup_auto_cancel(run) {
        Ok(true) => json_response(200, &json!({ "cancelled": true, "run": run })),
        Ok(false) => reason(
            "nothing_running",
            "No automatic clean up with that id is running",
        ),
        Err(failure) => failure_response(failure),
    }
}
