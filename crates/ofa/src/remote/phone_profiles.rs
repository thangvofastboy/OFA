//! claude-swap's profiles for the phone: the list and the one in use, and
//! which profile each Claude agent of this machine runs under, so the
//! phone's header follows the tab it shows rather than the machine-wide
//! profile. The UI thread hands over only what the snapshot already holds
//! ([`targets`]). Only the focused agent is resolved, on a thread of its
//! own that the overview waits [`BUDGET`] for; answers are reused for
//! [`FRESH_FOR`], and the agents list carries only those already held.
use super::{api::Failure, screen::with_frontmost};
use crate::{
    claude_session::{
        allowed_roots, config_dir, launches,
        locate::{ConfigOrigin, Located},
    },
    pull_request::Origin,
};
use gpui::App;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    panic::AssertUnwindSafe,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    time::{Duration, Instant, UNIX_EPOCH},
};

#[cfg(test)]
mod tests;

/// How long profiles, and the agents' profiles, are reused before they are
/// read again.
const FRESH_FOR: Duration = Duration::from_secs(10);
/// Agents whose held profile the agents list may carry, focused first.
const MAX_AGENTS: usize = 12;
/// How long the overview waits for a resolve; a slower one lands for the
/// next overview.
pub(super) const BUDGET: Duration = Duration::from_millis(2500);

/// A Claude agent of this machine whose profile the phone may show, as the
/// snapshot names it. Built on the UI thread without I/O.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    boot_id: String,
    /// Another Claude agent of the snapshot runs in the same folder, so a
    /// guess by folder may find its transcript.
    cwd_shared: bool,
    pub(super) focused: bool,
    home: PathBuf,
    pane_id: String,
    socket: PathBuf,
}

impl Target {
    fn key(&self) -> (String, String) {
        (self.boot_id.clone(), self.pane_id.clone())
    }

    fn is(&self, boot: &str, pane: &str) -> bool {
        self.boot_id == boot && self.pane_id == pane
    }
}

/// The selected host's Claude agents, focused first, when the host is this
/// machine and connected: another machine's transcripts are not here.
pub(super) fn targets(cx: &App) -> Vec<Target> {
    with_frontmost(cx, |view| {
        if view.pr_origin() != Some(Origin::Local) || !view.live.status.is_connected() {
            return Vec::new();
        }
        let Some(snapshot) = view.live.snapshot.as_deref() else {
            return Vec::new();
        };
        let socket = view
            .endpoints
            .get(view.selected_endpoint)
            .map(|endpoint| endpoint.connection.target.socket_path());
        let (Ok(home), Some(Ok(socket))) = (crate::config::home(), socket) else {
            return Vec::new();
        };
        let mut targets: Vec<Target> = snapshot
            .agents
            .iter()
            .filter(|agent| agent.agent.as_deref() == Some("claude"))
            .map(|agent| Target {
                boot_id: snapshot.boot_id.clone(),
                cwd_shared: crate::sidebar::cwd_shared(snapshot, &agent.pane_id),
                focused: crate::sidebar::is_focused(snapshot, agent),
                home: home.clone(),
                pane_id: agent.pane_id.clone(),
                socket: socket.clone(),
            })
            .collect();
        // Stable: the others keep the snapshot's order.
        targets.sort_by_key(|target| !target.focused);
        targets.truncate(MAX_AGENTS);
        targets
    })
    .unwrap_or_default()
}

/// What was read, and when.
#[derive(Debug, Default)]
pub(super) struct Cache {
    /// Rises on [`Cache::clear`], so a resolve begun before a profile
    /// switch cannot put back what the switch made stale.
    generation: u64,
    /// Panes a resolve runs for; others skip them.
    in_flight: HashSet<(String, String)>,
    list: Option<(Instant, Value)>,
    /// By boot and pane id: Herdr reuses pane ids across boots.
    panes: HashMap<(String, String), (Instant, Option<String>)>,
}

