use super::*;

/// A tab of a kind this build no longer has is left out, and the others in
/// the same file still restore.
#[test]
fn tabs_of_retired_kinds_are_left_out() {
    let saved = r#"{"tabs":[
        {"id":0,"scope":"local","workspace_id":"w","location":{"kind":"code","file":{"path":"/a.rs","line":3}},"title":"a.rs"},
        {"id":1,"scope":"local","workspace_id":"w","location":{"kind":"web","url":"https://a.test/"},"title":"a"},
        {"id":2,"scope":"local","workspace_id":"w","location":{"kind":"ssh_hosts"},"title":"SSH hosts"}
    ]}"#;
    let tabs = parse(saved.as_bytes()).unwrap();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].id, TabId(1));
    // Any other kind it cannot read still refuses the file.
    let unknown = r#"{"tabs":[{"id":0,"scope":"local","workspace_id":"w","location":{"kind":"hologram"},"title":""}]}"#;
    assert!(parse(unknown.as_bytes()).is_err());
}
