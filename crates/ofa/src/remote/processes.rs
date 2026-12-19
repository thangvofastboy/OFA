//! `GET /api/processes`: top processes on this computer by CPU and memory,
//! for the phone's system monitor.
//!
//! Runs exclusively on the calling HTTP thread (never the UI thread), caches
//! samples for [`MAX_AGE`], and returns only sanitized process names, PIDs,
//! CPU shares, and memory bytes — never command lines, arguments, or env vars.

use crate::Error;
use serde_json::{Value, json};
use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// A sample this young is returned from cache rather than resampled.
const MAX_AGE: Duration = Duration::from_secs(3);
/// CPU usage compares two refreshes separated by at least this interval.
const PRIME: Duration = Duration::from_millis(250);
const TOP_LIMIT: usize = 20;
const MAX_NAME: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProcessInfo {
    pub(crate) pid: u32,
    pub(crate) name: String,
    pub(crate) cpu: f32,
    pub(crate) memory: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) processes: Vec<ProcessInfo>,
    pub(crate) total: usize,
    pub(crate) memory_total: u64,
}

type Source = Box<dyn FnMut() -> crate::Result<Snapshot> + Send>;

struct State {
    last: Option<(Instant, Snapshot)>,
    source: Source,
}

pub(super) struct Processes {
    state: Mutex<State>,
}

impl Processes {
    /// Samples this machine on demand using a lazily initialized `sysinfo::System`.
    pub(super) fn local() -> Self {
        let mut system: Option<System> = None;
        Self::new(move || {
            let sys = match &mut system {
                Some(sys) => sys,
                None => {
                    let mut created = System::new().map_err(Error::SystemInfo)?;
                    refresh(&mut created);
                    thread::sleep(PRIME);
                    system.insert(created)
                }
            };
            refresh(sys);
            Ok(collect(sys))
        })
    }

    pub(super) fn new(source: impl FnMut() -> crate::Result<Snapshot> + Send + 'static) -> Self {
        Self {
            state: Mutex::new(State {
                last: None,
                source: Box::new(source),
            }),
        }
    }

    /// The top processes snapshot as of `now`, or `None` when sampling failed.
    pub(super) fn read(&self, now: Instant) -> Option<Value> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, snapshot)) = &state.last
            && now.saturating_duration_since(*at) < MAX_AGE
        {
            return Some(body(snapshot));
        }
        let Ok(snapshot) = (state.source)() else {
            state.last = None;
            return None;
        };
        let rendered = body(&snapshot);
        state.last = Some((now, snapshot));
        Some(rendered)
    }
}

fn refresh(system: &mut System) {
    system.refresh_memory();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
}

fn collect(system: &System) -> Snapshot {
    let processes: Vec<ProcessInfo> = system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .map(|process| ProcessInfo {
            pid: process.pid().as_u32(),
            name: process.name().to_string_lossy().into_owned(),
            cpu: process.cpu_usage().max(0.),
            memory: process.memory(),
        })
        .collect();
    let total = processes.len();
    Snapshot {
        processes,
        total,
        memory_total: system.total_memory(),
    }
}

fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect();
    if cleaned.is_empty() {
        "unknown".to_owned()
    } else {
        cleaned
    }
}

fn tenth(value: f32) -> f64 {
    let clamped = if value.is_finite() { value.max(0.) } else { 0. };
    (f64::from(clamped) * 10.).round() / 10.
}

fn body(snapshot: &Snapshot) -> Value {
    let mut ranked: Vec<&ProcessInfo> = snapshot.processes.iter().collect();
    ranked.sort_by(|a, b| {
        let ac = if a.cpu.is_finite() { a.cpu } else { 0. };
        let bc = if b.cpu.is_finite() { b.cpu } else { 0. };
        bc.total_cmp(&ac)
            .then_with(|| b.memory.cmp(&a.memory))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    let list: Vec<Value> = ranked
        .into_iter()
        .take(TOP_LIMIT)
        .map(|process| {
            json!({
                "pid": process.pid,
                "name": sanitize_name(&process.name),
                "cpu": tenth(process.cpu),
                "memory": process.memory,
            })
        })
        .collect();
    json!({
        "total": snapshot.total,
        "memory_total": snapshot.memory_total,
        "processes": list,
    })
}
