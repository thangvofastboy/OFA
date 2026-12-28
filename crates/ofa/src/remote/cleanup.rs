//! A paired phone and the computer's Clean up. `GET /api/cleanup` reads the
//! drawer and never opens it; `POST /api/cleanup/open`, and `/ask` that older
//! phones send, opens it for review. Under `phone_cleanup =
//! "confirm_on_phone"`, `POST /api/cleanup/remove` starts what the phone
//! picked after the drawer's countdown and `POST /api/cleanup/cancel` stops
//! that countdown; both, and the drawer's lines, need the terminal secret
//! off a tailnet or loopback address. The window checks every pick itself:
//! this side gates, bounds and carries it, and hands it to the UI thread.
use super::{
    api::{Backend, Failure, MAX_MESSAGE, error, failure_response, json_response, parse_body},
    cleanup_auto, cleanup_junk,
    config::PhoneCleanup,
    desk,
    http::{Request, Response},
};
use crate::{
    cleanup::{AiCandidate, MAX_PHONE_IDS, PhoneRefusal, PhoneRequest, ScanRef, ai_pick},
    window::HerdrWindow,
};
use gpui::{App, WindowHandle};
use serde_json::{Value, json};
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// How long after one opened drawer, or one accepted removal, the next is
/// turned away.
const COOLDOWN: Duration = Duration::from_secs(30);

/// Why a phone's removal or cancel did not go through.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    /// The app did not take the call: busy, not answering, or declining.
    #[error("OFA did not take the clean up call")]
    App(Failure),
    #[error(transparent)]
    Refused(#[from] PhoneRefusal),
    // keep-sorted end
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::App(failure)
    }
}

/// A call allowed once per [`COOLDOWN`]. The slot is taken before the app is
/// asked, so two calls at once make one, and given back when the app did not
/// take the call.
#[derive(Debug, Default)]
pub(super) struct Cooldown(Mutex<Option<Instant>>);

/// A slot taken at `at`, until given back.
pub(super) struct Taken<'a> {
    at: Instant,
    before: Option<Instant>,
    cooldown: &'a Cooldown,
}

impl Cooldown {
    fn last(&self) -> MutexGuard<'_, Option<Instant>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The slot at `now`, or `None` within [`COOLDOWN`] of the last.
    pub(super) fn take(&self, now: Instant) -> Option<Taken<'_>> {
        let mut last = self.last();
        if last
            .and_then(|at| now.checked_duration_since(at))
            .is_some_and(|since| since < COOLDOWN)
        {
            return None;
        }
        Some(Taken {
            at: now,
            before: last.replace(now),
            cooldown: self,
        })
    }
}

impl Taken<'_> {
    pub(super) fn give_back(self) {
        let mut last = self.cooldown.last();
        // A call that took the slot since keeps it.
        if *last == Some(self.at) {
            *last = self.before;
        }
    }
}

/// The calls that open a window or start a removal on the computer, each
/// with its own slot.
#[derive(Debug, Default)]
pub(super) struct Cooldowns {
    /// Changing automatic clean up's setting.
    pub(super) auto: Cooldown,
    /// Changing junk process clean up's setting.
    pub(super) junk: Cooldown,
    /// The confirm nonces junk process clean up's setting hands out.
    pub(super) junk_nonces: cleanup_auto::Nonces<crate::config::JunkScopes>,
    /// Running junk process clean up now.
    pub(super) junk_run: Cooldown,
    /// The confirm nonces automatic clean up's setting hands out.
    pub(super) nonces: cleanup_auto::Nonces,
    open: Cooldown,
    remove: Cooldown,
    /// Running automatic clean up now.
    pub(super) run: Cooldown,
    /// What the `auto` field last read.
    pub(super) view: cleanup_auto::ViewCache,
}

impl Cooldowns {
    /// Opens the drawer, which scans, under `ask` or `confirm_on_phone`. The
    /// body is not read: the call has nothing to say but that it was made.
    /// A drawer already open is left as it is, so it gives the slot back.
    pub(super) fn open(
        &self,
        setting: PhoneCleanup,
        backend: &dyn Backend,
        now: Instant,
    ) -> Response {
        if setting == PhoneCleanup::Off {
            return error(
                403,
                "cleanup_disabled",
                "Phone clean up is off; turn it on in the Remote control window on the computer",
            );
        }
        let Some(taken) = self.open.take(now) else {
            return error(
                429,
                "too_soon",
                "A clean up was asked a moment ago; confirm it on the computer",
            );
        };
        match backend.ask_cleanup() {
            Ok(value) => {
                if value.get("already_open") == Some(&Value::Bool(true)) {
                    taken.give_back();
                }
                json_response(200, &value)
            }
            Err(failure) => {
                taken.give_back();
                failure_response(failure)
            }
        }
    }

