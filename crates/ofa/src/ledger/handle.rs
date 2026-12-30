//! The app's way into the ledger. Writes go to one worker thread over a
//! bounded queue, so recording never waits: when the queue is full the entry
//! is dropped and counted. Reads run on the GPUI background executor, each
//! with a connection of its own.
use super::{CostFilter, CostTotals, Entry, NewEntry, Query, Result, RunMeta, Store, Subject};
use chrono::{DateTime, Utc};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
};
use uuid::Uuid;

/// Writes waiting for the worker. Entries arrive at human speed, so a full
/// queue means the disk is stuck, and dropping beats blocking a caller.
const QUEUE: usize = 256;

struct Append {
    subject: Subject,
    entry: NewEntry,
    meta: Option<RunMeta>,
}

enum Write {
    Append(Box<Append>),
    /// Answers once every earlier write was applied.
    #[cfg(test)]
    Flush(SyncSender<()>),
}

#[derive(Debug)]
struct Inner {
    writes: SyncSender<Write>,
    dropped: AtomicU64,
    path: PathBuf,
}

/// A cheap handle to the ledger at one path; clones share the worker,
/// which stops once the last clone is gone.
#[derive(Clone, Debug)]
pub(crate) struct LedgerHandle {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Write {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Write")
    }
}

impl LedgerHandle {
    /// Starts the worker. The database is opened on the worker, so this
    /// does no disk I/O and may run on the UI thread.
    pub(crate) fn start(path: PathBuf) -> Result<Self> {
        Self::start_with(path, crate::company::current_oldest_open_period_start)
    }

    /// [`Self::start`], with `bound` telling when the oldest budget period
    /// still open began: merged runs wholly before it are purged.
    pub(super) fn start_with(
        path: PathBuf,
        bound: impl Fn() -> DateTime<Utc> + Send + 'static,
    ) -> Result<Self> {
        let (writes, receiver) = mpsc::sync_channel(QUEUE);
        let worker_path = path.clone();
        thread::Builder::new()
            .name("herdr-ledger".into())
            .spawn(move || work(&worker_path, receiver, bound))
            .map_err(super::Error::Worker)?;
        Ok(Self {
            inner: Arc::new(Inner {
                writes,
                dropped: AtomicU64::new(0),
                path,
            }),
        })
    }

    /// Queues `entry` for `subject`'s timeline.
    pub(crate) fn record(&self, subject: Subject, entry: NewEntry) {
        self.send(Write::Append(Box::new(Append {
            subject,
            entry,
            meta: None,
        })));
    }

    /// Queues a run's metadata with its first entry, written together.
    pub(crate) fn record_with_meta(&self, repo: Uuid, run: String, meta: RunMeta, entry: NewEntry) {
        self.send(Write::Append(Box::new(Append {
            subject: Subject::Run { repo, run },
            entry,
            meta: Some(meta),
        })));
    }

    /// Entries dropped because the worker was behind or gone.
    pub(crate) fn dropped(&self) -> u64 {
        self.inner.dropped.load(Ordering::Relaxed)
    }

    fn send(&self, write: Write) {
        match self.inner.writes.try_send(write) {
            Ok(()) => {}
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                let dropped = self.inner.dropped.fetch_add(1, Ordering::Relaxed) + 1;
                // Once per doubling, so a stuck disk cannot flood the log.
                if dropped.is_power_of_two() {
                    tracing::warn!(dropped, "Ledger is behind; timeline entries dropped");
                }
            }
        }
    }

    /// Reads `query` on the background executor.
    pub(crate) fn timeline(&self, query: Query, cx: &gpui::App) -> gpui::Task<Result<Vec<Entry>>> {
        let path = self.inner.path.clone();
        cx.background_executor()
            .spawn(async move { read_timeline(&path, &query) })
    }

    /// A run's metadata and review state on the background executor.
    pub(crate) fn meta(
        &self,
        repo: Uuid,
        run: String,
        cx: &gpui::App,
    ) -> gpui::Task<Result<Option<super::StoredMeta>>> {
        let path = self.inner.path.clone();
        cx.background_executor().spawn(async move {
            match Store::open_read(&path)? {
                Some(store) => store.meta(Some(repo), &run),
                None => Ok(None),
            }
        })
    }

    /// Sums the samples `filter` selects on the background executor.
    pub(crate) fn cost(
        &self,
        filter: CostFilter,
        cx: &gpui::App,
    ) -> gpui::Task<Result<CostTotals>> {
        let path = self.inner.path.clone();
        cx.background_executor()
            .spawn(async move { read_cost(&path, &filter) })
    }

    /// The ledger file, which other workers, such as the cost scanner, open
    /// with connections of their own.
    pub(crate) fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Waits until every write queued before it was applied. Blocks.
    #[cfg(test)]
    pub(crate) fn flush(&self) -> bool {
        let (done, wait) = mpsc::sync_channel(1);
        self.inner.writes.send(Write::Flush(done)).is_ok() && wait.recv().is_ok()
    }
}