impl Cache {
    /// claude-swap's profiles, read again once [`FRESH_FOR`] passed.
    pub(super) fn list(&mut self, now: Instant) -> Value {
        if let Some((at, value)) = &self.list
            && now.saturating_duration_since(*at) < FRESH_FOR
        {
            return value.clone();
        }
        let value = profiles();
        self.list = Some((now, value.clone()));
        value
    }

    /// The targets `wanted` picks with no answer read within
    /// [`FRESH_FOR`] and no resolve running, now marked running, with the
    /// generation to store their answers under. Panes no target names are
    /// dropped first, so the map stays bounded.
    pub(super) fn stale(
        &mut self,
        targets: &[Target],
        now: Instant,
        wanted: impl Fn(&Target) -> bool,
    ) -> (u64, Vec<Target>) {
        self.panes
            .retain(|(boot, pane), _| targets.iter().any(|target| target.is(boot, pane)));
        let stale: Vec<Target> = targets
            .iter()
            .filter(|target| wanted(target) && !self.in_flight.contains(&target.key()))
            .filter(|target| {
                self.panes
                    .get(&target.key())
                    .is_none_or(|(at, _)| now.saturating_duration_since(*at) >= FRESH_FOR)
            })
            .cloned()
            .collect();
        self.in_flight.extend(stale.iter().map(Target::key));
        (self.generation, stale)
    }

    /// Keeps answers read at `now` under `generation`; those of an older
    /// one are dropped. A failed read keeps the held profile and only
    /// restarts its time, so a Herdr hiccup does not blank it.
    pub(super) fn store(
        &mut self,
        generation: u64,
        answers: Vec<(Target, Result<Option<String>, Failure>)>,
        now: Instant,
    ) {
        if generation != self.generation {
            return;
        }
        for (target, answer) in answers {
            let key = target.key();
            self.in_flight.remove(&key);
            let profile = match answer {
                Ok(profile) => profile,
                Err(_) => self.panes.remove(&key).and_then(|(_, held)| held),
            };
            self.panes.insert(key, (now, profile));
        }
    }

    /// Each of `targets`' profile as held, in their order.
    pub(super) fn known(&self, targets: &[Target]) -> Vec<Option<String>> {
        targets
            .iter()
            .map(|target| self.panes.get(&target.key()).and_then(|(_, p)| p.clone()))
            .collect()
    }

    /// The focused agent's profile as held, or null when none is focused or
    /// its profile is unknown.
    pub(super) fn focused(&self, targets: &[Target]) -> Value {
        let focused = targets.iter().position(|target| target.focused);
        focused
            .and_then(|index| self.known(targets).swap_remove(index))
            .map_or(Value::Null, Value::from)
    }

    /// Forgets everything, so the next read shows a profile switch.
    pub(super) fn clear(&mut self) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            ..Self::default()
        };
    }
}

pub(super) fn lock(cache: &Mutex<Cache>) -> MutexGuard<'_, Cache> {
    cache.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Resolves the stale targets `wanted` picks by `resolve` on a thread of
/// its own, without holding `cache` meanwhile, and waits up to `budget`
/// for it: each asks Herdr, which may take its timeout, and no phone's
/// call may wait on that. A resolve already running for a pane is not
/// started again.
pub(super) fn refresh(
    cache: &Arc<Mutex<Cache>>,
    targets: &[Target],
    wanted: impl Fn(&Target) -> bool,
    resolve: fn(&Target) -> Result<Option<String>, Failure>,
    budget: Duration,
) {
    let (generation, stale) = lock(cache).stale(targets, Instant::now(), wanted);
    if stale.is_empty() {
        return;
    }
    let (done, finished) = mpsc::sync_channel(1);
    let shared = Arc::clone(cache);
    let asked = stale.clone();
    let spawned = std::thread::Builder::new()
        .name("ofa-phone-profile".to_owned())
        .spawn(move || {
            let answers = asked
                .into_iter()
                .map(|target| {
                    // A panic must still reach `store`, or the pane stays in
                    // flight and is never read again.
                    let answer = std::panic::catch_unwind(AssertUnwindSafe(|| resolve(&target)))
                        .unwrap_or(Err(Failure::Unavailable));
                    (target, answer)
                })
                .collect();
            lock(&shared).store(generation, answers, Instant::now());
            let _ = done.send(());
        });
    if spawned.is_err() {
        // Nothing runs for them: stored as failed, so they leave the
        // in-flight set and are tried again once FRESH_FOR passed.
        let answers = stale
            .into_iter()
            .map(|target| (target, Err(Failure::Unavailable)))
            .collect();
        lock(cache).store(generation, answers, Instant::now());
        return;
    }
    let _ = finished.recv_timeout(budget);
}

