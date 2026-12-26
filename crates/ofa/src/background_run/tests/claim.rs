use super::*;

#[test]
fn a_claim_holds_the_slot_until_dropped() {
    static SLOT: Slot = Slot::new();
    let claim = SLOT.claim();
    assert!(claim.is_some());
    assert!(SLOT.claim().is_none());
    assert!(matches!(
        start(&SLOT, "claimed", (), |_| ()),
        Err(Error::AlreadyRunning)
    ));
    drop(claim);
    assert!(!SLOT.is_taken());
    assert!(SLOT.claim().is_some());
}
