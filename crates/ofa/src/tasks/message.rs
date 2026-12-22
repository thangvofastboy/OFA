//! The user's message to a running task's agent, from the desktop's detail
//! pane or the phone. It is typed as one line, and only into a pane that
//! still runs the task's own agent: a reused pane never gets user text.
use super::{Env, Error, Result, report};
use crate::ledger::{TaskState, TimelineKind, actor, excerpt};
use crate::orchestrator::target_at;
use crate::teleport::Host;

/// The most characters a message keeps, counted after cleaning.
const MAX_MESSAGE_CHARS: usize = 4096;

/// Types `text`, cleaned to one line, into running task `id`'s pane,
/// whatever its agent is doing. Refused, sending nothing, with
/// `MessageEmpty`, `MessageTooLong`, `NotFound`, `NotOpen` unless the task
/// is running, `NotLaunched` without a pane, `SwitchInProgress` while its
/// profile is being changed, and `NotOwnAgent` when its
/// pane runs another agent or none; a pane that cannot be read gives
/// `Script`. Each `herdr` call gives up after `report::STALL` of silence.
/// Blocks.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone call it")
)]
pub(crate) fn message(env: &Env<'_>, id: i64, text: &str) -> Result<()> {
    let text = clean(text)?;
    let mut store = env.store()?;
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    // A starting agent may not read input yet.
    if task.state != TaskState::Running {
        return Err(Error::NotOpen { id });
    }
    let pane = task.pane.as_deref().ok_or(Error::NotLaunched { id })?;
    if super::switch::Switching::active(env.ledger, id) {
        return Err(Error::SwitchInProgress { id });
    }
    let host = env.host(&target_at(task.host.as_deref(), task.session.as_deref()))?;
    let own = report::own_agent(env, &host, &task, pane).map_err(|source| Error::Script {
        operation: "Reading what the task's pane runs",
        source,
    })?;
    if !own {
        return Err(Error::NotOwnAgent { id });
    }
    let call = Host::herdr_line(&["agent", "prompt", pane, &text]);
    host.capture_within(&call, report::STALL, env.cancelled)
        .map_err(|source| Error::Script {
            operation: "Sending the message",
            source,
        })?;
    super::note(
        &mut store,
        &task,
        task.host.as_deref(),
        TimelineKind::Prompted,
        actor::USER,
        serde_json::json!({ "text": excerpt(&text) }),
    );
    Ok(())
}

/// `text` as one line, so a newline never submits part of it early:
/// newlines, tabs and other unsafe spacing become spaces, other control and
/// direction characters are dropped, and the ends are trimmed.
fn clean(text: &str) -> Result<String> {
    let line: String = text
        .chars()
        .filter_map(|c| match c {
            c if !crate::notifications::unsafe_char(c) => Some(c),
            c if c.is_whitespace() => Some(' '),
            _ => None,
        })
        .collect();
    let line = line.trim();
    if line.is_empty() {
        return Err(Error::MessageEmpty);
    }
    if line.chars().count() > MAX_MESSAGE_CHARS {
        return Err(Error::MessageTooLong {
            max: MAX_MESSAGE_CHARS,
        });
    }
    Ok(line.to_owned())
}
