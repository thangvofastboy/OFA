//! The removal on an SSH device: the request goes on stdin in batches of
//! at most [`Trigger::batch`] items, each with its own pane folders and
//! Docker pin, and the script checks every item again itself before it
//! removes it (`removal/script.rs`). What comes back is read item by item:
//! a cancel, a timeout or a bad answer keeps every result already read.
mod parse;
pub(super) mod script;

use super::{
    Error, Item,
    docker::{self, DockerPin},
    scan::{IDLE, MAX_OUTPUT, Runner, pane_input, watched},
    table,
};
use crate::cleanup::remove::{Changed, Reason};
use herdr_client::ScriptLimits;
use parse::{Parser, Refusal};
use std::{io::Write, sync::atomic::AtomicBool, time::Duration};

/// The most items one run of the script removes.
pub(super) const MAX_REMOTE_BATCH: usize = 256;
/// The most items one run removes in an automatic clean up. A link that
/// dies without a word keeps the device removing until its next write
/// fails; a small batch bounds what it removes that nobody hears about.
pub(super) const AUTO_REMOTE_BATCH: usize = 16;

/// Who started a removal, which sets its batch size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// The automatic clean up, with nobody watching.
    #[cfg_attr(not(test), expect(dead_code, reason = "wired in R3.T5"))]
    Automatic,
    /// The user, who confirmed it in the drawer.
    #[cfg_attr(not(test), expect(dead_code, reason = "wired in R3.T5"))]
    User,
}

impl Trigger {
    fn batch(self) -> usize {
        match self {
            Self::Automatic => AUTO_REMOTE_BATCH,
            Self::User => MAX_REMOTE_BATCH,
        }
    }
}
/// The longest one batch may take, heartbeats or not: a large cache on a
/// slow disk takes minutes to delete.
pub(super) const DEADLINE: Duration = Duration::from_secs(3600);

/// What became of one item, in the script's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Removed {
    // keep-sorted start
    /// A Docker image no longer dangling, or tagged since the scan.
    Changed,
    /// Removed; the KiB it freed, as the scan counted it or Docker said.
    Done { kib: u64 },
    /// Docker no longer resolves to the scanned daemon.
    Endpoint,
    /// A check or the removal failed.
    Failed,
    /// It is no longer there.
    Gone,
    /// It is the home folder, or holds it.
    Home,
    /// A program of its row runs, or `ps` could not tell.
    InUse,
    /// It, or a folder on the way to it, became a link.
    Link,
    /// Its tool's marker is gone.
    Marker,
    /// Something is mounted at or in it.
    Mount,
    /// The device's environment now puts the cache elsewhere.
    Moved,
    /// Its name now holds a space, a backslash or a control character.
    Name,
    /// The script never got to it.
    NotStarted,
    /// A pane's folder is in it.
    Open,
    /// Someone else owns it.
    Owner,
    /// Its `rm` started and did not finish: it may be partly removed.
    Partly,
    /// Another folder stands at its path than the one scanned.
    Replaced,
    /// The run stopped before the device said what became of it: it may
    /// be removed or not.
    Unconfirmed,
    /// Another user can write the folder holding it.
    Writable,
    // keep-sorted end
}

impl Removed {
    fn parse(word: &str, kib: u64) -> Option<Self> {
        Some(match word {
            "changed" => Self::Changed,
            "done" => Self::Done { kib },
            "endpoint" => Self::Endpoint,
            "failed" => Self::Failed,
            "gone" => Self::Gone,
            "home" => Self::Home,
            "in_use" => Self::InUse,
            "link" => Self::Link,
            "marker" => Self::Marker,
            "mount" => Self::Mount,
            "moved" => Self::Moved,
            "name" => Self::Name,
            "open" => Self::Open,
            "owner" => Self::Owner,
            "partly" => Self::Partly,
            "replaced" => Self::Replaced,
            "writable" => Self::Writable,
            _ => return None,
        })
    }

