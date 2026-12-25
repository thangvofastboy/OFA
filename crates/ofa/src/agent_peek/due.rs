//! When a tile on screen is read again. The phone mirrors this in Kotlin.
use herdr_client::protocol::AgentStatus;
use std::time::{Duration, Instant};

/// How often a working or blocked agent is read on the desktop.
pub(super) const BUSY_EVERY: Duration = Duration::from_secs(3);
/// How long after an agent stops its screen is read once more, for what it
/// drew late.
pub(super) const SETTLE: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug)]
struct Last {
    at: Instant,
    seq: u64,
    settle: Option<Instant>,
    status: AgentStatus,
}

/// What one tile last read.
#[cfg_attr(not(test), allow(dead_code))] // T3 keeps one per tile.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Due {
    last: Option<Last>,
}

#[cfg_attr(not(test), allow(dead_code))] // T3 schedules with these.
impl Due {
    /// Whether to read a tile whose agent is in `status` at the daemon's
    /// `state_change_seq`.
    pub(crate) fn is_due(&self, status: AgentStatus, seq: u64, now: Instant) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        if (last.status, last.seq) != (status, seq) {
            return true;
        }
        match status {
            AgentStatus::Working | AgentStatus::Blocked => {
                now.saturating_duration_since(last.at) >= BUSY_EVERY
            }
            AgentStatus::Idle | AgentStatus::Done | AgentStatus::Unknown => {
                last.settle.is_some_and(|settle| now >= settle)
            }
        }
    }

    /// Notes a read that succeeded; a failed one stays due. `now` is when the
    /// read was asked for, not when it answered, or an interval equal to the
    /// caller's tick would skip every other tick.
    pub(crate) fn read(&mut self, status: AgentStatus, seq: u64, now: Instant) {
        let settle = match status {
            AgentStatus::Idle | AgentStatus::Done => match self.last {
                Some(last) if (last.status, last.seq) != (status, seq) => Some(now + SETTLE),
                Some(last) => last.settle.filter(|settle| now < *settle),
                None => None,
            },
            AgentStatus::Working | AgentStatus::Blocked | AgentStatus::Unknown => None,
        };
        self.last = Some(Last {
            at: now,
            seq,
            settle,
            status,
        });
    }
}
