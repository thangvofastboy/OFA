//! The cost scanner's thread: about once a minute it reads what the agents'
//! transcripts gained, on this machine and on the SSH hosts runs were
//! dispatched to ([`super::remote`]), prices and attributes it, records it
//! in the ledger with a connection of its own, and publishes today's and
//! this month's spend for the window to show. It never touches the UI
//! thread; a wake-up mailbox of one lets the window ask for an early scan.
use super::{
    Result,
    attribute::{self, Repositories},
    pricing::{self, Pricing},
    remote::{self, REMOTE_LIMITS},
    scan::{self, Source, Transcript},
};
use crate::ledger::{CostFilter, CostSample, CostTotals, HostScope, Store};
use chrono::{DateTime, Datelike, Local, NaiveTime, Utc};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::Duration,
};

/// How often transcripts are scanned.
const CADENCE: Duration = Duration::from_secs(60);
/// The wait before the first scan, so it stays out of startup's way.
const FIRST_SCAN: Duration = Duration::from_secs(5);
/// Unattributed working directories re-checked against new runs per scan.
const REATTRIBUTE: usize = 256;

/// How much one scan may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    /// Bytes read from one transcript; a longer line is skipped.
    pub(crate) per_file: u64,
    /// Bytes read from all transcripts together.
    pub(crate) per_scan: u64,
    /// Transcripts listed under each root.
    pub(crate) files: usize,
}

pub(crate) const LIMITS: Limits = Limits {
    per_file: 8 * 1024 * 1024,
    per_scan: 64 * 1024 * 1024,
    files: 50_000,
};

/// What one scan did, for the log and tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Scan {
    pub(crate) transcripts: usize,
    pub(crate) read: usize,
    pub(crate) bytes: u64,
    pub(crate) added: usize,
    pub(crate) skipped: u64,
    pub(crate) failed: usize,
    pub(crate) reattributed: usize,
    /// Models with no price, whose samples count tokens but no cost.
    pub(crate) unpriced: BTreeSet<String>,
}

/// Estimated spend on one machine since local midnight and since the
/// first of the local month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spend {
    pub(crate) today: CostTotals,
    pub(crate) month: CostTotals,
}

/// What the last scan published: this machine's spend, and each scanned
/// SSH host's by destination.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Published {
    local: Spend,
    remote: BTreeMap<String, Spend>,
}

static WAKE: OnceLock<SyncSender<()>> = OnceLock::new();
static SPEND: Mutex<Option<Published>> = Mutex::new(None);

/// Starts the scanner beside the app's ledger. Only the normal app calls
/// it, after [`crate::ledger::install`]; without a ledger it does nothing.
pub(crate) fn install() {
    let Some(ledger) = crate::ledger::global() else {
        return;
    };
    let path = ledger.path().to_owned();
    let (wake, woken) = mpsc::sync_channel(1);
    let spawned = thread::Builder::new()
        .name("herdr-cost".into())
        .spawn(move || work(&path, &woken));
    match spawned {
        Ok(_) => {
            let _ = WAKE.set(wake);
        }
        Err(source) => {
            let error = super::Error::Worker(source);
            tracing::warn!(%error, "Cost tracking is off");
        }
    }
}

/// Asks for a scan now; ignored when one is already asked for.
pub(crate) fn refresh() {
    if let Some(wake) = WAKE.get() {
        let _ = wake.try_send(());
    }
}

/// This machine's spend the last scan found, if one finished.
pub(crate) fn spend() -> Option<Spend> {
    SPEND
        .lock()
        .ok()
        .and_then(|spend| spend.as_ref().map(|published| published.local))
}

/// The spend the last scan found on the SSH destination `host`, if it
/// scanned that host lately.
pub(crate) fn remote_spend(host: &str) -> Option<Spend> {
    SPEND.lock().ok()?.as_ref()?.remote.get(host).copied()
}

