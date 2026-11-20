use super::*;
use rows::Kind;

fn listing() -> Listing {
    let scanned = offered();
    Listing::new(&scanned.report, &scanned.open)
}

fn labels(listing: &Listing) -> Vec<String> {
    listing
        .chosen()
        .iter()
        .map(|item| rows::label(item.target()))
        .collect()
}

#[test]
fn what_is_rebuilt_or_merged_starts_ticked_and_what_may_hold_data_does_not() {
    // Not the cache under a pane, the container, the volume, or the prune.
    assert_eq!(
        labels(&listing()),
        ["/w/lib/target", "Image sha256:aaaaa", "Build cache", "done"]
    );
    assert!(!listing().volume_chosen());
}

#[test]
fn an_item_and_a_group_tick_and_clear() {
    let mut listing = listing();
    let volume = item_of(&listing, "Volume pgdata");
    listing.toggle(volume);
    assert!(listing.is_ticked(volume));
    assert!(listing.volume_chosen());
    listing.toggle(volume);
    assert!(!listing.is_ticked(volume));

    // Docker is not all ticked, so the group ticks to all; again clears it.
    assert!(!listing.group_ticked(Kind::Docker));
    listing.toggle_group(Kind::Docker);
    assert!(listing.group_ticked(Kind::Docker));
    assert!(listing.volume_chosen());
    listing.toggle_group(Kind::Docker);
    assert!(!listing.group_ticked(Kind::Docker));
    assert!(!listing.volume_chosen());
    assert_eq!(labels(&listing), ["/w/lib/target", "done"]);
}

#[test]
fn the_confirmation_counts_by_group() {
    assert_eq!(
        listing().chosen_counts(),
        [(Kind::Worktrees, 1), (Kind::Caches, 1), (Kind::Docker, 2)]
    );
}

#[test]
fn the_size_is_approximate_only_when_a_part_of_it_is() {
    let mut listing = listing();
    // The image and the build cache are Docker's, whose layers are shared.
    let size = listing.chosen_size();
    assert!(size.inexact);
    assert_eq!(size.text(), "\u{2248} 3.0 MiB");

    listing.toggle_group(Kind::Docker);
    listing.toggle_group(Kind::Docker);
    let size = listing.chosen_size();
    assert!(!size.inexact);
    assert_eq!(size.text(), "1.0 MiB");
}
