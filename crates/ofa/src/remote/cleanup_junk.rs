//! A paired phone and junk process clean up: `GET /api/cleanup` carries its
//! `junk` field, and `POST /api/cleanup/junk` and `/junk/run` change it and
//! run it now. Cancelling goes through `/api/cleanup/auto/cancel`, the same
//! run ids. Every POST is behind `phone_cleanup = "confirm_on_phone"` and
//! the terminal secret.
//!
//! A phone never turns Docker stopping on, and its run now stops processes
//! only, never containers. The first time a phone, by its paired
//! `Device.id`, turns the schedule on, the reply is a `409` with what it
//! stops and a nonce, as for automatic clean up; repeating the call with
//! that nonce stamps the schedule with that device id and arms it.
use super::{
    api::{Backend, Failure, error, failure_response, json_response, parse_body},
    cleanup::{Cooldowns, confirm_gate},
    cleanup_auto::{empty, reason, skipped},
    config::PhoneCleanup,
    http::{Request, Response},
};
use crate::{
    config::{Cleanup, JUNK_EVERY_MINUTES, JunkChange, JunkScopes},
    control::JunkStatus,
    housekeeping::{
        run::{self, ActiveRun},
        schedule,
        state::{Found, Granter, Read, State, junk::JunkScope},
    },
    i18n::{tr, trf},
};
use serde_json::{Value, json};
use std::time::Instant;

/// The paths [`Cooldowns::junk_route`] answers.
pub(super) const ROUTES: [&str; 2] = [SETTINGS, RUN];
const RUN: &str = "/api/cleanup/junk/run";
const SETTINGS: &str = "/api/cleanup/junk";
/// The longest nonce a body may carry.
const MAX_NONCE_LEN: usize = 64;
/// The records the phone's view carries, newest first.
const PHONE_RECORDS: usize = 5;
/// The schedule alone: all a phone ever confirms.
const SCHEDULE: JunkScopes = JunkScopes {
    docker: false,
    schedule: true,
};

/// What a phone asks of `POST /api/cleanup/junk`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    confirm: Option<String>,
    docker: Option<bool>,
    every_minutes: Option<u64>,
}

impl Asked {
    /// The body, or `None` when it is not one: an unknown field, a value of
    /// the wrong type, or nothing asked.
    fn parse(body: &Value) -> Option<Self> {
        let mut asked = Self::default();
        for (key, value) in body.as_object()? {
            match key.as_str() {
                "confirm" => {
                    let nonce = value
                        .as_str()
                        .filter(|nonce| nonce.len() <= MAX_NONCE_LEN)?;
                    asked.confirm = Some(nonce.to_owned());
                }
                "docker" => asked.docker = Some(value.as_bool()?),
                "every_minutes" => asked.every_minutes = Some(value.as_u64()?),
                _ => return None,
            }
        }
        let asks = asked.docker.is_some() || asked.every_minutes.is_some();
        asks.then_some(asked)
    }

    /// The config edits it makes to `before`, in the order they are written.
    fn changes(&self, before: &Cleanup) -> Vec<JunkChange> {
        let mut changes = Vec::new();
        if let Some(on) = self.docker.filter(|on| *on != before.junk_docker) {
            changes.push(JunkChange::Docker(on));
        }
        if let Some(minutes) = self
            .every_minutes
            .filter(|minutes| *minutes != before.junk_every_minutes)
        {
            changes.push(JunkChange::EveryMinutes(minutes));
        }
        changes
    }
}

/// What the phone shows before it confirms the schedule, in the computer's
/// language: the same words as the Settings confirm.
fn confirm_text(cleanup: &Cleanup) -> Value {
    let stops = [trf(
        "Every {} minutes, it stops processes a closed pane or an earlier OFA left running: dev servers, watchers, language servers and MCP servers. Each gets SIGTERM, then SIGKILL after {} s.",
        &[&cleanup.junk_every_minutes, &cleanup.junk_term_secs],
    )];
    let never = [
        tr(
            "It never stops a process in an open pane, anything a person runs as root, a GUI app, an editor, a supervisor or what it is not sure about, and it checks each one again right before each signal.",
        ),
        tr(
            "A phone never turns on stopping Docker containers, and a run now from a phone stops processes only.",
        ),
    ];
    json!({ "title": tr("Turn on junk process clean up?"), "stops": stops, "never": never })
}

/// The flags `[cleanup]` holds for junk clean up, which any paired phone
/// may read.
fn flags(cleanup: &Cleanup) -> Value {
    json!({
        "docker": cleanup.junk_docker,
        "every_minutes": cleanup.junk_every_minutes,
    })
}