/// `query`'s entries from the ledger at `path`; none when it does not exist
/// yet. Blocks.
pub(crate) fn read_timeline(path: &Path, query: &Query) -> Result<Vec<Entry>> {
    match Store::open_read(path)? {
        Some(store) => store.timeline(query),
        None => Ok(Vec::new()),
    }
}

/// The sums `filter` selects; zero when nothing was recorded yet. Blocks.
pub(crate) fn read_cost(path: &Path, filter: &CostFilter) -> Result<CostTotals> {
    match Store::open_read(path)? {
        Some(store) => store.cost_totals(filter),
        None => Ok(CostTotals::default()),
    }
}

/// What runs of the company `slug` spent from `since`; zero when nothing
/// was recorded yet. Blocks.
pub(crate) fn read_company_cost(
    path: &Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<CostTotals> {
    match Store::open_read(path)? {
        Some(store) => store.company_cost(slug, since),
        None => Ok(CostTotals::default()),
    }
}

/// What each member's runs of the company `slug` spent from `since`; none
/// when nothing was recorded yet. Blocks.
pub(crate) fn read_company_member_costs(
    path: &Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<Vec<(String, i64)>> {
    match Store::open_read(path)? {
        Some(store) => store.company_member_costs(slug, since),
        None => Ok(Vec::new()),
    }
}

/// What each run of the company `slug` spent in all, most expensive first,
/// at most `limit`; none when nothing was recorded yet. Blocks.
pub(crate) fn read_company_run_costs(
    path: &Path,
    slug: &str,
    limit: usize,
) -> Result<Vec<(Uuid, String, i64)>> {
    match Store::open_read(path)? {
        Some(store) => store.company_run_costs(slug, limit),
        None => Ok(Vec::new()),
    }
}

/// Applies writes in order. Purges merged runs once as it starts, then
/// again on the first write after `bound` moves on, when a budget period
/// has ended; no timer of its own.
fn work(path: &Path, writes: Receiver<Write>, bound: impl Fn() -> DateTime<Utc>) {
    let mut purged_before = bound();
    let mut store = Store::open(path)
        .inspect_err(|error| tracing::warn!(%error, "Cannot open the ledger"))
        .ok();
    if let Some(store) = store.as_mut() {
        purge(store, purged_before);
    }
    // A failed first open already said so.
    let mut warned = store.is_none();
    for write in writes {
        if store.is_none() {
            match Store::open(path) {
                Ok(opened) => store = Some(opened),
                Err(error) => {
                    if !std::mem::replace(&mut warned, true) {
                        tracing::warn!(%error, "Cannot open the ledger");
                    }
                }
            }
        }
        if let Some(store) = store.as_mut() {
            let before = bound();
            if before > purged_before {
                purge(store, before);
                purged_before = before;
            }
        }
        match write {
            Write::Append(append) => {
                let Append {
                    subject,
                    entry,
                    meta,
                } = *append;
                if let Some(store) = store.as_mut()
                    && let Err(error) = store.append(&subject, &entry, meta.as_ref())
                {
                    tracing::warn!(%error, kind = %entry.kind, "Cannot record a timeline entry");
                }
            }
            #[cfg(test)]
            Write::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

/// Deletes the merged runs wholly before `before`; a failure only logs.
fn purge(store: &mut Store, before: DateTime<Utc>) {
    match store.purge_finished_runs(before) {
        Ok(0) => {}
        Ok(runs) => tracing::info!(runs, "Deleted finished runs from the ledger"),
        Err(error) => tracing::warn!(%error, "Cannot delete finished runs from the ledger"),
    }
}