    /// The KiB it freed, or why it was not removed, in the words the
    /// drawer already reports a local item with.
    #[cfg_attr(not(test), expect(dead_code, reason = "wired in R3.T5"))]
    pub(crate) fn reason(self) -> Result<u64, Reason> {
        let changed = |changed| Err(Reason::Changed(changed));
        match self {
            Self::Done { kib } => Ok(kib),
            Self::Changed => changed(Changed::NoLongerDangling),
            Self::Endpoint => changed(Changed::Endpoint),
            Self::Gone => changed(Changed::Gone),
            Self::Home | Self::Moved | Self::Name | Self::Replaced => changed(Changed::Moved),
            Self::InUse => changed(Changed::InUse),
            Self::Link => changed(Changed::Link),
            Self::Marker => changed(Changed::MarkerGone),
            Self::Mount => changed(Changed::Mounted),
            Self::Open => changed(Changed::Opened),
            Self::Owner | Self::Writable => changed(Changed::Owner),
            Self::Failed => Err(Reason::Failed(Failure::Failed.into())),
            Self::NotStarted => Err(Reason::Failed(Failure::NotStarted.into())),
            Self::Partly => Err(Reason::Failed(Failure::Partly.into())),
            Self::Unconfirmed => Err(Reason::Failed(Failure::Unconfirmed.into())),
        }
    }
}

/// Why an SSH device did not remove an item.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    // keep-sorted start
    #[error("the SSH device could not remove it")]
    Failed,
    #[error("the SSH device did not get to it")]
    NotStarted,
    #[error("the SSH device may have removed part of it before it stopped")]
    Partly,
    #[error("the SSH device stopped before saying whether it removed it; scan again")]
    Unconfirmed,
    // keep-sorted end
}

/// What a removal on an SSH device came to.
#[derive(Debug)]
pub(crate) struct Removal {
    /// Free space in its home folder's file system after the last batch.
    pub(crate) free_kib: Option<u64>,
    /// One per item, in the order given.
    pub(crate) results: Vec<Removed>,
    /// Why it stopped early, if it did.
    pub(crate) stopped: Option<Error>,
}

/// Removes `items`, found by a scan of the SSH device behind `host`, with
/// the pane folders open there in `open` and the scan's Docker pin.
/// Blocking for up to [`DEADLINE`] a batch: run it on a thread of its own.
#[expect(dead_code, reason = "wired in R3.T5")]
pub(crate) fn remove(
    host: &crate::teleport::Host,
    open: &[impl AsRef<str>],
    docker: Option<&DockerPin>,
    items: &[Item],
    trigger: Trigger,
    cancelled: &AtomicBool,
) -> Removal {
    let mut runner =
        |body: &str,
         input: &[u8],
         output: &mut (dyn Write + Send),
         limits: ScriptLimits,
         stop: &AtomicBool| { host.stream(body, input, output, limits, stop) };
    remove_with(
        &mut runner,
        open,
        docker,
        items,
        trigger,
        DEADLINE,
        cancelled,
    )
}

/// [`remove`] through `run`, each batch stopped after `deadline`.
pub(super) fn remove_with(
    run: &mut Runner<'_>,
    open: &[impl AsRef<str>],
    docker: Option<&DockerPin>,
    items: &[Item],
    trigger: Trigger,
    deadline: Duration,
    cancelled: &AtomicBool,
) -> Removal {
    let mut removal = Removal {
        free_kib: None,
        results: Vec::with_capacity(items.len()),
        stopped: None,
    };
    let panes = match pane_input(open) {
        Ok(panes) => panes,
        Err(error) => {
            removal.results = vec![Removed::NotStarted; items.len()];
            removal.stopped = Some(error);
            return removal;
        }
    };
    for batch in items.chunks(trigger.batch()) {
        if removal.stopped.is_some() {
            removal
                .results
                .extend(std::iter::repeat_n(Removed::NotStarted, batch.len()));
            continue;
        }
        let ran = run_batch(run, &panes, docker, batch, deadline, cancelled);
        removal.results.extend(ran.results);
        removal.free_kib = ran.free_kib.or(removal.free_kib);
        removal.stopped = ran.stopped;
    }
    removal
}

struct Batch {
    free_kib: Option<u64>,
    results: Vec<Removed>,
    stopped: Option<Error>,
}