/// The whole `junk` field, for a phone past the gate: the flags, each
/// scope's consent, the next run, the last skip and finish, the run in
/// progress and the last [`PHONE_RECORDS`] records.
fn view(cleanup: &Cleanup, read: &Read, running: Option<ActiveRun>) -> Value {
    let status = JunkStatus::new(
        read,
        cleanup,
        running,
        chrono::Utc::now(),
        schedule::since_launch(),
    );
    let running = status
        .running
        .as_ref()
        .map(|run| json!({ "run": run.id, "phase": run.phase, "trigger": run.trigger }));
    let mut view = flags(cleanup);
    if let Some(fields) = view.as_object_mut() {
        let more: [(&str, Value); 9] = [
            (
                "consent",
                json!({ "docker": status.docker, "schedule": status.schedule }),
            ),
            (
                "history",
                json!(&status.history[..PHONE_RECORDS.min(status.history.len())]),
            ),
            ("last_finished", json!(status.last_finished)),
            ("last_skip", json!(status.last_skip)),
            ("next_due", json!(status.next)),
            ("platform", json!(status.platform)),
            ("running", json!(running)),
            ("state_file", json!(status.state_file)),
            ("term_secs", json!(status.term_secs)),
        ];
        fields.extend(more.map(|(key, value)| (key.to_owned(), value)));
    }
    view
}

/// The `junk` field as the gate allows: the whole view, else the flags.
/// `None` when the config cannot be read.
pub(super) fn field(
    cooldowns: &Cooldowns,
    backend: &dyn Backend,
    whole: bool,
    now: Instant,
) -> Option<Value> {
    cooldowns
        .view
        .render(backend, whole, now, |cleanup, read| match read {
            Some(read) => view(cleanup, read, run::active()),
            None => flags(cleanup),
        })
}

fn not_saved() -> Response {
    error(
        503,
        "not_saved",
        "Junk process clean up's setting could not be saved on the computer",
    )
}

fn other_version() -> Response {
    error(
        409,
        "other_version",
        "Junk process clean up's state was written by another OFA version, or could not be read; turn it on in Settings > Clean up on the computer",
    )
}

impl Cooldowns {
    /// Answers `path`, one of [`ROUTES`], for paired phone `device`.
    #[expect(clippy::too_many_arguments, reason = "one route's whole context")]
    pub(super) fn junk_route(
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
        if let Err(denied) = confirm_gate(setting, gate) {
            return denied;
        }
        match path {
            SETTINGS => self.junk(backend, request, device, now),
            _ => self.junk_run_now(backend, request, device, now),
        }
    }

    /// `POST /api/cleanup/junk`: turns the schedule or Docker stopping off,
    /// changes the interval, or turns the schedule on, with the nonce
    /// confirm the first time `device` does. Only a call that changed
    /// something keeps the slot.
    fn junk(
        &self,
        backend: &dyn Backend,
        request: &Request,
        device: &str,
        now: Instant,
    ) -> Response {
        let Some(asked) = parse_body(request).as_ref().and_then(Asked::parse) else {
            return error(
                400,
                "bad_request",
                "Send {\"every_minutes\"?: minutes, \"docker\"?: false, \"confirm\"?: nonce}",
            );
        };
        if asked.docker == Some(true) {
            return error(
                403,
                "docker_at_computer",
                "Turn on stopping Docker containers in Settings > Clean up on the computer",
            );
        }
        if let Some(minutes) = asked.every_minutes
            && minutes != 0
            && !JUNK_EVERY_MINUTES.contains(&minutes)
        {
            return error(
                400,
                "bad_request",
                &format!(
                    "every_minutes is 0 (off) or {} to {}",
                    JUNK_EVERY_MINUTES.start(),
                    JUNK_EVERY_MINUTES.end()
                ),
            );
        }
        let Some(taken) = self.junk.take(now) else {
            return error(
                429,
                "too_soon",
                "Junk process clean up was changed a moment ago; wait before the next",
            );
        };
        self.apply_junk(&asked, backend, device, now)
            .unwrap_or_else(|response| {
                taken.give_back();
                response
            })
    }

