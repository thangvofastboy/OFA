use super::super::*;
use crate::argocd::parse::apps;

/// Shaped like `argocd app list -o json`, trimmed to the fields read.
const APPS: &str = r#"[
  {"metadata":{"name":"api"},"spec":{"project":"prod","source":{"targetRevision":"main"},"destination":{"namespace":"api"}},
   "status":{"sync":{"status":"Synced"},"health":{"status":"Healthy"}}},
  {"metadata":{"name":"web"},"spec":{"project":"default","source":{"targetRevision":"v2"},"destination":{"namespace":"web"}},
   "status":{"sync":{"status":"OutOfSync"},"health":{"status":"Degraded"}}},
  {"metadata":{"name":"new"},"spec":{"project":"default","destination":{"namespace":"new"}},
   "status":{"health":{"status":"Missing"}}},
  {"metadata":{"name":"weird"},"spec":{"project":"default"},"status":{"sync":{"status":"Mystery"},"health":{"status":"Other"}}}
]"#;

#[test]
fn each_application_becomes_a_row_in_order() {
    let rows = apps(APPS).unwrap();
    let names: Vec<_> = rows.iter().map(|app| app.name.as_str()).collect();
    assert_eq!(names, ["api", "web", "new", "weird"]);
    let api = &rows[0];
    assert_eq!(
        (
            api.project.as_str(),
            api.revision.as_str(),
            api.namespace.as_str()
        ),
        ("prod", "main", "api")
    );
    assert_eq!((api.sync, api.health), (SyncState::Synced, Health::Healthy));
}

#[test]
fn statuses_map_to_their_colours_and_unknown_ones_are_kept_not_guessed() {
    let rows = apps(APPS).unwrap();
    assert_eq!(
        (rows[1].sync, rows[1].health),
        (SyncState::OutOfSync, Health::Degraded)
    );
    // No source or status yet: the row says so.
    assert_eq!(
        (rows[2].sync, rows[2].health),
        (SyncState::Unknown, Health::Missing)
    );
    assert_eq!(rows[2].revision, "");
    assert_eq!(
        (rows[3].sync, rows[3].health),
        (SyncState::Unknown, Health::Unknown)
    );
}

#[test]
fn an_answer_that_is_not_a_list_is_an_error() {
    assert!(matches!(apps("{\"items\":[]}"), Err(Error::Answer(_))));
    assert!(matches!(apps("[{\"spec\":{}}"), Err(Error::Answer(_))));
}

#[test]
fn an_empty_list_is_no_applications() {
    assert!(apps("[]").unwrap().is_empty());
}

#[test]
fn a_new_app_with_empty_status_or_null_project_still_lists() {
    let json = r#"[{"metadata":{"name":"fresh"},"spec":{"project":null},"status":{"sync":{},"health":{}}}]"#;
    let rows = apps(json).unwrap();
    assert_eq!(rows[0].project, "");
    assert_eq!(
        (rows[0].sync, rows[0].health),
        (SyncState::Unknown, Health::Unknown)
    );
}
