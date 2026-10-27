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

/// The VS Code tab, saved in the groups (`code`) or in an old side panel
/// (`code_group`), is left out like a retired kind, with or without an
/// origin, and the file's other tabs still restore.
#[test]
fn vs_code_tabs_are_left_out() {
    let saved = r#"{"tabs":[
        {"id":0,"scope":"local","workspace_id":"w","location":{"kind":"web","url":"http://127.0.0.1:8000/?tkn=x"},"title":"","place":"code"},
        {"id":1,"scope":"local","workspace_id":"w","location":null,"title":"","place":"code_group"},
        {"id":2,"scope":"local","workspace_id":"w","location":null,"title":"","origin":"w:p1","place":"code"},
        {"id":3,"scope":"local","workspace_id":"w","location":{"kind":"web","url":"https://a.test/"},"title":"a","place":"group"},
        {"id":4,"scope":"local","workspace_id":"w","location":null,"title":""}
    ]}"#;
    let tabs = parse(saved.as_bytes()).unwrap();
    let ids: Vec<_> = tabs.iter().map(|tab| tab.id).collect();
    assert_eq!(ids, [TabId(3), TabId(4)]);
    // Saving no longer writes a place at all.
    let written = serde_json::to_value(&tabs[0]).unwrap();
    assert!(written.get("place").is_none());
}