fn work(path: &Path, woken: &Receiver<()>) {
    let mut repositories = Repositories::default();
    let mut rotation = 0;
    let mut store: Option<Store> = None;
    let mut warned = false;
    let mut wait = FIRST_SCAN;
    loop {
        match woken.recv_timeout(wait) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        wait = CADENCE;
        if store.is_none() {
            match Store::open(path) {
                Ok(opened) => store = Some(opened),
                Err(error) => {
                    if !std::mem::replace(&mut warned, true) {
                        tracing::warn!(%error, "Cannot open the ledger for costs");
                    }
                    continue;
                }
            }
        }
        let Some(open) = store.as_mut() else {
            continue;
        };
        let pricing = Pricing::load(pricing::override_path().as_deref()).or_else(|error| {
            tracing::warn!(%error, "Ignoring the price list override");
            Pricing::bundled()
        });
        let outcome = pricing.and_then(|pricing| {
            let done = scan(open, &roots(), &pricing, &mut repositories, &LIMITS)?;
            let hosts = scan_remote(open, &pricing, &mut rotation);
            let now = Local::now();
            let mut published = Published {
                local: spend_now(open, now, Some(HostScope::Local))?,
                remote: BTreeMap::new(),
            };
            for host in hosts {
                let spend = spend_now(open, now, Some(HostScope::Remote(host.clone())))?;
                published.remote.insert(host, spend);
            }
            Ok((done, published))
        });
        match outcome {
            Ok((done, spend)) => {
                if done.added > 0 || done.skipped > 0 || done.failed > 0 {
                    tracing::debug!(?done, "Scanned agent transcripts for costs");
                }
                if let Ok(mut published) = SPEND.lock() {
                    *published = Some(spend);
                }
            }
            Err(error) => {
                tracing::warn!(%error, "Cost scan failed");
                // A broken connection is opened again next time.
                store = None;
            }
        }
    }
}

/// Scans the SSH hosts due this tick; a host that fails is logged and
/// tried again on its next turn. Returns the hosts with recent runs, whose
/// spend is published.
fn scan_remote(store: &mut Store, pricing: &Pricing, rotation: &mut usize) -> Vec<String> {
    let hosts = match remote::due_hosts(store, &REMOTE_LIMITS, Utc::now(), rotation) {
        Ok(hosts) => hosts,
        Err(error) => {
            tracing::warn!(%error, "Cannot list the hosts with remote runs");
            return Vec::new();
        }
    };
    for host in &hosts {
        match remote::scan_host(store, host, pricing, &REMOTE_LIMITS, &mut remote::ssh) {
            Ok(done) => {
                if done.added > 0 || done.skipped > 0 {
                    tracing::debug!(?done, "Scanned remote agent transcripts for costs");
                }
            }
            Err(error) => tracing::info!(%error, host, "Remote cost scan failed"),
        }
    }
    hosts
}

