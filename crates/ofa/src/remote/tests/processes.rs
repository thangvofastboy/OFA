use crate::{
    Error,
    remote::{
        api::Api,
        config::Settings,
        devices::Store,
        http::Method,
        processes::{ProcessInfo, Processes, Snapshot},
        tests::api::{HOST, Stub, request},
    },
};
use serde_json::Value;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

fn sample_snapshot(count: usize) -> Snapshot {
    let mut processes = Vec::new();
    for i in 0..count {
        processes.push(ProcessInfo {
            pid: 100 + i as u32,
            name: format!("proc-{i}"),
            cpu: (i as f32) * 1.25,
            memory: (i as u64 + 1) * 1024 * 1024,
        });
    }
    Snapshot {
        processes,
        total: count,
        memory_total: 32u64 << 30,
    }
}

#[test]
fn processes_are_sorted_by_cpu_then_memory_and_capped_at_twenty() {
    let source = Processes::new(|| Ok(sample_snapshot(25)));
    let body = source.read(Instant::now()).unwrap();
    assert_eq!(body["total"], 25);
    assert_eq!(body["memory_total"], 32u64 << 30);
    let list = body["processes"].as_array().unwrap();
    assert_eq!(list.len(), 20);
    assert_eq!(list[0]["pid"], 124);
    assert_eq!(list[0]["name"], "proc-24");
    assert_eq!(list[0]["cpu"], 30.0);
    assert_eq!(list[19]["pid"], 105);
}

#[test]
fn tie_breaks_by_memory_desc_then_pid_asc() {
    let source = Processes::new(|| {
        Ok(Snapshot {
            processes: vec![
                ProcessInfo {
                    pid: 20,
                    name: "b".into(),
                    cpu: 5.0,
                    memory: 500,
                },
                ProcessInfo {
                    pid: 10,
                    name: "a".into(),
                    cpu: 5.0,
                    memory: 500,
                },
                ProcessInfo {
                    pid: 30,
                    name: "c".into(),
                    cpu: 5.0,
                    memory: 900,
                },
            ],
            total: 3,
            memory_total: 1000,
        })
    });
    let body = source.read(Instant::now()).unwrap();
    let list = body["processes"].as_array().unwrap();
    assert_eq!(list[0]["pid"], 30);
    assert_eq!(list[1]["pid"], 10);
    assert_eq!(list[2]["pid"], 20);
}

#[test]
fn names_strip_control_chars_and_truncate_to_sixty_four() {
    let long = format!(" \x00{}\x1b[31m ", "x".repeat(80));
    let source = Processes::new(move || {
        Ok(Snapshot {
            processes: vec![
                ProcessInfo {
                    pid: 1,
                    name: long.clone(),
                    cpu: 10.0,
                    memory: 100,
                },
                ProcessInfo {
                    pid: 2,
                    name: "\x00\n\t".into(),
                    cpu: 5.0,
                    memory: 50,
                },
            ],
            total: 2,
            memory_total: 1000,
        })
    });
    let body = source.read(Instant::now()).unwrap();
    let list = body["processes"].as_array().unwrap();
    let first = list[0]["name"].as_str().unwrap();
    assert_eq!(first.chars().count(), 64);
    assert!(!first.chars().any(char::is_control));
    assert_eq!(list[1]["name"], "unknown");
}

#[test]
fn caches_within_max_age_and_recovers_after_failure() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let source = Processes::new(move || match seen.fetch_add(1, Ordering::SeqCst) {
        1 => Err(Error::WslHostUnsupported),
        _ => Ok(sample_snapshot(2)),
    });
    let start = Instant::now();
    assert!(source.read(start).is_some());
    assert!(source.read(start + Duration::from_secs(1)).is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let later = start + Duration::from_secs(4);
    assert!(source.read(later).is_none());
    assert!(source.read(later).is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[test]
fn route_requires_auth_and_get_method() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    )
    .with_processes(Processes::new(move || {
        seen.fetch_add(1, Ordering::SeqCst);
        Ok(sample_snapshot(3))
    }));
    let now = Instant::now();
    let unauth = request(Method::Get, "/api/processes", HOST, None, None);
    assert_eq!(api.handle(&unauth, now, 1_700_000_000).status, 401);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store
        .redeem(&code.digits, "Phone", now, 1_700_000_000)
        .unwrap();

    let post = request(
        Method::Post,
        "/api/processes",
        HOST,
        Some(&token),
        Some("{}"),
    );
    assert_eq!(api.handle(&post, now, 1_700_000_000).status, 405);

    let get = request(Method::Get, "/api/processes", HOST, Some(&token), None);
    let response = api.handle(&get, now, 1_700_000_000);
    assert_eq!(response.status, 200);
    let body: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(body["total"], 3);
    assert_eq!(body["processes"].as_array().unwrap().len(), 3);
}
