//! Activity of running containers across scans, for (b) "idle". Each scan
//! reads a container's CPU and network counters and keeps, per container,
//! when it last went quiet. Time is awake time (`CLOCK_MONOTONIC`, which
//! stops during suspend), so a night asleep never counts as idle.
//!
//! The samples live in one small file in OFA's state directory: the scan's
//! only write. A file that does not read starts fresh, which only delays an
//! offer.
use super::running::full_id;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};

/// The most containers kept.
pub(crate) const MAX_ENTRIES: usize = 512;
/// The largest file read.
pub(crate) const MAX_FILE: u64 = 256 * 1024;
/// The largest `/proc` or cgroup file read.
const MAX_READ: u64 = 64 * 1024;
/// Quiet means under 0.5 % of one core: 5 ms of CPU per awake second.
const CPU_USEC_PER_SECOND: u128 = 5_000;
/// Quiet means under 64 KiB of network traffic per awake hour.
const NET_BYTES_PER_HOUR: u128 = 64 * 1024;
const VERSION: u32 = 1;

/// A container's cumulative counters.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Counters {
    /// `usage_usec` of its cgroup's `cpu.stat`.
    pub(crate) cpu_usec: u64,
    /// Received plus sent bytes on every interface but `lo`.
    pub(crate) net_bytes: u64,
}

/// Counters at one moment.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Sample {
    /// Awake time since boot, in milliseconds.
    pub(crate) awake_ms: u64,
    pub(crate) counters: Counters,
    /// For display only.
    pub(crate) wall: DateTime<Utc>,
}

/// One container: its id and start time are the key, so a restart or a
/// recreate starts again.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Entry {
    pub(crate) id: String,
    pub(crate) last: Sample,
    /// The sample after which it has stayed quiet.
    pub(crate) quiet_since: Sample,
    pub(crate) started_at: DateTime<Utc>,
}

/// Every container's samples, as the file holds them.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Samples {
    pub(crate) version: u32,
    pub(crate) entries: Vec<Entry>,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            version: VERSION,
            entries: Vec::new(),
        }
    }
}

impl Samples {
    /// Adds `sample` of container `id`. A new start time, an awake time that
    /// went back (a reboot), or a counter that went back starts the key
    /// again; activity above either limit since the last sample makes this
    /// sample the start of the quiet time.
    pub(crate) fn update(&mut self, id: &str, started_at: DateTime<Utc>, sample: Sample) {
        let fresh = Entry {
            id: id.to_owned(),
            last: sample,
            quiet_since: sample,
            started_at,
        };
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            self.entries.push(fresh);
            return;
        };
        let last = entry.last;
        let backwards = sample.awake_ms < last.awake_ms
            || sample.counters.cpu_usec < last.counters.cpu_usec
            || sample.counters.net_bytes < last.counters.net_bytes;
        if entry.started_at != started_at || backwards {
            *entry = fresh;
            return;
        }
        if busy(&last, &sample) {
            entry.quiet_since = sample;
        }
        entry.last = sample;
    }

    /// (b) for one container: at least two samples, quiet between them for
    /// `hours` of awake time. A limit of 0 never holds.
    pub(crate) fn idle(&self, id: &str, started_at: DateTime<Utc>, hours: u64) -> bool {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.id == id && entry.started_at == started_at)
        else {
            return false;
        };
        let quiet_ms = entry
            .last
            .awake_ms
            .saturating_sub(entry.quiet_since.awake_ms);
        hours > 0 && u128::from(quiet_ms) >= u128::from(hours) * 3_600_000
    }

    /// Keeps only the containers in `running`, at most [`MAX_ENTRIES`].
    pub(crate) fn retain(&mut self, running: &HashSet<&str>) {
        self.entries
            .retain(|entry| running.contains(entry.id.as_str()));
        self.entries.truncate(MAX_ENTRIES);
    }
}

/// The least awake time between the scan's sample and the stop's for the
/// rate between them to mean anything.
const MIN_RECHECK_MS: u64 = 60_000;

/// Whether `to`, read just before a stop, is at least a minute of awake
/// time after `from`, no counter went back, and the rate between them is
/// under both limits.
pub(crate) fn still_quiet(from: &Sample, to: &Sample) -> bool {
    !too_soon(from, to)
        && to.counters.cpu_usec >= from.counters.cpu_usec
        && to.counters.net_bytes >= from.counters.net_bytes
        && !busy(from, to)
}

/// Whether `to` came less than a minute of awake time after `from`, too
/// soon for the rate between them to mean anything.
pub(crate) fn too_soon(from: &Sample, to: &Sample) -> bool {
    to.awake_ms < from.awake_ms.saturating_add(MIN_RECHECK_MS)
}

