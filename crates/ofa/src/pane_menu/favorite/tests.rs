#![allow(clippy::unwrap_used)]
use super::*;
use crate::pane_menu::Action;
use herdr_client::protocol::ClientShellSnapshot;

fn target() -> Target {
    let snapshot: ClientShellSnapshot = serde_json::from_str(include_str!(
        "../../../../herdr-protocol/tests/fixtures/endpoint-snapshot-v1.json"
    ))
    .unwrap();
    let pane = snapshot.panes[0].pane_id.clone();
    Target::capture(&snapshot, &pane).unwrap()
}

/// The row says what it will do, and starring stays in this app.
#[test]
fn the_favorite_row_names_its_change_and_never_reaches_the_daemon() {
    let mut target = target();
    assert_eq!(target.favorite, None, "no agent known until the menu opens");
    target.favorite = Some(false);
    assert_eq!(Action::Favorite.label(&target), "Add to favorites");
    target.favorite = Some(true);
    assert_eq!(Action::Favorite.label(&target), "Remove from favorites");
    assert!(Action::Favorite.request(&target).is_none());
}
