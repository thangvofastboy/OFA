//! Standing permission for one agent to message another without asking each
//! time. It lasts an hour, only for the two panes of one daemon boot it was
//! given for, holds in memory only, and falls back to the question when the
//! sender sends too fast.
use crate::agent_message::AgentMessage;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// How long an allowance lasts.
pub(crate) const LASTS: Duration = Duration::from_secs(60 * 60);
const BURST_WINDOW: Duration = Duration::from_secs(60);
const BURST: usize = 6;
/// Allowances held at once; the oldest go first.
const MAX_GRANTS: usize = 16;

#[derive(Debug)]
struct Grant {
    boot: String,
    from: String,
    to: String,
    until: Instant,
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    sent: Burst,
}

/// How many messages went to one agent lately: at most [`BURST`] within
/// [`BURST_WINDOW`]. Task notices typed into a supervisor's pane count
/// against the same pace as messages between agents.
#[derive(Debug, Default)]
pub(crate) struct Burst {
    sent: VecDeque<Instant>,
}

impl Burst {
    /// Whether one more may go at `now`; counts it when it may.
    pub(crate) fn take(&mut self, now: Instant) -> bool {
        while self
            .sent
            .front()
            .is_some_and(|at| now.duration_since(*at) > BURST_WINDOW)
        {
            self.sent.pop_front();
        }
        if self.sent.len() >= BURST {
            return false;
        }
        self.sent.push_back(now);
        true
    }
}

/// The allowances in force, a global of the app.
#[derive(Debug, Default)]
pub(crate) struct Allowances {
    grants: Vec<Grant>,
}

impl gpui::Global for Allowances {}

impl Allowances {
    /// Allows `message`'s sender to message its target until `now` plus an
    /// hour. A message from no known agent cannot be allowed.
    pub(crate) fn grant(&mut self, message: &AgentMessage, now: Instant) {
        let Some(from) = message.sender_pane() else {
            return;
        };
        self.grants.retain(|grant| grant.until > now);
        self.grants.retain(|grant| {
            !(grant.boot == message.boot() && grant.from == from && grant.to == message.pane())
        });
        if self.grants.len() >= MAX_GRANTS {
            self.grants.remove(0);
        }
        self.grants.push(Grant {
            boot: message.boot().to_owned(),
            from: from.to_owned(),
            to: message.pane().to_owned(),
            until: now + LASTS,
            sent: Burst::default(),
        });
    }

    /// Whether `message` may go unasked now; counts it against the sender's
    /// burst allowance when it may.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn permits(&mut self, message: &AgentMessage, now: Instant) -> bool {
        self.grants.retain(|grant| grant.until > now);
        let Some(from) = message.sender_pane() else {
            return false;
        };
        let Some(grant) = self.grants.iter_mut().find(|grant| {
            grant.boot == message.boot() && grant.from == from && grant.to == message.pane()
        }) else {
            return false;
        };
        grant.sent.take(now)
    }

    /// Ends every allowance; how many there were.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn revoke_all(&mut self, now: Instant) -> usize {
        self.grants.retain(|grant| grant.until > now);
        std::mem::take(&mut self.grants).len()
    }
}