    /// Hands the phone's pick to the window, which counts down before it
    /// removes anything: `202` with the seconds, or why not. Only an accepted
    /// pick keeps the slot.
    pub(super) fn remove(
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
        let picked = parse_body(request).and_then(|body| Some((scan_of(&body)?, ids_of(&body)?)));
        let Some((scan, ids)) = picked else {
            return error(
                400,
                "bad_request",
                &format!("Send {{\"scan\", \"window\", \"ids\"}} with 1 to {MAX_PHONE_IDS} ids"),
            );
        };
        let Some(taken) = self.remove.take(now) else {
            return error(
                429,
                "too_soon",
                "A clean up was started a moment ago; wait before the next",
            );
        };
        let request = PhoneRequest {
            device: device.to_owned(),
            ids,
            scan,
        };
        match backend.cleanup_remove(request) {
            Ok(starts_in) => {
                json_response(202, &json!({ "started": true, "starts_in": starts_in }))
            }
            Err(failure) => {
                taken.give_back();
                refused(failure)
            }
        }
    }
}

/// What a phone reads: the setting to any paired phone, and the drawer's
/// lines, state and report only under `confirm_on_phone` and behind the
/// secret. Never opens or scans.
///
/// `auto` and `junk` carry automatic and junk process clean up's flags for
/// any paired phone, and their whole views only past the gate; each is left
/// out when the config cannot be read.
pub(super) fn view(
    cooldowns: &Cooldowns,
    setting: PhoneCleanup,
    backend: &dyn Backend,
    gate: impl FnOnce() -> Result<(), Response>,
    now: Instant,
) -> Response {
    if setting != PhoneCleanup::ConfirmOnPhone {
        let mut view = json!({ "setting": setting });
        if let Some(fields) = view.as_object_mut() {
            fields.extend(auto_and_junk(cooldowns, backend, false, now));
        }
        return json_response(200, &view);
    }
    if let Err(denied) = gate() {
        return denied;
    }
    match backend.cleanup_view() {
        Ok(mut view) => match view.as_object_mut() {
            Some(fields) => {
                // The phone reads only the phase from `state`. A finished
                // scan's state also holds the drawer's whole list and its last
                // removal, unbounded, which `lines` and `report` carry bounded.
                if let Some(state) = fields.get_mut("state").and_then(Value::as_object_mut) {
                    state.remove("report");
                    state.remove("last_removal");
                }
                fields.insert("setting".to_owned(), json!(setting));
                fields.extend(auto_and_junk(cooldowns, backend, true, now));
                json_response(200, &view)
            }
            None => failure_response(Failure::Unavailable),
        },
        Err(failure) => failure_response(failure),
    }
}

/// The `auto` and `junk` fields, `whole` past the gate.
fn auto_and_junk(
    cooldowns: &Cooldowns,
    backend: &dyn Backend,
    whole: bool,
    now: Instant,
) -> impl Iterator<Item = (String, Value)> {
    let auto = cooldowns.view.field(backend, whole, now);
    let junk = cleanup_junk::field(cooldowns, backend, whole, now);
    [("auto", auto), ("junk", junk)]
        .into_iter()
        .filter_map(|(key, field)| Some((key.to_owned(), field?)))
}

/// Stops the countdown of the removal the body's scan named, gated as a
/// removal is.
pub(super) fn cancel(
    setting: PhoneCleanup,
    backend: &dyn Backend,
    gate: impl FnOnce() -> Result<(), Response>,
    request: &Request,
) -> Response {
    if let Err(denied) = confirm_gate(setting, gate) {
        return denied;
    }
    let Some(scan) = parse_body(request).as_ref().and_then(scan_of) else {
        return error(400, "bad_request", "Send {\"scan\", \"window\"}");
    };
    match backend.cleanup_cancel(scan) {
        Ok(()) => json_response(200, &json!({ "cancelled": true })),
        Err(failure) => refused(failure),
    }
}

/// Suggests safe phone-eligible cleanup item ids, gated identically to `remove`/`cancel`.
pub(super) fn ai_pick(
    setting: PhoneCleanup,
    backend: &dyn Backend,
    gate: impl FnOnce() -> Result<(), Response>,
) -> Response {
    if let Err(denied) = confirm_gate(setting, gate) {
        return denied;
    }
    match backend.cleanup_ai_pick() {
        Ok(value) => json_response(200, &value),
        Err(failure) => refused(failure),
    }
}