fn run_batch(
    run: &mut Runner<'_>,
    panes: &[u8],
    docker: Option<&DockerPin>,
    batch: &[Item],
    deadline: Duration,
    cancelled: &AtomicBool,
) -> Batch {
    let rows = table::rows();
    let mut input = panes.to_vec();
    let mut results: Vec<Option<Removed>> = vec![None; batch.len()];
    let mut sent = Vec::new();
    let mut lines = String::new();
    for (n, item) in batch.iter().enumerate() {
        match request_line(n, item, &rows, docker) {
            Ok(line) => {
                lines.push_str(&line);
                sent.push(n);
            }
            Err(refused) => results[n] = Some(refused),
        }
    }
    let docker_sent = sent
        .iter()
        .any(|n| matches!(batch[*n], Item::Image { .. } | Item::BuildCache { .. }));
    if let Some(pin) = docker.filter(|_| docker_sent) {
        input.extend_from_slice(format!("P {} {}\n", pin.host, pin.daemon).as_bytes());
    }
    input.extend_from_slice(lines.as_bytes());
    // The script refuses a request cut short of this line.
    input.extend_from_slice(b"Z\n");
    let mut batch_result = Batch {
        free_kib: None,
        results: Vec::new(),
        stopped: None,
    };
    if !sent.is_empty() {
        let body = script::removal_body(&rows, super::script::HEARTBEAT_SECS);
        let mut parser = Parser::new(&sent, MAX_OUTPUT);
        let limits = ScriptLimits {
            output: MAX_OUTPUT as u64,
            idle: IDLE,
        };
        let (ran, timed_out) =
            watched(run, &body, &input, &mut parser, limits, deadline, cancelled);
        let failed = parser.failed();
        let answer = parser.finish();
        let ran_results = answer.results;
        batch_result.free_kib = answer.free_kib;
        batch_result.stopped = stopped(
            ran,
            failed,
            timed_out,
            cancelled,
            answer.error,
            answer.uname,
            answer.refusal,
        );
        // Once the script ran, an item it did not answer may have been
        // removed after the last record read; only a refusal proves not.
        let unconfirmed = matches!(
            batch_result.stopped,
            Some(Error::Cancelled | Error::Output(_) | Error::Script(_) | Error::TimedOut)
        );
        for (position, removed) in ran_results.into_iter().enumerate() {
            results[sent[position]] = Some(match removed {
                Removed::NotStarted if unconfirmed => Removed::Unconfirmed,
                removed => removed,
            });
        }
    }
    batch_result.results = results
        .into_iter()
        .map(|result| result.unwrap_or(Removed::NotStarted))
        .collect();
    batch_result
}

/// Why a batch stopped, the most telling first: a bad answer, the
/// deadline, the caller's cancel, the transport, then the device's own
/// refusals.
fn stopped(
    ran: herdr_client::Result<u64>,
    failed: bool,
    timed_out: bool,
    cancelled: &AtomicBool,
    error: Option<super::parse::Error>,
    uname: Option<String>,
    refusal: Option<Refusal>,
) -> Option<Error> {
    if let Err(script) = ran {
        if failed {
            return Some(error.map_or(Error::Script(script), Error::Output));
        }
        if timed_out {
            return Some(Error::TimedOut);
        }
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return Some(Error::Cancelled);
        }
        return Some(Error::Script(script));
    }
    if let Some(error) = error {
        return Some(Error::Output(error));
    }
    match uname {
        Some(uname) if uname != "Linux" => return Some(Error::NotLinux { uname }),
        _ => {}
    }
    refusal.map(|refusal| match refusal {
        Refusal::Input => Error::RefusedRequest,
        Refusal::Root => Error::Root,
        Refusal::Tools => Error::Tools,
    })
}

/// The stdin line for item `n`, or why it is not sent: a path or id the
/// script could not take safely is refused here, and a Docker item without
/// the scan's pin is refused as its endpoint unknown.
fn request_line(
    n: usize,
    item: &Item,
    rows: &[table::Row],
    docker: Option<&DockerPin>,
) -> Result<String, Removed> {
    match item {
        Item::DevCache {
            busy,
            file,
            kib,
            path,
            row,
        } => {
            if *busy {
                return Err(Removed::InUse);
            }
            let index = rows
                .iter()
                .position(|candidate| candidate.name == *row)
                .ok_or(Removed::Failed)?;
            if !safe_path(path) {
                return Err(Removed::Failed);
            }
            Ok(format!(
                "D {n} {index} {} {} {kib} {path}\n",
                file.dev, file.ino
            ))
        }
        Item::Image { id, kib } => {
            docker.ok_or(Removed::Endpoint)?;
            if !docker::image_id(id) {
                return Err(Removed::Failed);
            }
            Ok(format!("M {n} {kib} {id}\n"))
        }
        Item::BuildCache { kib } => {
            docker.ok_or(Removed::Endpoint)?;
            Ok(format!("C {n} {kib}\n"))
        }
    }
}

/// An absolute path the request line can carry as its last word: no
/// whitespace, backslash, control or format character.
fn safe_path(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= super::parse::MAX_FIELD
        && !path.chars().any(|c| c.is_whitespace() || c == '\\')
        && super::parse::field_text(path.as_bytes().to_vec()).is_ok()
}
