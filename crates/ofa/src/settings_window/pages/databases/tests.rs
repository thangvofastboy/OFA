#![allow(clippy::unwrap_used)]

use super::{DatabasesPage, Field};
use crate::databases::{Connection, Kind};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

fn connection() -> Connection {
    Connection {
        id: "app".into(),
        name: "App".into(),
        kind: Kind::Postgres,
        host: "localhost".into(),
        port: None,
        user: "app".into(),
        database: "app_dev".into(),
        path: None,
    }
}

fn page(
    cx: &mut TestAppContext,
    connections: Vec<Connection>,
) -> (Entity<DatabasesPage>, &mut VisualTestContext) {
    let config = crate::config::Config::default();
    let (page, cx) = cx.add_window_view(move |_, _| {
        DatabasesPage::detached(
            crate::config::Theme::default(),
            config.ui.clone(),
            connections,
        )
    });
    cx.simulate_resize(size(px(900.), px(700.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (page, cx)
}

#[gpui::test]
fn an_empty_list_says_so(cx: &mut TestAppContext) {
    let (_, cx) = page(cx, Vec::new());
    assert!(cx.debug_bounds("databases-empty").is_some());
}

#[gpui::test]
fn each_connection_has_its_actions(cx: &mut TestAppContext) {
    let (_, cx) = page(cx, vec![connection()]);
    assert!(cx.debug_bounds("databases-empty").is_none());
    assert!(cx.debug_bounds("databases-open-0").is_some());
    assert!(cx.debug_bounds("databases-files-0").is_some());
}

/// The form shows the fields the kind uses, and the password is masked and
/// never filled from what is saved.
#[gpui::test]
fn the_form_fits_its_kind_and_never_shows_a_password(cx: &mut TestAppContext) {
    let (page, cx) = page(cx, vec![connection()]);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| page.begin(Kind::Sqlite, None, window, cx));
        window.draw(cx).clear(cx);
    });
    assert!(cx.debug_bounds("databases-form").is_some());
    page.read_with(cx, |page, _| {
        let fields: Vec<Field> = page
            .form
            .as_ref()
            .unwrap()
            .inputs
            .iter()
            .map(|(field, _)| *field)
            .collect();
        assert_eq!(fields, [Field::Name, Field::Path]);
    });

    let saved = connection();
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.begin(saved.kind, Some(&saved), window, cx)
        });
    });
    page.read_with(cx, |page, cx| {
        let form = page.form.as_ref().unwrap();
        assert_eq!(form.id.as_deref(), Some("app"));
        let text = |field: Field| {
            let (_, input) = form.inputs.iter().find(|(each, _)| *each == field).unwrap();
            input.read(cx).text().to_owned()
        };
        assert_eq!(text(Field::Host), "localhost");
        assert_eq!(text(Field::Password), "");
    });
}

/// An open connection offers a query field, a check and its tables, and each
/// file its actions; Redis has no tables to list.
#[gpui::test]
fn an_open_connection_offers_queries_and_file_actions(cx: &mut TestAppContext) {
    let redis = Connection {
        id: "cache".into(),
        name: "Cache".into(),
        kind: Kind::Redis,
        ..connection()
    };
    let (page, cx) = page(cx, vec![connection(), redis]);
    let open = |id: &str, page: &Entity<DatabasesPage>, cx: &mut VisualTestContext| {
        let id = id.to_owned();
        cx.update(|window, cx| {
            page.update(cx, |page, cx| {
                page.query = Some(page.input("", "", cx));
                page.expanded = Some((id, vec!["/tmp/app/query.sql".into()]));
            });
            window.draw(cx).clear(cx);
        });
    };
    open("app", &page, cx);
    for selector in [
        "databases-query-0",
        "databases-ping-0",
        "databases-schema-0",
        "databases-file-run-0-0",
        "databases-file-rename-0-0",
        "databases-file-copy-0-0",
        "databases-file-delete-0-0",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    open("cache", &page, cx);
    assert!(cx.debug_bounds("databases-ping-1").is_some());
    assert!(cx.debug_bounds("databases-schema-1").is_none());
}

/// Closing a connection's files forgets a delete waiting for its second
/// click and a rename, so neither carries over to the next time they open.
#[gpui::test]
fn closing_the_files_forgets_what_was_begun(cx: &mut TestAppContext) {
    let (page, cx) = page(cx, vec![connection()]);
    cx.update(|_, cx| {
        page.update(cx, |page, cx| {
            let input = page.input("", "", cx);
            page.expanded = Some(("app".into(), vec!["/tmp/app/query.sql".into()]));
            page.confirm_file = Some("/tmp/app/query.sql".into());
            page.renaming = Some(("/tmp/app/query.sql".into(), input));
            let listed = page.listed;
            page.toggle_files("app", cx);
            assert!(page.expanded.is_none());
            assert!(page.confirm_file.is_none());
            assert!(page.renaming.is_none());
            assert_ne!(page.listed, listed);
        });
    });
}

mod assist;
