//! `POST /api/claude/sub_agents`: the sub-agents of the Claude Code agents
//! the phone lists, for the rows under them. Runs on the HTTP worker thread.
//!
//! One request covers every listed pane, so a wrong secret costs one
//! lock-out strike per poll. A pane is re-read only when its session's
//! files changed or its last read is a minute old ([`activity::unchanged`]).

use super::{Answer, Op};
use crate::{
    claude_session::{
        Root,
        activity::{self, Job, Stamp},
        allowed_roots,
    },
    remote::{api::Failure, pane_attach::pane_get},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};

/// Panes one request may ask for.
pub(in crate::remote) const MAX_PANES: usize = 16;
/// Panes whose last read is kept.
pub(in crate::remote) const MAX_HELD: usize = 16;

/// Process-wide: two phones polling different panes only evict each other's
/// entries, which costs a re-read, never a wrong answer.
static HELD: Mutex<Held> = Mutex::new(Held(Vec::new()));

/// One pane's last read.
#[derive(Debug)]
struct Entry {
    jobs: Vec<Job>,
    pane_id: String,
    parsed_at: Instant,
    stamp: Stamp,
    terminal_id: String,
    transcript: PathBuf,
}

/// The last reads of at most [`MAX_HELD`] panes, unfiltered, so an ended
/// job held here still ages out of the answer.
#[derive(Debug, Default)]
pub(in crate::remote) struct Held(Vec<Entry>);

impl Held {
    /// The jobs read for `pane_id` while it is the same terminal, the same
    /// transcript with the same stamp, and the read is younger than a minute.
    pub(in crate::remote) fn lookup(
        &self,
        pane_id: &str,
        terminal_id: &str,
        transcript: &Path,
        stamp: Stamp,
        now: Instant,
    ) -> Option<Vec<Job>> {
        let entry = self.0.iter().find(|entry| entry.pane_id == pane_id)?;
        let held = Some((entry.transcript.as_path(), entry.stamp, entry.parsed_at));
        (entry.terminal_id == terminal_id && activity::unchanged(held, transcript, stamp, now))
            .then(|| entry.jobs.clone())
    }

    /// Keeps a read, replacing the pane's last one, else evicting the oldest
    /// when full.
    pub(in crate::remote) fn store(
        &mut self,
        pane_id: &str,
        terminal_id: &str,
        transcript: &Path,
        stamp: Stamp,
        parsed_at: Instant,
        jobs: Vec<Job>,
    ) {
        self.0.retain(|entry| entry.pane_id != pane_id);
        if self.0.len() >= MAX_HELD
            && let Some(oldest) = (0..self.0.len()).min_by_key(|&at| self.0[at].parsed_at)
        {
            self.0.swap_remove(oldest);
        }
        self.0.push(Entry {
            jobs,
            pane_id: pane_id.to_owned(),
            parsed_at,
            stamp,
            terminal_id: terminal_id.to_owned(),
            transcript: transcript.to_owned(),
        });
    }

    #[cfg(test)]
    pub(in crate::remote) fn len(&self) -> usize {
        self.0.len()
    }
}

/// The panes of a request body: short non-empty ids, each once, at most
/// [`MAX_PANES`]. `None` when `panes` is not a list.
pub(in crate::remote) fn panes(body: &Value) -> Option<Vec<String>> {
    let mut kept: Vec<String> = Vec::new();
    for id in body.get("panes")?.as_array()? {
        let Some(id) = crate::remote::api::bounded_id(id) else {
            continue;
        };
        if !kept.contains(&id) {
            kept.push(id);
        }
        if kept.len() == MAX_PANES {
            break;
        }
    }
    Some(kept)
}

/// Answers the request for `panes`. Needs a frontmost window with a socket
/// for the selected host, as `/api/claude/activity` does.
pub(super) fn read(
    panes: Vec<String>,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let Answer::Attachable(Some(focus)) = ui_call(Op::Attachable)? else {
        return Err(Failure::Refused(
            "Only Claude sessions on this computer can be inspected".to_owned(),
        ));
    };
    let home = crate::config::home().map_err(|_| Failure::Unavailable)?;
    let roots = allowed_roots(crate::cost::claude_roots(), &home);
    let infos: Vec<(String, Option<Value>)> = panes
        .into_iter()
        .map(|pane_id| {
            let info = pane_get(&focus.socket, &pane_id).ok();
            (pane_id, info)
        })
        .collect();
    Ok(answer(
        &infos,
        &roots,
        &HELD,
        Instant::now(),
        chrono::Utc::now().timestamp(),
    ))
}

/// `{"agents": [{"pane_id", "sub_agents"}]}` for each pane, in the order
/// asked, from its `pane.get` object (`None` when Herdr did not answer).
/// Lists only what [`activity::listed`] keeps at `unix`, as the desktop.
pub(in crate::remote) fn answer(
    infos: &[(String, Option<Value>)],
    roots: &[Root],
    held: &Mutex<Held>,
    now: Instant,
    unix: i64,
) -> Value {
    let agents: Vec<Value> = infos
        .iter()
        .map(|(pane_id, info)| {
            let jobs = info.as_ref().map_or_else(Vec::new, |info| {
                // A folder guess is refused when another asked pane works there.
                let shared = infos.iter().any(|(other, other_info)| {
                    other != pane_id
                        && other_info
                            .as_ref()
                            .is_some_and(|other| other["cwd"] == info["cwd"])
                });
                pane_jobs(pane_id, info, roots, shared, held, now)
            });
            let listed: Vec<Job> = jobs
                .into_iter()
                .filter(|job| activity::listed(job, unix))
                .collect();
            json!({ "pane_id": pane_id, "sub_agents": listed })
        })
        .collect();
    json!({ "agents": agents })
}

/// One pane's sub-agents, unfiltered; none for a pane that is not Claude
/// Code's or whose session cannot be found or read.
fn pane_jobs(
    pane_id: &str,
    info: &Value,
    roots: &[Root],
    shared: bool,
    held: &Mutex<Held>,
    now: Instant,
) -> Vec<Job> {
    if info["agent"].as_str() != Some("claude") {
        return Vec::new();
    }
    let Some((located, _)) = crate::sidebar::resolve(info, None, None, roots, shared) else {
        return Vec::new();
    };
    // Without a terminal id a reused pane id cannot be told apart: no cache.
    let keyed = info["terminal_id"]
        .as_str()
        .zip(activity::stamp(&located.transcript));
    if let Some((terminal_id, stamp)) = keyed
        && let Some(jobs) = held
            .lock()
            .ok()
            .and_then(|held| held.lookup(pane_id, terminal_id, &located.transcript, stamp, now))
    {
        return jobs;
    }
    let Ok(jobs) = activity::read_sub_agents(&located) else {
        return Vec::new();
    };
    if let Some((terminal_id, stamp)) = keyed
        && let Ok(mut held) = held.lock()
    {
        held.store(
            pane_id,
            terminal_id,
            &located.transcript,
            stamp,
            now,
            jobs.clone(),
        );
    }
    jobs
}
