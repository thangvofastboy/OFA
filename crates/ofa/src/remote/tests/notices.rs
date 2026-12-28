use crate::{
    controls::Command,
    navigation::OwnedNavigationTarget,
    notifications::Notice,
    remote::{
        api::{Api, Backend, Failure, Image},
        config::Settings,
        devices::Store,
        http::{Method, Request},
        notices,
        terminal::{Input, Screen},
    },
};
use herdr_client::protocol::{SemanticNotification, SemanticNotificationKind};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) static TEST_LOCK: Mutex<()> = Mutex::new(());

struct StubBackend;

impl Backend for StubBackend {
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn decide(&self, _: &[i64], _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn overview(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn queue(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn stop(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn screen(&self, _: Option<&str>, _: bool) -> Result<Option<Screen>, Failure> {
        Ok(None)
    }
    fn type_in(&self, _: Input, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn focus(&self, _: OwnedNavigationTarget) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn run(&self, _: Command) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn scroll(&self, _: i16) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn refresh_usage(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn ports(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn send_image(&self, _: Image) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }
}

fn sample_semantic(kind: SemanticNotificationKind, title: &str) -> SemanticNotification {
    SemanticNotification {
        kind,
        title: title.to_owned(),
        body: Some("Check workspace".to_owned()),
        agent: Some("claude".to_owned()),
        position: None,
        sound: None,
        workspace_id: Some("w-1".to_owned()),
        tab_id: Some("t-1".to_owned()),
        pane_id: Some("p-1".to_owned()),
    }
}

#[test]
fn records_non_local_notices_bounds_ring_and_serves_route() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    notices::clear_for_test();
    let now = Instant::now();

    let local = Notice::local_feedback(
        sample_semantic(SemanticNotificationKind::Custom, "Copied"),
        now,
    );
    notices::record_at(&local, Some("claude"), now, 1_700_000_000);
    assert_eq!(notices::snapshot()["items"].as_array().unwrap().len(), 0);

    let update = Notice::new(
        sample_semantic(SemanticNotificationKind::UpdateInstalled, "Updated"),
        now,
    );
    notices::record_at(&update, None, now, 1_700_000_001);
    assert_eq!(notices::snapshot()["items"].as_array().unwrap().len(), 0);

    let real = Notice::new(
        sample_semantic(SemanticNotificationKind::NeedsAttention, "Approve plan?"),
        now,
    );
    notices::record_at(&real, Some("claude"), now, 1_700_000_002);
    // Duplicate within 2s is suppressed.
    notices::record_at(
        &real,
        Some("claude"),
        now + Duration::from_millis(500),
        1_700_000_003,
    );

    let snap = notices::snapshot();
    let items = snap["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["kind"], "needs_attention");
    assert_eq!(items[0]["title"], "Approve plan?");
    assert_eq!(items[0]["pane_id"], "p-1");
    assert_eq!(items[0]["agent"], "claude");

    for i in 0..40 {
        let n = Notice::new(
            sample_semantic(SemanticNotificationKind::Finished, &format!("Done #{i}")),
            now + Duration::from_secs(10 + i),
        );
        notices::record_at(
            &n,
            Some("agy"),
            now + Duration::from_secs(10 + i),
            1_700_000_010 + i as i64,
        );
    }
    assert_eq!(notices::snapshot()["items"].as_array().unwrap().len(), 32);

    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store
        .redeem(&code.digits, "Phone", now, 1_700_000_000)
        .unwrap();
    let api = Api::new(
        Settings {
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            ..Settings::default()
        },
        store,
        Arc::new(StubBackend),
    );
    let resp = api.handle(
        &Request {
            body: Vec::new(),
            headers: vec![
                ("host".into(), "127.0.0.1:7878".into()),
                ("authorization".into(), format!("Bearer {token}")),
            ],
            method: Method::Get,
            path: "/api/notifications".into(),
            listener: crate::remote::http::Listener::Main,
            peer: None,
        },
        now,
        1_700_000_050,
    );
    assert_eq!(resp.status, 200);
    let body: Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 32);
}

#[test]
fn suppresses_interleaved_and_repeated_pane_notices_without_bumping_seq() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    notices::clear_for_test();
    let now = Instant::now();

    let p1 = SemanticNotification {
        pane_id: Some("p-1".to_owned()),
        ..sample_semantic(SemanticNotificationKind::NeedsAttention, "Approve plan?")
    };
    let p2 = SemanticNotification {
        pane_id: Some("p-2".to_owned()),
        ..sample_semantic(SemanticNotificationKind::Finished, "Tests done")
    };
    let n1 = Notice::new(p1.clone(), now);
    let n2 = Notice::new(p2, now);

    let seq0 = notices::seq();
    notices::record_at(&n1, Some("claude"), now, 1_700_000_000);
    assert_eq!(notices::seq(), seq0 + 1);

    // Different pane records immediately.
    notices::record_at(
        &n2,
        Some("codex"),
        now + Duration::from_secs(5),
        1_700_000_005,
    );
    assert_eq!(notices::seq(), seq0 + 2);

    // Identical p-1 notice interleaved behind p-2 within 60s and 300s is suppressed.
    notices::record_at(
        &n1,
        Some("claude"),
        now + Duration::from_secs(30),
        1_700_000_030,
    );
    assert_eq!(notices::seq(), seq0 + 2);

    // Same repeated idle/waiting message on p-1 at +180s is still suppressed (< 300s).
    notices::record_at(
        &n1,
        Some("claude"),
        now + Duration::from_secs(180),
        1_700_000_180,
    );
    assert_eq!(notices::seq(), seq0 + 2);

    // Different title on p-1 records immediately, resetting the repeat baseline for p-1.
    let changed = Notice::new(
        SemanticNotification {
            title: "Run tests?".to_owned(),
            ..p1
        },
        now + Duration::from_secs(190),
    );
    notices::record_at(
        &changed,
        Some("claude"),
        now + Duration::from_secs(190),
        1_700_000_190,
    );
    assert_eq!(notices::seq(), seq0 + 3);

    // Repeating that same new notice after >300s is allowed again.
    notices::record_at(
        &changed,
        Some("claude"),
        now + Duration::from_secs(500),
        1_700_000_500,
    );
    assert_eq!(notices::seq(), seq0 + 4);
}