/// Removing and cancelling: only under `confirm_on_phone`, then behind the
/// secret.
pub(super) fn confirm_gate(
    setting: PhoneCleanup,
    gate: impl FnOnce() -> Result<(), Response>,
) -> Result<(), Response> {
    if setting != PhoneCleanup::ConfirmOnPhone {
        return Err(error(
            403,
            "cleanup_disabled",
            "Confirming a clean up on the phone is off; choose it in the Remote control window on the computer",
        ));
    }
    gate()
}

/// The scan a body names: `scan` a number and `window` the window's id as
/// text, as the view sends it.
fn scan_of(body: &Value) -> Option<ScanRef> {
    Some(ScanRef {
        id: body.get("scan")?.as_u64()?,
        window: body.get("window")?.as_str()?.parse().ok()?,
    })
}

/// The 1 to [`MAX_PHONE_IDS`] line ids a body names.
fn ids_of(body: &Value) -> Option<Vec<usize>> {
    let ids = body.get("ids")?.as_array()?;
    if ids.is_empty() || ids.len() > MAX_PHONE_IDS {
        return None;
    }
    ids.iter()
        .map(|id| usize::try_from(id.as_u64()?).ok())
        .collect()
}

/// A refusal's status: a pick the phone may not make is 403, a malformed one
/// 400, and a list or drawer that moved on 409. The code is the window's.
fn refused(rejected: Error) -> Response {
    let refusal = match rejected {
        Error::App(failure) => return failure_response(failure),
        Error::Refused(refusal) => refusal,
    };
    let status = match refusal {
        PhoneRefusal::Empty | PhoneRefusal::TooMany(_) => 400,
        PhoneRefusal::ComputerOnly(_)
        | PhoneRefusal::Open(_)
        | PhoneRefusal::SshDevice
        | PhoneRefusal::Unknown(_)
        | PhoneRefusal::Workspace(_) => 403,
        PhoneRefusal::Busy
        | PhoneRefusal::Changed
        | PhoneRefusal::NotLocal
        | PhoneRefusal::NotStarted
        | PhoneRefusal::NothingPending => 409,
    };
    let message: String = refusal.to_string().chars().take(MAX_MESSAGE).collect();
    error(status, refusal.code(), &message)
}

/// The active window's drawer as a phone reads it. UI thread.
pub(super) fn read_window(cx: &mut App) -> Result<Value, Failure> {
    desk::with_window(cx, |view, window, _| {
        serde_json::to_value(view.phone_cleanup_view(window)).map_err(|_| Failure::Unavailable)
    })
}

/// Hands the phone's pick to the active window; a pick from another
/// window's list is refused there as changed. UI thread.
pub(super) fn remove_in_window(
    cx: &mut App,
    request: PhoneRequest,
) -> Result<Result<u64, PhoneRefusal>, Failure> {
    desk::with_window(cx, |view, window, cx| {
        Ok(view.phone_cleanup_remove(request, window, cx))
    })
}

/// Cancels in the window `scan` names, active or not: the phone may have
/// moved the computer to another window since. A window that is gone has
/// nothing waiting. UI thread.
pub(super) fn cancel_in_window(
    cx: &mut App,
    scan: ScanRef,
) -> Result<Result<(), PhoneRefusal>, Failure> {
    let Some(handle) = window_by_id(cx, scan.window) else {
        return Ok(Err(PhoneRefusal::NothingPending));
    };
    handle
        .update(cx, |view, _, cx| view.phone_cleanup_cancel(scan, cx))
        .map_err(|_| Failure::Unavailable)
}

pub(super) type AiCandidates = (Vec<AiCandidate>, Option<String>);

/// Snapshots phone-eligible AI candidates on the UI thread without blocking.
pub(super) fn ai_candidates_in_window(
    cx: &mut App,
) -> Result<Result<AiCandidates, PhoneRefusal>, Failure> {
    desk::with_window(cx, |view, _, cx| Ok(view.phone_cleanup_ai_candidates(cx)))
}

/// Runs AI or rule selection off the UI thread and formats the phone reply.
pub(super) fn run_ai_pick(candidates: Vec<AiCandidate>, model: Option<String>) -> Value {
    let result = ai_pick::pick(&candidates, true, model.as_deref());
    json!({
        "ids": result.indices,
        "source": result.source,
        "summary": result.summary,
    })
}

/// The OFA window whose id is `id`, as the view names it.
pub(super) fn window_by_id(cx: &App, id: u64) -> Option<WindowHandle<HerdrWindow>> {
    crate::autopilot::windows(cx)
        .into_iter()
        .find(|handle| handle.window_id().as_u64() == id)
}
