//! Every read here is of this computer's files, so only a local window may ask.
use super::*;
use crate::pull_request::Origin;

#[test]
fn only_a_window_of_this_computer_reads_its_session() {
    assert!(require_local(Some(&Origin::Local)).is_ok());
    for origin in [Some(Origin::Ssh("dev".into())), None] {
        let refused = require_local(origin.as_ref()).unwrap_err();
        assert!(matches!(refused, Error::NotLocal));
        assert_eq!(
            refused.to_string(),
            "Claude session details read this computer's files; this window shows another computer"
        );
    }
}

#[test]
fn the_root_error_carries_a_session_error_unchanged() {
    let root = crate::Error::from(Error::NotLocal);
    assert!(matches!(root, crate::Error::ClaudeSession(Error::NotLocal)));
    assert_eq!(root.to_string(), Error::NotLocal.to_string());
}
