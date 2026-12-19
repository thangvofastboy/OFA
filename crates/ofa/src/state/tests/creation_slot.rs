use super::*;

/// A background worktree creation and an open dialog each wait on their own
/// request, so a dialog opened meanwhile cannot take the creation's answer.
#[test]
fn creation_and_dialog_answers_land_in_their_own_slots() {
    let mut state = LiveState {
        status: ConnectionStatus::Connected,
        dialog_response: Some(("list".into(), None)),
        creation_response: Some(("create".into(), None)),
        ..LiveState::default()
    };
    let refusal = serde_json::json!({"error": {
        "code": "worktree_create_failed", "message": "branch already checked out"
    }});
    state.apply(ClientEvent::Response {
        request_id: "create".into(),
        response: refusal.clone(),
    });
    assert!(matches!(&state.creation_response,
        Some((id, Some(Ok(value)))) if id == "create" && value == &refusal));
    assert!(matches!(&state.dialog_response, Some((id, None)) if id == "list"));
    // The refusal is the creation's row to report, not a connection error.
    assert_eq!(state.error, None);

    state.creation_response = Some(("again".into(), None));
    state.apply(ClientEvent::CommandRejected {
        request_id: Some("again".into()),
        reason: herdr_client::Error::Disconnected,
    });
    assert!(matches!(&state.creation_response, Some((id, Some(Err(_)))) if id == "again"));
    assert!(matches!(&state.dialog_response, Some((id, None)) if id == "list"));
}
