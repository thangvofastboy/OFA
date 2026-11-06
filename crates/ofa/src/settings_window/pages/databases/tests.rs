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
