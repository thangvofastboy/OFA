use super::*;
use crate::window::peer_drawer::display::{
    cleanup_state_label, phone_cleanup_label, task_state_label,
};

#[test]
fn peer_errors_show_as_translated_bounded_text() {
    let text = error_text(&peer::Error::Refused { status: 503 });
    assert_eq!(text, "The other computer refused the request (503)");
    let text = error_text(&peer::Error::NotReady(peer::link::Unready::NotRunning));
    assert!(text.ends_with("OFA is not running there"));
    let text = error_text(&peer::Error::Ambiguous {
        name: "box\nname".into(),
    });
    assert!(!text.chars().any(char::is_control));
}

#[test]
fn wire_values_map_to_labels_and_unknown_ones_show_as_sent() {
    assert_eq!(phone_cleanup_label("confirm_on_phone"), "Confirm on phone");
    assert_eq!(phone_cleanup_label("ask"), "Ask the computer");
    assert_eq!(phone_cleanup_label("later"), "later");
    assert_eq!(task_state_label("awaiting_approval"), "Needs approval");
    assert_eq!(task_state_label("running"), "Running");
    assert_eq!(task_state_label("odd"), "odd");
    assert_eq!(cleanup_state_label("scanning"), Some("Scanning…"));
    assert_eq!(cleanup_state_label("state"), None);
}
