//! Which profiles were given to an agent lately in this process, so agents
//! dispatched together spread over the accounts instead of all taking the one
//! with the most quota left. Memory only: it is a hint for picking, not a
//! record, and a restart forgets it.
use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// How long a profile counts as busy after it was given to an agent.
const WINDOW: Duration = Duration::from_secs(30 * 60);

static ASSIGNED: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// Notes that `profile` was just given to an agent.
pub(crate) fn assigned(profile: &str) {
    let mut list = ASSIGNED.lock().unwrap_or_else(PoisonError::into_inner);
    list.retain(|(_, at)| at.elapsed() < WINDOW);
    list.push((profile.to_owned(), Instant::now()));
}

/// Takes back the newest hold on `profile`, when the agent it was picked
/// for did not start. Older holds, from agents that did, stay.
pub(crate) fn released(profile: &str) {
    let mut list = ASSIGNED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(newest) = list.iter().rposition(|(name, _)| name == profile) {
        list.remove(newest);
    }
}

/// The profiles given to an agent within the window, each once.
pub(crate) fn busy() -> Vec<String> {
    let list = ASSIGNED.lock().unwrap_or_else(PoisonError::into_inner);
    let mut names: Vec<String> = list
        .iter()
        .filter(|(_, at)| at.elapsed() < WINDOW)
        .map(|(name, _)| name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}
