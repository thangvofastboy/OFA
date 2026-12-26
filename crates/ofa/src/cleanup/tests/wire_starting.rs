use crate::cleanup::{StartedBy, State, THIS_COMPUTER};
use serde_json::json;

#[test]
fn a_waiting_clean_up_from_an_older_app_was_a_phone_s() {
    let wire = json!({"state": "starting", "device": "Pixel", "starts_in": 7});
    let state: State = serde_json::from_value(wire).unwrap();
    assert_eq!(
        state,
        State::Starting {
            device: "Pixel".into(),
            requested_by: StartedBy::Phone,
            starts_in: 7,
        }
    );
}

#[test]
fn an_automatic_one_names_this_computer_untranslated() {
    let state = State::Starting {
        device: THIS_COMPUTER.into(),
        requested_by: StartedBy::Auto,
        starts_in: 7,
    };
    let wire = serde_json::to_value(&state).unwrap();
    assert_eq!(
        wire,
        json!({
            "state": "starting",
            "device": "this computer",
            "requested_by": "auto",
            "starts_in": 7,
        })
    );
    assert_eq!(serde_json::from_value::<State>(wire).unwrap(), state);
}
