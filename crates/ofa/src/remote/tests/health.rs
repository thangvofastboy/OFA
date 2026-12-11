use crate::{
    Error,
    remote::{
        api::Api,
        config::Settings,
        devices::Store,
        health::Health,
        http::Method,
        tests::api::{HOST, Stub, request},
    },
    system_load::{Sample, SampleDisk, SampleMemory},
};
use serde_json::Value;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

fn busy() -> Sample {
    Sample {
        cpu: Some(34.26),
        memory: Some(SampleMemory {
            used: 12 << 30,
            total: 32 << 30,
        }),
        cores: Some(8),
        load: Some([1.254, 0.85, 0.42]),
        disk: Some(SampleDisk {
            available: 19,
            total: 100,
        }),
        uptime: Some(90_000),
    }
}

/// A source answering `busy()` and counting its samples.
fn counted() -> (Health, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    let health = Health::new(move || {
        seen.fetch_add(1, Ordering::SeqCst);
        Ok(busy())
    });
    (health, count)
}

#[test]
fn the_reading_has_percentages_bytes_and_the_thresholds() {
    let (health, _) = counted();
    let body = health.read(Instant::now()).unwrap();
    assert_eq!(body["cpu"], 34.3);
    assert_eq!(body["memory"]["used"], 12u64 << 30);
    assert_eq!(body["memory"]["total"], 32u64 << 30);
    assert_eq!(body["memory"]["percent"], 37.5);
    assert_eq!(body["disk"]["percent"], 81.0);
    assert_eq!(body["cores"], 8);
    assert_eq!(body["load"], serde_json::json!([1.25, 0.85, 0.42]));
    assert_eq!(body["uptime"], 90_000);
    assert_eq!(body["warn"]["cpu"], 75.0);
    assert_eq!(body["warn"]["memory"], 80.0);
    assert_eq!(body["warn"]["disk"], 80.0);
    // Fixed fields only: the size cannot grow with the machine.
    assert!(body.to_string().len() < 512);
}

#[test]
fn what_the_machine_cannot_tell_is_null() {
    let health = Health::new(|| Ok(Sample::default()));
    let body = health.read(Instant::now()).unwrap();
    assert!(body["cpu"].is_null());
    assert!(body["memory"].is_null());
    assert!(body["disk"].is_null());
    assert!(body["load"].is_null());
    assert!(body["uptime"].is_null());
    assert!(body["warn"].is_object());
}

#[test]
fn requests_close_together_share_one_sample_and_a_later_one_takes_another() {
    let (health, count) = counted();
    let start = Instant::now();
    for step in 0..20 {
        health
            .read(start + Duration::from_millis(step * 50))
            .unwrap();
    }
    assert_eq!(count.load(Ordering::SeqCst), 1);
    health.read(start + Duration::from_secs(3)).unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[test]
fn a_failed_sample_is_unavailable_and_the_next_request_tries_again() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let health = Health::new(move || match seen.fetch_add(1, Ordering::SeqCst) {
        1 => Err(Error::WslHostUnsupported),
        _ => Ok(busy()),
    });
    let start = Instant::now();
    assert!(health.read(start).is_some());
    // Stale, so it is sampled again, fails, and the old reading is not reused.
    let later = start + Duration::from_secs(5);
    assert!(health.read(later).is_none());
    assert!(health.read(later).is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

struct Fixture {
    api: Api,
    count: Arc<AtomicUsize>,
    now: Instant,
    store: Arc<Store>,
    _dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let (health, count) = counted();
    Fixture {
        api: Api::new(
            Settings::default(),
            store.clone(),
            Arc::new(Stub::default()),
        )
        .with_health(health),
        count,
        now: Instant::now(),
        store,
        _dir: dir,
    }
}

impl Fixture {
    fn get(&self, token: Option<&str>) -> (u16, Value) {
        let request = request(Method::Get, "/api/health", HOST, token, None);
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        (
            response.status,
            serde_json::from_slice(&response.body).unwrap_or(Value::Null),
        )
    }

    fn token(&self) -> String {
        let code = self.store.begin_pairing(self.now).unwrap();
        self.store
            .redeem(&code.digits, "Test phone", self.now, 1_700_000_000)
            .unwrap()
            .0
    }
}

#[test]
fn the_route_needs_a_paired_phone_and_samples_nothing_without_one() {
    let f = fixture();
    let (status, body) = f.get(None);
    assert_eq!(
        (status, body["error"].as_str()),
        (401, Some("unauthorized"))
    );
    assert_eq!(f.get(Some("not-a-token")).0, 401);
    assert_eq!(f.count.load(Ordering::SeqCst), 0);
}

#[test]
fn a_paired_phone_reads_the_machine_and_only_by_get() {
    let f = fixture();
    let token = f.token();
    let (status, body) = f.get(Some(&token));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["memory"]["percent"], 37.5);
    let post = request(Method::Post, "/api/health", HOST, Some(&token), Some("{}"));
    assert_eq!(f.api.handle(&post, f.now, 1_700_000_000).status, 405);
    assert_eq!(f.count.load(Ordering::SeqCst), 1);
}

#[test]
fn a_failed_sample_is_a_503_unavailable_not_a_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    )
    .with_health(Health::new(|| Err(Error::WslHostUnsupported)));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store
        .redeem(&code.digits, "Test phone", now, 1_700_000_000)
        .unwrap();
    let request = request(Method::Get, "/api/health", HOST, Some(&token), None);
    let response = api.handle(&request, now, 1_700_000_000);
    let body: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(
        (response.status, body["error"].as_str()),
        (503, Some("unavailable"))
    );
}