/// Puts each target's known profile on its entry of the phone's agents
/// list, as `profile`; only the selected host's entries can be targets.
pub(super) fn mark_agents(agents: &mut Value, targets: &[Target], profiles: &[Option<String>]) {
    let selected = agents["selected_host_id"].clone();
    let Some(list) = agents["agents"].as_array_mut() else {
        return;
    };
    for entry in list {
        if entry["host_id"] != selected {
            continue;
        }
        let found = targets
            .iter()
            .zip(profiles)
            .find(|(target, _)| entry["pane_id"].as_str() == Some(target.pane_id.as_str()));
        if let Some((_, Some(profile))) = found {
            entry["profile"] = profile.as_str().into();
        }
    }
}

/// The claude-swap profile `target`'s session runs under, `None` when that
/// cannot be told, or Herdr's failure to answer. Blocking: Herdr's API and
/// the session's files.
pub(super) fn resolve(target: &Target) -> Result<Option<String>, Failure> {
    let info = super::pane_get(&target.socket, &target.pane_id)?;
    let roots = allowed_roots(crate::cost::claude_roots(), &target.home);
    let Some((located, _)) = crate::sidebar::resolve(&info, None, None, &roots, target.cwd_shared)
    else {
        return Ok(None);
    };
    // Herdr reuses pane ids: a launch record counts only for the same terminal.
    let launch = info["terminal_id"].as_str().and_then(|terminal| {
        launches::config_dir(&target.socket, &target.pane_id, terminal, &target.boot_id)
    });
    let located = config_dir::settle(&roots, located, launch.as_deref(), || {
        super::pane_process_config(&target.socket, &target.pane_id)
    });
    Ok(profile_of(&located, || {
        crate::claude_swap::current(&target.home)
    }))
}

/// The profile of a settled session: its own, or claude-swap's default
/// pointer (`current`) for Claude Code's default folder. `None` while the
/// folder is still ambiguous or is one claude-swap does not manage.
pub(super) fn profile_of(
    located: &Located,
    current: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if located.ambiguous {
        return None;
    }
    match &located.config.origin {
        ConfigOrigin::Profile(name) => Some(name.clone()),
        ConfigOrigin::Default => current(),
        ConfigOrigin::Dir => None,
    }
}

/// claude-swap's profiles and the one in use, or null without claude-swap.
/// Names, quota and remarks only; a profile's credentials are never read.
fn profiles() -> Value {
    let Ok(home) = crate::config::home() else {
        return Value::Null;
    };
    let profiles = crate::claude_swap::profiles(&home);
    if profiles.is_empty() {
        return Value::Null;
    }
    let list: Vec<Value> = profiles
        .iter()
        .map(|profile| {
            let limits: Vec<Value> = profile
                .limits
                .iter()
                .map(|(label, used)| json!({ "label": label, "used": used }))
                .collect();
            let updated_epoch = profile
                .updated
                .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            json!({
                "name": profile.name,
                "email": profile.email,
                "disabled": profile.disabled,
                "five_hour": profile.five_hour,
                "seven_day": profile.seven_day,
                "limits": limits,
                "updated_epoch": updated_epoch,
                "note": profile.note,
            })
        })
        .collect();
    let best = crate::claude_swap::least_used(&profiles, &[]).map(|p| p.name.as_str());
    json!({ "current": crate::claude_swap::current(&home), "best": best, "list": list })
}
