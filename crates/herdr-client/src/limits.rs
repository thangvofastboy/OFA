//! Bounds the connection worker enforces: queue depths, poll cadence, and the
//! timeouts that turn a stalled peer into a typed error rather than a hang.

use std::time::Duration;

pub(crate) const COMMAND_CAPACITY: usize = 64;
pub(crate) const EVENT_CAPACITY: usize = 8;
pub(crate) const POLL: Duration = Duration::from_millis(10);
/// The longest an idle connection worker sleeps before it looks again. It
/// wakes sooner for its next deadline, a queued command, a stop or inbound
/// bytes; this only bounds a missed wake. Unix only: on Windows the named pipe
/// has no wake to poll beside it, so the worker still polls every `POLL`.
pub(crate) const IDLE_WAIT: Duration = Duration::from_millis(500);
/// How long a link may stay quiet before the worker pings it.
pub(crate) const PING_AFTER: Duration = Duration::from_secs(5);
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
/// How long a quiet SSH link may leave a health ping unanswered.
pub(crate) const PING_TIMEOUT: Duration = Duration::from_secs(25);
/// How long a link asked to prove itself, as after the machine woke, may take.
pub(crate) const LIVENESS_TIMEOUT: Duration = Duration::from_secs(3);
pub(crate) const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
// Completed API round trips over 250 ms are noteworthy; queue wait is excluded.
pub(crate) const SLOW_REQUEST: Duration = Duration::from_millis(250);
pub(crate) const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
