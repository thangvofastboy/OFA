//! The Companies page's layout: settings in tabs with the advanced ones
//! behind a switch, and a new company made in the two-step panel.
use super::companies::company_page;
use super::*;
use crate::company::{self, Companies};

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

#[gpui::test]
fn advanced_tabs_wait_behind_their_switch(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("shop.toml"),
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("company.json"), "{\"company\":\"shop\"}").unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (_page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    draw(cx);
    // Basics and Team only, until the switch shows the rest.
    assert!(cx.debug_bounds("companies-tab-1").is_some());
    assert!(cx.debug_bounds("companies-tab-2").is_none());
    click(cx, "companies-tab-1");
    assert!(cx.debug_bounds("companies-role-0").is_some());
    click(cx, "companies-advanced-toggle");
    click(cx, "companies-tab-3");
    assert!(cx.debug_bounds("companies-budget-soft").is_some());
    // Hiding the advanced settings again leaves their tab for Basics.
    click(cx, "companies-advanced-toggle");
    assert!(cx.debug_bounds("companies-tab-2").is_none());
    assert!(cx.debug_bounds("companies-budget-soft").is_none());
    assert!(cx.debug_bounds("companies-name").is_some());
}

#[gpui::test]
fn a_new_company_starts_from_a_team_and_opens_on_its_basics(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (_page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    draw(cx);
    // With no company yet, the page says what one is for.
    assert!(cx.debug_bounds("companies-empty").is_some());
    click(cx, "companies-new-button");
    assert!(cx.debug_bounds("companies-create").is_some());
    assert!(cx.debug_bounds("companies-tabs").is_none());
    // Escape leaves the panel without making anything.
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("companies-create").is_none());

    click(cx, "companies-empty-create");
    click(cx, "companies-create-template-marketing");
    cx.simulate_input("Acme");
    click(cx, "companies-create-submit");
    cx.run_until_parked();
    draw(cx);
    let file = dir.path().join("acme.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("marketing template"), "{text}");
    cx.update(|_, cx| assert_eq!(company::active(cx).slug, "acme"));
    assert!(cx.debug_bounds("companies-create").is_none());
    assert!(cx.debug_bounds("companies-name").is_some());
}