    /// Ok when it changed something, so the call keeps its cooldown slot;
    /// Err for a refusal, or a 200 that changed nothing.
    fn apply_junk(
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
        let scopes_after = after.junk_scopes();
        // The schedule asked on that does not act yet.
        let wanted = asked.every_minutes.is_some_and(|minutes| minutes > 0)
            && !read.state.junk_active(scopes_after).schedule;
        let answer = |this: &Self| {
            let junk = field(this, backend, true, now).unwrap_or_else(|| flags(&after));
            json_response(200, &json!({ "junk": junk }))
        };
        if changes.is_empty() && !wanted {
            return Err(answer(self));
        }
        if wanted && matches!(read.found, Found::OtherVersion | Found::Unreadable) {
            return Err(other_version());
        }
        let known = read
            .state
            .consent
            .processes
            .schedule
            .phones
            .contains_key(device);
        if wanted && !known {
            let confirmed = asked
                .confirm
                .as_deref()
                .is_some_and(|nonce| self.junk_nonces.spend(device, nonce, SCHEDULE, now));
            if !confirmed {
                return Err(self.junk_confirm_needed(device, &after, now));
            }
        }
        // From here the files change: what the view read is stale.
        self.view.clear();
        let files = after.auto_scopes();
        // A turn-off disarms before its key goes, so a failed disarm changes
        // nothing.
        if before.junk_scopes().newly_on(scopes_after).any() {
            let disarmed = backend.cleanup_auto_update(&mut |state: &mut State| {
                state.follow_cleanup(files, scopes_after);
            });
            if let Err(error) = disarmed
                && !error.other_version()
            {
                return Err(not_saved());
            }
        }
        for change in changes {
            if backend.cleanup_junk_write(change).is_err() {
                return Err(not_saved());
            }
        }
        if wanted {
            let at = chrono::Utc::now();
            let granter = Granter::Phone(device.to_owned());
            let armed = backend.cleanup_auto_update(&mut |state: &mut State| {
                state.follow_cleanup(files, scopes_after);
                // Neither refuses the schedule; only Docker is Settings'.
                if known {
                    let _ = state.phone_turn_on_junk(JunkScope::Schedule, device);
                } else {
                    let _ = state.grant_junk(JunkScope::Schedule, &granter, at);
                }
            });
            match armed {
                Ok(()) => {}
                Err(error) if error.other_version() => return Err(other_version()),
                Err(_) => return Err(not_saved()),
            }
        }
        Ok(answer(self))
    }

    /// The `409` that asks the phone to show what is stopped and confirm.
    fn junk_confirm_needed(&self, device: &str, after: &Cleanup, now: Instant) -> Response {
        let Some(nonce) = self.junk_nonces.issue(device, SCHEDULE, now) else {
            return failure_response(Failure::Unavailable);
        };
        json_response(
            409,
            &json!({
                "error": "confirm_needed",
                "confirm_needed": true,
                "nonce": nonce,
                "scopes": ["schedule"],
                "text": confirm_text(after),
                "expires_in": super::cleanup_auto::NONCE_FOR.as_secs(),
            }),
        )
    }

    /// `POST /api/cleanup/junk/run`: looks for junk processes now on this
    /// machine, never stopping containers, recorded with `device`'s id.
    /// Needs the junk schedule on and confirmed.
    fn junk_run_now(
        &self,
        backend: &dyn Backend,
        request: &Request,
        device: &str,
        now: Instant,
    ) -> Response {
        if !request.body.is_empty() && parse_body(request).is_none_or(|body| !empty(&body)) {
            return error(400, "bad_request", "Send {}");
        }
        let Some(taken) = self.junk_run.take(now) else {
            return error(
                429,
                "too_soon",
                "A junk clean up was started a moment ago; wait before the next",
            );
        };
        let response = start(backend, device);
        if response.status != 202 {
            taken.give_back();
        }
        response
    }
}

fn start(backend: &dyn Backend, device: &str) -> Response {
    let (Ok(cleanup), Ok(read)) = (backend.cleanup_auto_config(), backend.cleanup_auto_read())
    else {
        return failure_response(Failure::Unavailable);
    };
    let scopes = cleanup.junk_scopes();
    if !scopes.schedule {
        return reason(
            "schedule_off",
            "Turn the junk schedule on first; a run now runs its clean up",
        );
    }
    if !read.state.junk_active(scopes).schedule {
        return reason(
            "not_confirmed",
            "The junk schedule is on in the config file but not confirmed; confirm in Settings > Clean up or turn it on from this phone",
        );
    }
    match backend.cleanup_junk_run(device) {
        Ok(Ok(())) => json_response(
            202,
            &json!({
                "started": true,
                "second_look_secs": crate::junk::SECOND_LOOK.as_secs(),
            }),
        ),
        Ok(Err(skip)) => {
            let (code, message) = skipped(skip);
            reason(code, message)
        }
        Err(failure) => failure_response(failure),
    }
}
