//! A command a paired device confirms on itself, through `/api/control`.
//! Asked without a ticket, the computer resolves the target and answers
//! `confirm_required` with a single-use ticket and the exact text the
//! device's confirm shows. Asked again with it, every gate runs again, the
//! ticket is spent, the target is looked at afresh on the UI thread, and the
//! action runs only if nothing changed.
use super::{Api, error, json_response};
use crate::{
    control::Action,
    remote::{
        confirm_ticket::{LIFETIME_SECONDS, Spent},
        confirmed::{Outcome, Unconfirmable},
        devices::Device,
        http::{Request, Response},
    },
};
use serde_json::json;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The longest text a confirm shows.
const MAX_TEXT: usize = 512;

impl Api {
    /// Whether remote confirms are on: the key, the Settings dialog's kept
    /// confirmation, and a terminal secret. Reads a small file; the HTTP
    /// thread's.
    pub(super) fn remote_confirm_on(&self) -> bool {
        self.settings.allow_remote_confirm
            && self.settings.terminal_secret.is_set()
            && self
                .store
                .dir()
                .is_some_and(crate::remote::remote_confirm_consent::confirmed)
    }

    pub(super) fn remote_confirm(
        &self,
        request: &Request,
        device: &Device,
        action: Action,
        command: &str,
        ticket: Option<&str>,
        now: Instant,
    ) -> Response {
        if !self.remote_confirm_on() {
            self.tickets.clear();
            return confirm_on_computer();
        }
        if !device.approved {
            return error(
                403,
                "needs_approval",
                "Approve this device in Settings on the computer first",
            );
        }
        if self.waiting_for_login() {
            return error(
                503,
                "waiting_for_login",
                "Nothing is confirmed from a device before someone logs in on the computer",
            );
        }
        if let Err(refused) = self.secret_gate(request, now) {
            return refused;
        }
        let kind = action.summary_kind();
        let unix = unix_now();
        let epoch = self.login_epoch();
        let Some(ticket) = ticket else {
            return self.ask(device, action, command, epoch, now, unix);
        };
        let target = match self
            .tickets
            .redeem(&device.id, ticket, command, epoch, now, unix)
        {
            Ok(target) => target,
            Err(spent) => {
                let code = match spent {
                    Spent::OtherCommand => "ticket_mismatch",
                    Spent::Unknown => "ticket_expired",
                };
                crate::remote::notices::record_confirm(&device.name, kind, code, now, unix);
                return not_run(code, &spent.to_string());
            }
        };
        match self.backend.run_confirmed(target, &device.name) {
            Ok(Ok(Outcome::Ran)) => {
                crate::remote::notices::record_confirm(&device.name, kind, "ran", now, unix);
                json_response(202, &json!({ "started": ticket, "ran": true }))
            }
            // Herdr has it but has not answered: say so rather than that it ran.
            Ok(Ok(Outcome::Queued)) => {
                crate::remote::notices::record_confirm(&device.name, kind, "queued", now, unix);
                json_response(
                    202,
                    &json!({ "started": ticket, "ran": false, "queued": true }),
                )
            }
            Ok(Err(refused)) => {
                let (code, answer) = match refused.failed() {
                    // It started: `ran` says whether part of it happened.
                    Some(partly) => (
                        "run_failed",
                        json_response(
                            502,
                            &json!({
                                "error": "run_failed",
                                "message": refused.to_string(),
                                "ran": partly,
                            }),
                        ),
                    ),
                    None => (
                        "target_changed",
                        not_run("target_changed", &refused.to_string()),
                    ),
                };
                crate::remote::notices::record_confirm(&device.name, kind, code, now, unix);
                answer
            }
            Err(failure) => super::failure_response(failure),
        }
    }

    fn ask(
        &self,
        device: &Device,
        action: Action,
        command: &str,
        epoch: u64,
        now: Instant,
        unix: i64,
    ) -> Response {
        let resolved = match self.backend.resolve_confirm(action) {
            Ok(Ok(resolved)) => resolved,
            Ok(Err(Unconfirmable::NotYet)) => return confirm_on_computer(),
            Ok(Err(unconfirmable)) => return error(409, "no_target", &unconfirmable.to_string()),
            Err(failure) => return super::failure_response(failure),
        };
        let host = this_computer();
        let text = bounded(&format!("On {host}: {}", resolved.text));
        let Some(id) = self.tickets.issue(
            &device.id,
            command.to_owned(),
            resolved.target,
            epoch,
            now,
            unix,
        ) else {
            return error(500, "failed", "No confirmation could be made");
        };
        json_response(
            428,
            &json!({
                "error": "confirm_required",
                "message": "Confirm this on your device",
                "expires_in": LIFETIME_SECONDS,
                "host": host,
                "text": text,
                "ticket": id,
            }),
        )
    }

    /// Drops `device`'s open tickets, as when it unpairs.
    pub(super) fn forget_tickets(&self, device: &str) {
        self.tickets.forget(device);
    }
}

fn confirm_on_computer() -> Response {
    error(
        403,
        "confirm_on_computer",
        "Confirm this in the app on the computer",
    )
}

fn not_run(code: &str, message: &str) -> Response {
    json_response(
        409,
        &json!({ "error": code, "message": message, "ran": false }),
    )
}

/// `text` with control and invisible formatting characters replaced, at
/// most [`MAX_TEXT`] characters, ending in `…` when it was cut.
fn bounded(text: &str) -> String {
    crate::remote::display_text::excerpt(text, MAX_TEXT)
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .unwrap_or(0)
}

/// What this computer is called in a confirm. Blocks on a tiny file read.
fn this_computer() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && name.len() <= 64)
        .map_or_else(|| "this computer".to_owned(), |name| bounded(&name))
}
