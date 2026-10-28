use super::companies::company_page;
use super::*;
use crate::company::{self, Companies, Company, Edit, GateField};
use pages::companies::{Field, Tab, edit_for};

fn shop() -> Company {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.toml");
    std::fs::write(
        &path,
        "name = \"Shop\"\n[gates]\ncode_review = true\n[repos.\"~/src/shop\"]\n",
    )
    .unwrap();
    company::load_file(&path).unwrap()
}

#[gpui::test]
fn the_page_shows_the_gate_settings(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Companies::fixture(vec![shop()], Some("shop"))));
    let (page, cx) = company_page(cx);
    page.update(cx, |page, cx| page.open_tab(Tab::Rules, cx));
    cx.simulate_resize(size(px(960.), px(8000.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    for selector in [
        "companies-gates-scope-control",
        "companies-gates-e2e-toggle",
        "companies-gates-review-toggle",
        "companies-gates-rounds-edit",
        "companies-gates-severity",
        "companies-gates-app-url-edit",
        "companies-gates-e2e-env-edit",
        "companies-gates-mode",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
}

#[test]
fn gate_text_is_checked_before_it_is_saved() {
    let company = shop();
    let gate = |field| Field::Gate(None, field);
    assert_eq!(
        edit_for(&gate(GateField::MaxRounds), " 4 ", &company),
        Some(Edit::Gate {
            repo: None,
            field: GateField::MaxRounds,
            value: Some("4".into()),
        })
    );
    for (field, text) in [
        (GateField::MaxRounds, "0"),
        (GateField::MaxRounds, "11"),
        (GateField::AppUrl, "localhost:3000"),
        (GateField::E2eEnv, "OPENAI_API_KEY, bad-name"),
        (GateField::PinnedVersion, "latest"),
    ] {
        assert_eq!(edit_for(&gate(field), text, &company), None, "{text}");
    }
    // Empty text clears the setting, so a repository falls back to the company.
    assert_eq!(
        edit_for(
            &Field::Gate(Some("~/src/shop".into()), GateField::AppUrl),
            "",
            &company
        ),
        Some(Edit::Gate {
            repo: Some("~/src/shop".into()),
            field: GateField::AppUrl,
            value: None,
        })
    );
}
