//! kubectl's answers, read into rows. Pods come one line each from a
//! jsonpath template rather than as JSON: a namespace too big for the output
//! cap then loses its last rows instead of failing to parse.

use chrono::{DateTime, Utc};
use std::sync::Arc;

/// The most pods a list keeps.
pub(crate) const MAX_PODS: usize = 500;

/// What `kubectl get pods -o jsonpath=` prints: per pod, tab-separated, its
/// name, phase, start time, deletion time, each container's ready flag,
/// restart count and waiting reason, and each init container's waiting
/// reason; every list comma-terminated.
pub(crate) const PODS_TEMPLATE: &str = concat!(
    r#"{range .items[*]}{.metadata.name}{"\t"}{.status.phase}{"\t"}{.status.startTime}"#,
    r#"{"\t"}{.metadata.deletionTimestamp}{"\t"}"#,
    r#"{range .status.containerStatuses[*]}{.ready},{end}{"\t"}"#,
    r#"{range .status.containerStatuses[*]}{.restartCount},{end}{"\t"}"#,
    r#"{range .status.containerStatuses[*]}{.state.waiting.reason},{end}{"\t"}"#,
    r#"{range .status.initContainerStatuses[*]}{.state.waiting.reason},{end}{"\n"}{end}"#,
);

/// How a pod is doing, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Health {
    Good,
    Waiting,
    Bad,
}

/// One pod's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pod {
    /// Shared, as the tab draws every row on each frame.
    pub(crate) name: Arc<str>,
    /// What the row shows: `Terminating`, an init container's waiting reason
    /// as `Init:CrashLoopBackOff`, a container's as `CrashLoopBackOff`, else
    /// the phase.
    pub(crate) status: Arc<str>,
    pub(crate) ready: usize,
    pub(crate) containers: usize,
    pub(crate) restarts: u32,
    pub(crate) started: Option<DateTime<Utc>>,
}

impl Pod {
    pub(crate) fn health(&self) -> Health {
        match &*self.status {
            "Running" | "Succeeded" | "Completed" => Health::Good,
            // An init container still to run, or being started, is how a pod
            // normally comes up.
            "Pending"
            | "ContainerCreating"
            | "PodInitializing"
            | "Terminating"
            | "Init:PodInitializing"
            | "Init:ContainerCreating" => Health::Waiting,
            // Any other init reason, such as `Init:CrashLoopBackOff`, keeps
            // the pod from ever starting.
            _ => Health::Bad,
        }
    }
}

/// The pods in `text`, at most [`MAX_PODS`], and whether any were left out.
/// Only lines that end in a newline count: the last one of a cut output may
/// hold every field yet miss the end of its last.
pub(crate) fn pods(text: &str) -> (Vec<Pod>, bool) {
    let mut rows = text
        .split_inclusive('\n')
        .filter_map(|line| line.strip_suffix('\n'))
        .filter_map(pod);
    let kept: Vec<Pod> = rows.by_ref().take(MAX_PODS).collect();
    let more = rows.next().is_some();
    (kept, more)
}

/// One template line as a pod, or none when it is not a whole row.
fn pod(line: &str) -> Option<Pod> {
    let [
        name,
        phase,
        started,
        deleted,
        ready,
        restarts,
        waiting,
        init,
    ]: [&str; 8] = line.split('\t').collect::<Vec<_>>().try_into().ok()?;
    if name.is_empty() {
        return None;
    }
    // Each list ends in a comma, one entry per container.
    let entries = |list: &str| -> Vec<String> {
        list.split(',')
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .split_last()
            .map(|(_, entries)| entries.to_vec())
            .unwrap_or_default()
    };
    let ready = entries(ready);
    let first = |list: &str| entries(list).into_iter().find(|reason| !reason.is_empty());
    let status = if !deleted.is_empty() {
        "Terminating".to_owned()
    } else if let Some(reason) = first(init) {
        format!("Init:{reason}")
    } else {
        first(waiting).unwrap_or_else(|| phase.to_owned())
    };
    Some(Pod {
        name: name.into(),
        status: status.into(),
        ready: ready.iter().filter(|flag| *flag == "true").count(),
        containers: ready.len(),
        restarts: entries(restarts)
            .iter()
            .filter_map(|count| count.parse::<u32>().ok())
            .fold(0, u32::saturating_add),
        started: DateTime::parse_from_rfc3339(started)
            .ok()
            .map(|at| at.with_timezone(&Utc)),
    })
}

/// The non-empty lines of `text`, trimmed: contexts, one per line.
pub(crate) fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The names in `text`, separated by whitespace: namespaces from jsonpath.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}
