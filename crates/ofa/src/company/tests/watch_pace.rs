use crate::{company::active::watch_wait, power::Profile};
use std::time::Duration;

#[test]
fn the_company_watch_slows_down_only_under_power_saver() {
    assert_eq!(watch_wait(Profile::Balanced), Duration::from_secs(1));
    assert!(watch_wait(Profile::Performance) <= watch_wait(Profile::Balanced));
    assert!(watch_wait(Profile::Saver) > watch_wait(Profile::Balanced));
}
