use crate::{
    orchestrator::{
        Provider, SourceKey,
        actions::{Action, LinearKind},
    },
    policy::Intent,
};

fn action(kind: LinearKind) -> Action {
    Action::LinearState {
        source: SourceKey {
            provider: Provider::Linear,
            host: "linear.app".into(),
            repository: "ENG".into(),
        },
        id: "ENG-12".into(),
        kind,
    }
}

#[test]
fn a_linear_state_change_asks_for_the_linear_write_intent() {
    for kind in [
        LinearKind::Started,
        LinearKind::Completed,
        LinearKind::Canceled,
    ] {
        assert_eq!(action(kind).intent(), Intent::LinearWrite);
    }
}

#[test]
fn a_linear_state_change_acts_on_no_run() {
    assert_eq!(action(LinearKind::Completed).run(), None);
}

#[test]
fn each_kind_names_linears_own_state_type() {
    assert_eq!(LinearKind::Started.state_type(), "started");
    assert_eq!(LinearKind::Completed.state_type(), "completed");
    assert_eq!(LinearKind::Canceled.state_type(), "canceled");
}

#[test]
fn the_linear_write_intent_has_no_matrix_row_so_no_agent_holds_it() {
    // Like a human's comment: only the user's own click asks for it.
    assert!(Intent::LinearWrite.action().is_none());
    assert_eq!(Intent::LinearWrite.key(), "linear_write");
}
