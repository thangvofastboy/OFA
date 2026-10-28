use super::*;
use core::prelude::v1::test;

#[test]
fn the_secondary_modifier_is_the_hosts() {
    let key = parse("secondary-k").unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(key.modifiers, secondary_key());
    assert!(secondary(&key.modifiers));
    let other = if cfg!(target_os = "macos") {
        Modifiers::control()
    } else {
        Modifiers::command()
    };
    assert!(!secondary(&other));
    // Spelled back the way the host's keymaps spell it.
    let spelled = key.unparse(OS);
    assert_eq!(
        spelled,
        if cfg!(target_os = "macos") {
            "cmd-k"
        } else {
            "ctrl-k"
        }
    );
}
