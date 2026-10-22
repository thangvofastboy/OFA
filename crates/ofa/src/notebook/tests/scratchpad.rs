use crate::notebook::scratchpad::*;
use core::prelude::v1::test;

#[test]
fn scratchpad_crud_and_tag_filtering() {
    let mut store = ScratchpadStore::new();
    assert!(store.all().is_empty());

    let snip1 = ScratchSnippet {
        id: "curl-health".into(),
        title: "API Health Check".into(),
        content: "curl -s http://localhost:8080/health".into(),
        tag: "curl".into(),
    };
    let snip2 = ScratchSnippet {
        id: "sql-users".into(),
        title: "Count Active Users".into(),
        content: "SELECT count(*) FROM users WHERE active = true;".into(),
        tag: "sql".into(),
    };

    store.add(snip1);
    store.add(snip2);

    assert_eq!(store.all().len(), 2);
    assert_eq!(store.filter_by_tag("curl").len(), 1);
    assert_eq!(store.search("SELECT").len(), 1);

    assert!(store.remove("curl-health"));
    assert_eq!(store.all().len(), 1);
}