/// The transcript folders of this machine's agents.
pub(crate) fn roots() -> Vec<(Source, PathBuf)> {
    let home = crate::config::home().ok();
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let mut roots = Vec::new();
    match var("CLAUDE_CONFIG_DIR") {
        Some(dirs) => {
            // Claude Code accepts a comma-separated list.
            for dir in dirs.to_string_lossy().split(',').map(str::trim) {
                if !dir.is_empty() {
                    roots.push((Source::Claude, Path::new(dir).join("projects")));
                }
            }
        }
        None => {
            if let Some(home) = &home {
                roots.push((Source::Claude, home.join(".claude/projects")));
                roots.push((Source::Claude, home.join(".config/claude/projects")));
            }
        }
    }
    let codex = var("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".codex")));
    if let Some(codex) = codex {
        roots.push((Source::Codex, codex.join("sessions")));
    }
    roots
}

/// The Claude Code transcript folders alone, for readers that open one session.
pub(crate) fn claude_roots() -> Vec<PathBuf> {
    roots()
        .into_iter()
        .filter(|(source, _)| *source == Source::Claude)
        .map(|(_, path)| path)
        .collect()
}

/// Reads what `roots`' transcripts gained since their cursors, newest
/// transcripts first, within `limits`, and records it in `store`.
pub(crate) fn scan(
    store: &mut Store,
    roots: &[(Source, PathBuf)],
    pricing: &Pricing,
    repositories: &mut Repositories,
    limits: &Limits,
) -> Result<Scan> {
    let cursors = store.cursors()?;
    let mut transcripts: Vec<Transcript> = Vec::new();
    for (source, root) in roots {
        let mut found = Vec::new();
        scan::list(*source, root, limits.files, &mut found);
        transcripts.append(&mut found);
    }
    transcripts.sort_by_key(|transcript| std::cmp::Reverse(transcript.modified));
    let worktrees = store.worktrees()?;
    let mut done = Scan {
        transcripts: transcripts.len(),
        ..Scan::default()
    };
    for transcript in &transcripts {
        let key = transcript.path.to_string_lossy().into_owned();
        let cursor = cursors.get(&key);
        if !transcript.changed_since(cursor) {
            continue;
        }
        let budget = limits.per_scan.saturating_sub(done.bytes);
        if budget == 0 {
            break;
        }
        let chunk = match scan::read(transcript, cursor, limits.per_file.min(budget)) {
            Ok(chunk) => chunk,
            Err(error) => {
                // A transcript removed or unreadable meanwhile; the rest go on.
                tracing::debug!(%error, "Skipping a transcript");
                done.failed += 1;
                continue;
            }
        };
        done.read += 1;
        done.bytes += chunk.bytes;
        done.skipped += chunk.skipped;
        let samples: Vec<CostSample> = chunk
            .usage
            .into_iter()
            .map(|usage| {
                let run = usage
                    .cwd
                    .as_deref()
                    .and_then(|cwd| attribute::run_for(cwd, &worktrees));
                let repo = match run {
                    Some(run) => Some(run.repo),
                    None => usage.cwd.as_deref().and_then(|cwd| repositories.of(cwd)),
                };
                let cost = pricing.micro_usd(&usage.model, &usage.tokens);
                if cost.is_none() {
                    done.unpriced.insert(usage.model.clone());
                }
                CostSample {
                    source: transcript.source.name(),
                    dedupe_key: usage.dedupe_key,
                    at: usage.at.unwrap_or_else(Utc::now),
                    model: usage.model,
                    cwd: usage.cwd,
                    host: None,
                    repo,
                    run: run.map(|run| run.run.clone()),
                    tokens: usage.tokens,
                    cost_micro_usd: cost.unwrap_or(0),
                }
            })
            .collect();
        done.added += store.record_scan(&samples, &[(key, chunk.cursor)])?;
    }
    // Lines read before their run's dispatch was recorded join it now.
    if !worktrees.is_empty() {
        for cwd in store.unattributed_cwds(None, REATTRIBUTE)? {
            if let Some(worktree) = attribute::run_for(&cwd, &worktrees) {
                done.reattributed += store.attribute_cwd(None, &cwd, worktree)?;
            }
        }
    }
    Ok(done)
}

/// Spend on the machines `host` covers since local midnight and the first
/// of the local month before `now`.
pub(crate) fn spend_now(
    store: &Store,
    now: DateTime<Local>,
    host: Option<HostScope>,
) -> Result<Spend> {
    let since = |date: chrono::NaiveDate| {
        date.and_time(NaiveTime::MIN)
            .and_local_timezone(Local)
            .earliest()
            .map(|at| at.to_utc())
    };
    let today = now.date_naive();
    let month = today.with_day(1).unwrap_or(today);
    let totals = |since| {
        store.cost_totals(&CostFilter {
            host: host.clone(),
            since,
            ..CostFilter::default()
        })
    };
    Ok(Spend {
        today: totals(since(today).or(Some(now.to_utc())))?,
        month: totals(since(month).or(Some(now.to_utc())))?,
    })
}
