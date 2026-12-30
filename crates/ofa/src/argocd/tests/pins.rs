//! What a confirmed sync or rollback pins: the synced revision, the history
//! of deployments, and the CLI's current server.
use super::*;
use state::{Deployed, Server};

#[test]
fn the_synced_revision_and_history_are_read_not_the_target() {
    let json = r#"{
        "metadata": {"name": "web"},
        "spec": {"source": {"targetRevision": "HEAD"}},
        "status": {
            "sync": {"status": "Synced", "revision": "abc123"},
            "history": [
                {"id": 3, "revision": "old111"},
                {"id": 5, "revision": "abc123"},
                {"id": 4, "revision": "mid222"}
            ]
        }
    }"#;
    let state = state::app_state(json).unwrap();
    assert_eq!(state.synced, "abc123");
    assert_eq!(
        state.latest(),
        Some(&Deployed {
            id: 5,
            revision: "abc123".into()
        })
    );
    assert_eq!(state.previous().map(|deployed| deployed.id), Some(4));
    assert_eq!(
        state.deployed(3).map(|deployed| deployed.revision.as_str()),
        Some("old111")
    );
    assert_eq!(state.deployed(9), None);
}

#[test]
fn a_multi_source_app_and_a_new_app_are_read() {
    let multi = r#"{"status": {"sync": {"revisions": ["a1", "b2"]},
        "history": [{"id": 1, "revisions": ["a1", "b2"], "revision": null}]}}"#;
    let state = state::app_state(multi).unwrap();
    assert_eq!(state.synced, "a1,b2");
    assert_eq!(
        state.latest().map(|deployed| deployed.revision.as_str()),
        Some("a1,b2")
    );
    let new = state::app_state(r#"{"metadata": {"name": "web"}, "status": {"sync": {}}}"#).unwrap();
    assert_eq!(new.latest(), None);
    assert_eq!(new.previous(), None);
    assert!(state::app_state("not json").is_err());
}

#[test]
fn the_current_context_is_the_starred_row() {
    let table = "CURRENT  NAME     SERVER\n         staging  argo.staging.example\n*        prod     argo.example:443\n";
    assert_eq!(
        state::current_server(table),
        Some(Server {
            name: "prod".into(),
            server: "argo.example:443".into()
        })
    );
    assert_eq!(state::current_server("CURRENT  NAME  SERVER\n"), None);
}