/// Whether the rate between two samples is above either limit.
fn busy(from: &Sample, to: &Sample) -> bool {
    let ms = u128::from(to.awake_ms - from.awake_ms);
    let cpu = u128::from(to.counters.cpu_usec - from.counters.cpu_usec);
    let net = u128::from(to.counters.net_bytes - from.counters.net_bytes);
    // cpu / (ms / 1000) > limit, and net / (ms / 3_600_000) > limit.
    cpu * 1000 > CPU_USEC_PER_SECOND * ms || net * 3_600_000 > NET_BYTES_PER_HOUR * ms
}

/// Whether a container's network can be measured from its own namespace;
/// one on the host's or another container's network cannot.
pub(crate) fn measurable(network_mode: &str) -> bool {
    network_mode != "host" && !network_mode.starts_with("container:")
}

/// The counters of container `id` whose main process is `pid`, under the
/// `/proc` root `proc` and the cgroup v2 root `cgroup`. `None` when the PID's
/// cgroup is not the container's (a reused PID, cgroup v1, another PID
/// namespace) or a counter does not read.
pub(crate) fn counters(proc: &Path, cgroup: &Path, id: &str, pid: u32) -> Option<Counters> {
    counters_with(proc, cgroup, id, pid, || {})
}

/// [`counters`], running `between` after the counters are read and before
/// the cgroup is read again.
pub(crate) fn counters_with(
    proc: &Path,
    cgroup: &Path,
    id: &str,
    pid: u32,
    between: impl FnOnce(),
) -> Option<Counters> {
    let process = proc.join(pid.to_string());
    let before = read(&process.join("cgroup"))?;
    let path = cgroup_path(&before, id)?;
    let cpu_usec = cpu_usage(&read(&cgroup.join(path).join("cpu.stat"))?)?;
    let net_bytes = net_bytes(&read(&process.join("net/dev"))?)?;
    between();
    // The PID may have been reused while the counters were read.
    (read(&process.join("cgroup"))? == before).then_some(Counters {
        cpu_usec,
        net_bytes,
    })
}

fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_READ)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// The relative cgroup v2 path in `/proc/<pid>/cgroup`, which must be the
/// only line and hold the container's full id.
fn cgroup_path(text: &str, id: &str) -> Option<PathBuf> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let path = Path::new(lines.next()?.strip_prefix("0::")?);
    if lines.next().is_some() || !full_id(id) || !path.to_string_lossy().contains(id) {
        return None;
    }
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(part) => relative.push(part),
            _ => return None,
        }
    }
    path.is_absolute().then_some(relative)
}

fn cpu_usage(text: &str) -> Option<u64> {
    text.lines()
        .find_map(|line| line.strip_prefix("usage_usec "))?
        .trim()
        .parse()
        .ok()
}

/// Received plus sent bytes from `/proc/<pid>/net/dev`, without `lo`.
fn net_bytes(text: &str) -> Option<u64> {
    let mut total: u64 = 0;
    let mut interfaces = 0;
    for line in text.lines().skip(2) {
        let (name, numbers) = line.split_once(':')?;
        let numbers: Vec<u64> = numbers
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let [rx, _, _, _, _, _, _, _, tx, ..] = numbers[..] else {
            return None;
        };
        interfaces += 1;
        if name.trim() != "lo" {
            total = total.checked_add(rx)?.checked_add(tx)?;
        }
    }
    (interfaces > 0).then_some(total)
}

/// Awake time since boot: `CLOCK_MONOTONIC`, which stops during suspend.
#[cfg(target_os = "linux")]
pub(crate) fn awake() -> Option<Duration> {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    Some(Duration::new(
        now.tv_sec.try_into().ok()?,
        now.tv_nsec.try_into().ok()?,
    ))
}

/// Only Linux samples containers.
#[cfg(not(target_os = "linux"))]
pub(crate) fn awake() -> Option<Duration> {
    None
}

/// The samples at `path`; empty when there is no file, or it is too large,
/// does not read, or has another version.
pub(crate) fn load(path: &Path) -> Samples {
    let Ok(Some(bytes)) = crate::state_file::read(path, MAX_FILE) else {
        return Samples::default();
    };
    match serde_json::from_slice::<Samples>(&bytes) {
        Ok(samples)
            if samples.version == VERSION
                && samples.entries.len() <= MAX_ENTRIES
                && samples.entries.iter().all(|entry| full_id(&entry.id)) =>
        {
            samples
        }
        _ => Samples::default(),
    }
}

/// Replaces the file at `path` atomically. The temporary file is created
/// with mode 0600 and keeps it through the rename. A caller ignores a
/// failure: the next scan starts from the old file or fresh.
pub(crate) fn save(path: &Path, samples: &Samples) -> crate::Result<()> {
    crate::state_file::write(path, samples)
}

#[cfg(test)]
mod tests;
