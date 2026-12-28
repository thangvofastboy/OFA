//! The terminal secret is held in memory only, per peer, and dropped on
//! forget, with the app at quit, and after three refusals in a row.
use crate::remote::peer::secret::{MAX_FAILURES, Secret, Secrets};

const SECRET: &str = "a-long-enough-secret-key";

#[test]
fn only_a_secret_the_peer_could_accept_is_taken() {
    assert!(Secret::parse(SECRET).is_some());
    for bad in [
        "short",
        "has a space in it ok",
        "tab\tseparated-secret",
        &"x".repeat(129),
    ] {
        assert!(Secret::parse(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn three_refusals_in_a_row_drop_it_and_an_acceptance_resets_the_count() {
    let mut secrets = Secrets::default();
    secrets.set("desk", Secret::parse(SECRET).unwrap());
    assert!(!secrets.refused("desk"));
    secrets.accepted("desk");
    for _ in 1..MAX_FAILURES {
        assert!(!secrets.refused("desk"));
    }
    assert!(secrets.refused("desk"), "the third in a row drops it");
    assert!(secrets.get("desk").is_none());
    assert!(!secrets.refused("desk"), "nothing left to refuse");
}

#[test]
fn forget_drops_only_that_secret_and_debug_never_shows_one() {
    let mut secrets = Secrets::default();
    secrets.set("desk", Secret::parse(SECRET).unwrap());
    secrets.set("laptop", Secret::parse(SECRET).unwrap());
    let shown = format!("{secrets:?} {:?}", secrets.get("desk").unwrap());
    assert!(!shown.contains(SECRET), "{shown}");
    secrets.forget("desk");
    assert!(secrets.get("desk").is_none());
    assert_eq!(secrets.get("laptop").map(Secret::expose), Some(SECRET));
}
