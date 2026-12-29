//! Tickets for actions a paired device confirms on itself. Asking for one
//! names the action and its resolved target; the ticket binds the device,
//! the parsed command and that target, lives at most [`LIFETIME_SECONDS`] by both
//! the monotonic clock and the wall clock (a suspend does not stretch it),
//! and is spent by its first redeem, whatever happens next.
use super::confirmed::Confirmed;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// How long a ticket may wait for its redeem, in seconds.
pub(crate) const LIFETIME_SECONDS: u16 = 60;
/// The same, on the monotonic clock.
const LIFETIME: Duration = Duration::from_secs(60);
/// The most open tickets one device may hold.
pub(crate) const MAX_PER_DEVICE: usize = 4;

struct Ticket {
    command: String,
    device: String,
    id: String,
    issued: Instant,
    issued_unix: i64,
    login_epoch: u64,
    target: Confirmed,
}

/// Why a redeem ran nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Spent {
    // keep-sorted start
    #[error("This confirmation is for another command; ask again")]
    OtherCommand,
    #[error("This confirmation expired or was already used; ask again")]
    Unknown,
    // keep-sorted end
}

#[derive(Default)]
pub(crate) struct Tickets(Mutex<Vec<Ticket>>);

impl std::fmt::Debug for Tickets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let open = self.0.lock().map_or(0, |tickets| tickets.len());
        f.debug_struct("Tickets").field("open", &open).finish()
    }
}

fn fresh(ticket: &Ticket, now: Instant, unix: i64) -> bool {
    let wall = unix.saturating_sub(ticket.issued_unix);
    now.saturating_duration_since(ticket.issued) < LIFETIME
        && (0..i64::from(LIFETIME_SECONDS)).contains(&wall)
}

impl Tickets {
    /// A new ticket for `device` to run `command` on `target`; a device's
    /// oldest open ticket gives way past [`MAX_PER_DEVICE`]. None when no
    /// random id could be made.
    pub(crate) fn issue(
        &self,
        device: &str,
        command: String,
        target: Confirmed,
        login_epoch: u64,
        now: Instant,
        unix: i64,
    ) -> Option<String> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        let id: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut tickets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tickets.retain(|ticket| fresh(ticket, now, unix));
        let held: Vec<usize> = (0..tickets.len())
            .filter(|&at| tickets[at].device == device)
            .collect();
        if held.len() >= MAX_PER_DEVICE {
            tickets.remove(held[0]);
        }
        tickets.push(Ticket {
            command,
            device: device.to_owned(),
            id: id.clone(),
            issued: now,
            issued_unix: unix,
            login_epoch,
            target,
        });
        Some(id)
    }

    /// Spends `device`'s ticket `id`: its target, when the ticket is fresh,
    /// from the same `login_epoch`, and for `command`. A ticket found is gone
    /// afterwards either way.
    pub(crate) fn redeem(
        &self,
        device: &str,
        id: &str,
        command: &str,
        login_epoch: u64,
        now: Instant,
        unix: i64,
    ) -> Result<Confirmed, Spent> {
        let mut tickets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = tickets
            .iter()
            .position(|ticket| ticket.device == device && ticket.id == id)
            .ok_or(Spent::Unknown)?;
        let ticket = tickets.remove(at);
        if !fresh(&ticket, now, unix) || ticket.login_epoch != login_epoch {
            return Err(Spent::Unknown);
        }
        if ticket.command != command {
            return Err(Spent::OtherCommand);
        }
        Ok(ticket.target)
    }

    /// Drops every open ticket, as when remote confirm is turned off.
    pub(crate) fn clear(&self) {
        let mut tickets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tickets.clear();
    }

    /// Drops every ticket of `device`, as when it unpairs.
    pub(crate) fn forget(&self, device: &str) {
        let mut tickets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tickets.retain(|ticket| ticket.device != device);
    }

    #[cfg(test)]
    pub(crate) fn open(&self, device: &str) -> usize {
        let tickets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tickets
            .iter()
            .filter(|ticket| ticket.device == device)
            .count()
    }
}
