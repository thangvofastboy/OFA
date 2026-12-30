//! The sidebar's agent branch and session title switches are appearance
//! settings, so a paired device may change them like `show_sub_agents`.
use super::*;

#[test]
fn agent_extra_keys_are_remote_writable() {
    for key in [
        "show_agent_branches",
        "show_agent_session_titles",
        "show_sub_agents",
    ] {
        assert!(is_remote_writable_config_key(key), "{key}");
        assert_eq!(class(&format!("config set {key} true")), Act, "{key}");
        assert_eq!(class(&format!("config unset {key}")), Act, "{key}");
    }
}
