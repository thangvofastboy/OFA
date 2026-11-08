use super::super::parse::{MAX_PODS, lines, pods, words};
use super::*;

/// Literal output of `PODS_TEMPLATE`: a healthy pod, one crash-looping with
/// two containers, a finished job, a pending pod with no containers yet, a
/// pod being deleted, one stuck on its init container, and a last line cut
/// short yet holding all eight fields.
const PODS: &str = "api-7d9\tRunning\t2026-11-07T01:00:00Z\t\ttrue,\t0,\t,\t\n\
worker-1\tRunning\t2026-11-07T00:00:00Z\t\tfalse,true,\t5,2,\tCrashLoopBackOff,,\t\n\
job-x\tSucceeded\t2026-11-06T00:00:00Z\t\tfalse,\t0,\t,\t\n\
pending-1\tPending\t\t\t\t\t\t\n\
old\tRunning\t2026-11-07T00:30:00Z\t2026-11-07T02:00:00Z\ttrue,\t1,\t,\t\n\
migrate\tPending\t2026-11-07T00:00:00Z\t\tfalse,\t0,\tPodInitializing,\tCrashLoopBackOff,\n\
cut\tRunning\t2026-11-07T00:00:00Z\t\tfalse,\t5,\tCrashLoopBa\t";

#[test]
fn each_pod_line_becomes_a_row_and_a_cut_line_is_skipped() {
    let (rows, truncated) = pods(PODS);
    assert!(!truncated);
    let names: Vec<_> = rows.iter().map(|pod| &*pod.name).collect();
    assert_eq!(
        names,
        [
            "api-7d9",
            "worker-1",
            "job-x",
            "pending-1",
            "old",
            "migrate"
        ]
    );
    let api = &rows[0];
    assert_eq!(
        (&*api.status, api.ready, api.containers, api.restarts),
        ("Running", 1, 1, 0)
    );
    assert_eq!(
        api.started.map(|at| at.to_rfc3339()),
        Some("2026-11-07T01:00:00+00:00".into())
    );
    assert_eq!(api.health(), Health::Good);
}

#[test]
fn a_waiting_container_names_the_pod_and_restarts_add_up() {
    let (rows, _) = pods(PODS);
    let worker = &rows[1];
    assert_eq!(&*worker.status, "CrashLoopBackOff");
    assert_eq!(
        (worker.ready, worker.containers, worker.restarts),
        (1, 2, 7)
    );
    assert_eq!(worker.health(), Health::Bad);
}

#[test]
fn finished_pending_and_terminating_pods_read_as_such() {
    let (rows, _) = pods(PODS);
    assert_eq!(
        (&*rows[2].status, rows[2].health()),
        ("Succeeded", Health::Good)
    );
    let pending = &rows[3];
    assert_eq!(
        (&*pending.status, pending.health()),
        ("Pending", Health::Waiting)
    );
    assert_eq!(
        (pending.ready, pending.containers, pending.started),
        (0, 0, None)
    );
    assert_eq!(
        (&*rows[4].status, rows[4].health()),
        ("Terminating", Health::Waiting)
    );
}

#[test]
fn a_big_namespace_keeps_the_first_pods_and_says_so() {
    let text: String = (0..MAX_PODS + 1)
        .map(|n| format!("p{n}\tRunning\t\t\ttrue,\t0,\t,\t\n"))
        .collect();
    let (rows, truncated) = pods(&text);
    assert_eq!(rows.len(), MAX_PODS);
    assert!(truncated);
}

#[test]
fn contexts_are_lines_and_namespaces_are_words() {
    assert_eq!(lines("do-dev\n\n kind-x \n"), ["do-dev", "kind-x"]);
    assert_eq!(words(" default kube-system\n"), ["default", "kube-system"]);
}

#[test]
fn a_stuck_init_container_names_the_pod_in_red() {
    let (rows, _) = pods(PODS);
    let migrate = &rows[5];
    assert_eq!(&*migrate.status, "Init:CrashLoopBackOff");
    assert_eq!(migrate.health(), Health::Bad);
}

#[test]
fn an_init_container_still_to_run_is_a_pod_coming_up() {
    let line =
        "boot\tPending\t2026-11-07T00:00:00Z\t\tfalse,\t0,\tPodInitializing,\t,PodInitializing,\n";
    let (rows, _) = pods(line);
    assert_eq!(&*rows[0].status, "Init:PodInitializing");
    assert_eq!(rows[0].health(), Health::Waiting);
}
