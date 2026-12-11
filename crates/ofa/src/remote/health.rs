//! `GET /api/health`: this computer's CPU, memory and disk for the phone.
//!
//! The status bar samples only while its item is shown, so the phone cannot
//! lean on that. A request instead takes a sample itself, on the request's own
//! thread and never the UI thread, and every request within [`MAX_AGE`] of the
//! last sample gets that one again. One sampler lives as long as the API, so a
//! phone polling every few seconds costs at most one sample per [`MAX_AGE`],
//! however many phones ask.

use crate::system_load::{CPU_WARN, DISK_WARN, LocalSampler, MEMORY_WARN, Sample};
use serde_json::{Value, json};
use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// A sample this young is answered again rather than taken anew.
const MAX_AGE: Duration = Duration::from_secs(2);
/// CPU usage needs two readings this far apart, so the first sample waits.
const PRIME: Duration = Duration::from_millis(250);

type Source = Box<dyn FnMut() -> crate::Result<Sample> + Send>;

struct State {
    last: Option<(Instant, Sample)>,
    source: Source,
}

pub(super) struct Health {
    state: Mutex<State>,
}

impl Health {
    /// This machine, sampled on demand. The sampler is built at the first
    /// request, so a computer nobody asks costs nothing.
    pub(super) fn local() -> Self {
        let mut sampler: Option<LocalSampler> = None;
        Self::new(move || {
            let sampler = match &mut sampler {
                Some(sampler) => sampler,
                None => {
                    let sampler = sampler.insert(LocalSampler::new()?);
                    sampler.sample()?;
                    thread::sleep(PRIME);
                    sampler
                }
            };
            sampler.sample()
        })
    }

    pub(super) fn new(source: impl FnMut() -> crate::Result<Sample> + Send + 'static) -> Self {
        Self {
            state: Mutex::new(State {
                last: None,
                source: Box::new(source),
            }),
        }
    }

    /// The reading as of `now`; `None` when sampling failed. Nothing older
    /// than [`MAX_AGE`] is passed off as current.
    pub(super) fn read(&self, now: Instant) -> Option<Value> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, sample)) = &state.last
            && now.saturating_duration_since(*at) < MAX_AGE
        {
            return Some(body(sample));
        }
        let Ok(sample) = (state.source)() else {
            state.last = None;
            return None;
        };
        state.last = Some((now, sample));
        Some(body(&sample))
    }
}

/// One decimal is all the phone shows.
fn tenth(value: f32) -> f64 {
    (f64::from(value) * 10.).round() / 10.
}

/// Two decimals for load averages.
fn hundredth(value: f32) -> f64 {
    (f64::from(value) * 100.).round() / 100.
}

/// The reading as the phone reads it: percentages 0..=100 (null where the
/// machine gave none), bytes, load averages, uptime, and the thresholds the app
/// colours by. Its size is fixed.
fn body(sample: &Sample) -> Value {
    json!({
        "cpu": sample.cpu.map(tenth),
        "memory": sample.memory.map(|memory| json!({
            "used": memory.used,
            "total": memory.total,
            "percent": tenth(memory.percent()),
        })),
        "disk": sample.disk.map(|disk| json!({
            "available": disk.available,
            "total": disk.total,
            "percent": tenth(disk.used_percent()),
        })),
        "cores": sample.cores,
        "load": sample.load.map(|[one, five, fifteen]| [hundredth(one), hundredth(five), hundredth(fifteen)]),
        "uptime": sample.uptime,
        "warn": { "cpu": CPU_WARN, "memory": MEMORY_WARN, "disk": DISK_WARN },
    })
}
