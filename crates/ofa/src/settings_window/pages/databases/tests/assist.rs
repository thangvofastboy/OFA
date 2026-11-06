//! The query field's Explain with AI: the query, named for its database and
//! with the last error, goes to the helper only after Send.
use super::*;
use crate::settings_window::pages::databases::assist::{Card, input};

fn open(page: &Entity<DatabasesPage>, sql: &str, cx: &mut VisualTestContext) {
    let sql = sql.to_owned();
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.query = Some(page.input(&sql, "", cx));
            page.expanded = Some(("app".into(), Vec::new()));
        });
        window.draw(cx).clear(cx);
    });
}

#[test]
fn the_query_goes_under_its_database_with_the_last_error() {
    let text = input(
        &connection(),
        "DELETE FROM users",
        Some("permission denied"),
    );
    assert!(text.starts_with("File: query.sql ("), "{text}");
    assert!(text.contains(Kind::Postgres.label()), "{text}");
    assert!(text.contains("\nDELETE FROM users\n"), "{text}");
    assert!(
        text.ends_with("The database answered: permission denied"),
        "{text}"
    );
    assert!(!input(&connection(), "SELECT 1", None).contains("answered"));
}

#[gpui::test]
fn explaining_asks_before_sending_and_shows_the_helpers_answer(cx: &mut TestAppContext) {
    let (page, cx) = page(cx, vec![connection()]);
    open(&page, "SELECT * FROM users", cx);
    let button = cx.debug_bounds("databases-query-explain-0").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    page.read_with(cx, |page, _| {
        let Some(Card::Ask(text)) = &page.ai.card else {
            panic!("expected the Send card, got {:?}", page.ai.card);
        };
        assert!(text.contains("SELECT * FROM users"), "{text}");
    });
    assert!(cx.debug_bounds("databases-ai-0").is_some());
    let send = cx.debug_bounds("databases-ai-send-0").unwrap();
    cx.simulate_click(send.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        // The test company has no helper, so its refusal is the answer.
        let Some(Card::Failed(message)) = &page.ai.card else {
            panic!("expected a refusal, got {:?}", page.ai.card);
        };
        assert!(message.contains("assistant is off"), "{message}");
    });
}

#[gpui::test]
fn an_empty_query_sends_nothing(cx: &mut TestAppContext) {
    let (page, cx) = page(cx, vec![connection()]);
    open(&page, "  ", cx);
    page.update(cx, |page, cx| page.explain_query(cx));
    page.read_with(cx, |page, _| {
        assert!(
            matches!(page.ai.card, Some(Card::Failed(_))),
            "{:?}",
            page.ai.card
        );
    });
}
