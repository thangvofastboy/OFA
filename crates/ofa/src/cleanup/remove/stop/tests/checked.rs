//! The narrow checked stop junk clean up uses: the same re-list check as
//! the drawer's, then the caller's own `still` on the unit as it is now.
use super::*;

fn stop_checked(fixture: &Fixture, still: impl FnOnce(&Unit) -> bool) -> Result<(), Reason> {
    stop_checked_with(
        &fixture.unit.unit,
        HOST,
        fixture.check(),
        &AtomicBool::new(false),
        &mut |_| {},
        still,
    )
}

#[test]
fn a_still_that_holds_stops_newest_first_and_sees_the_fresh_unit() {
    let fixture = Fixture::new();
    let mut seen = None;
    stop_checked(&fixture, |fresh| {
        seen = Some(fresh.containers.len());
        true
    })
    .unwrap();
    assert_eq!(seen, Some(3));
    assert_eq!(fixture.stopped(), [id(2), id(1), id(0)]);
}

#[test]
fn a_still_that_fails_stops_nothing() {
    let fixture = Fixture::new();
    assert_eq!(
        changed(stop_checked(&fixture, |_| false)),
        Changed::NoLongerUnused
    );
    assert!(fixture.stopped().is_empty());
}

/// The re-list check runs before `still`: a member gone refuses the unit
/// without asking the caller.
#[test]
fn a_member_gone_refuses_before_still_is_asked() {
    let fixture = Fixture::new();
    fixture.show(&[0, 1], "");
    let result = stop_checked(&fixture, |_| panic!("asked"));
    assert_eq!(changed(result), Changed::NoLongerRunning);
    assert!(fixture.stopped().is_empty());
}
