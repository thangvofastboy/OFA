use super::*;
use crate::{
    company::Companies,
    ledger::{NewProposal, ProposalStatus, Store, StoredProposal},
};
use gpui::BorrowAppContext;
use state::{Queue, Row};

fn stored(id: i64, status: ProposalStatus) -> Row {
    Row::from(StoredProposal {
        id,
        company: "shop".into(),
        key: format!("k{id}"),
        status,
        created_at: chrono::Utc::now(),
        decided_at: None,
        proposal: serde_json::json!({}),
        outcome: None,
    })
}

fn supervised(autopilot: &mut Autopilot) {
    autopilot.load_modes([
        ("shop".to_owned(), AutopilotMode::Supervised),
        ("lab".to_owned(), AutopilotMode::Supervised),
        ("old".to_owned(), AutopilotMode::Off),
    ]);
    autopilot.queue = Queue {
        company: "shop".into(),
        rows: vec![
            stored(1, ProposalStatus::Pending),
            stored(2, ProposalStatus::Rejected),
            stored(3, ProposalStatus::Pending),
        ],
    };
}

#[test]
fn the_emergency_stop_turns_everything_off_and_clears_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let mut autopilot = Autopilot::new(dir.path().join("ledger.sqlite3"));
    supervised(&mut autopilot);
    assert_eq!(autopilot.mode_of(&company()), AutopilotMode::Supervised);
    let stopped = autopilot.stop();
    assert_eq!(stopped.companies, ["lab", "shop"]);
    assert_eq!(stopped.cleared, 2);
    assert_eq!(autopilot.mode_of(&company()), AutopilotMode::Off);
    assert_eq!(autopilot.queue().waiting().count(), 0);
    assert_eq!(autopilot.queue().rows.len(), 1);
    assert_eq!(autopilot.synced(), 0);
}

#[test]
fn the_default_company_never_has_an_autopilot() {
    let dir = tempfile::tempdir().unwrap();
    let mut autopilot = Autopilot::new(dir.path().join("ledger.sqlite3"));
    autopilot.load_modes([("default".to_owned(), AutopilotMode::Supervised)]);
    assert_eq!(autopilot.mode_of(&Company::implicit()), AutopilotMode::Off);
}

#[test]
fn stopping_in_the_ledger_expires_waiting_proposals() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let now = chrono::Utc::now();
    let companies = ["shop".to_owned()];
    stop_in(&mut store, &companies, AutopilotMode::Supervised, None, now).unwrap();
    let new = |key: &str| NewProposal {
        key: key.into(),
        proposal: serde_json::json!({}),
    };
    store
        .queue_proposals("shop", &[new("a"), new("b")], now)
        .unwrap();
    let expired = stop_in(
        &mut store,
        &companies,
        AutopilotMode::Off,
        Some("Emergency stop"),
        now,
    )
    .unwrap();
    assert_eq!(expired, 2);
    let row = store.autopilot_mode("shop").unwrap().unwrap();
    assert_eq!(AutopilotMode::parse(&row.mode), AutopilotMode::Off);
    assert_eq!(row.paused_reason.as_deref(), Some("Emergency stop"));
    let expired = store
        .proposals("shop", &[ProposalStatus::Expired], 10)
        .unwrap();
    assert!(
        expired
            .iter()
            .all(|stored| stored.outcome.as_deref() == Some("Emergency stop"))
    );
}

#[gpui::test]
fn the_emergency_stop_reaches_the_ledger(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    {
        let mut store = Store::open(&path).unwrap();
        let companies = ["shop".to_owned(), "lab".to_owned()];
        let now = chrono::Utc::now();
        stop_in(&mut store, &companies, AutopilotMode::Supervised, None, now).unwrap();
        let new = NewProposal {
            key: "a".into(),
            proposal: serde_json::json!({}),
        };
        store.queue_proposals("shop", &[new], now).unwrap();
    }
    cx.update(|cx| {
        Companies::fixture(vec![company()], Some("shop")).install(cx);
        cx.set_global(Autopilot::new(path.clone()));
        cx.update_global::<Autopilot, _>(|autopilot, _| supervised(autopilot));
        let stopped = emergency_stop(cx).unwrap();
        assert_eq!(stopped.companies, ["lab", "shop"]);
        assert_eq!(mode(&company(), cx), AutopilotMode::Off);
        assert_eq!(waiting(cx), 0);
    });
    cx.run_until_parked();
    let store = Store::open(&path).unwrap();
    for slug in ["shop", "lab"] {
        let row = store.autopilot_mode(slug).unwrap().unwrap();
        assert_eq!(row.mode, "off", "{slug}");
    }
    assert!(
        store
            .proposals("shop", &[ProposalStatus::Pending], 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn modes_keep_their_stored_names() {
    for mode in AutopilotMode::ALL {
        assert_eq!(AutopilotMode::parse(mode.key()), mode);
    }
    // A mode a newer build stored reads as off here.
    assert_eq!(AutopilotMode::parse("automatic"), AutopilotMode::Off);
}

#[test]
fn a_run_finishes_when_its_agent_rests_after_starting() {
    use crate::orchestrator::RunState;
    use herdr_client::protocol::AgentStatus;
    let cases = [
        (RunState::Running, Some(AgentStatus::Working), (true, false)),
        (RunState::Running, Some(AgentStatus::Idle), (false, true)),
        (RunState::Running, Some(AgentStatus::Done), (false, true)),
        (RunState::Starting, Some(AgentStatus::Idle), (true, false)),
        (RunState::Completed, None, (false, true)),
        (RunState::Running, None, (true, false)),
        (RunState::Failed, None, (false, false)),
    ];
    for (state, agent, expected) in cases {
        assert_eq!(
            runner::activity(state, agent),
            expected,
            "{state:?} {agent:?}"
        );
    }
}
