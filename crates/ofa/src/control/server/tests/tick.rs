//! The server looks often only while the CLI is in use.

use super::*;

#[test]
fn the_server_slows_down_when_no_caller_is_about() {
    let now = Instant::now();
    let idle = tick(false, None, now);
    assert!(idle > Duration::from_millis(100), "{idle:?}");
    assert!(
        tick(true, None, now) < idle,
        "a parked caller is answered briskly"
    );
    let just_asked = tick(false, Some(now - Duration::from_secs(1)), now);
    assert!(just_asked < idle, "a caller that just asked may ask again");
    assert_eq!(tick(false, Some(now - Duration::from_secs(60)), now), idle);
}
