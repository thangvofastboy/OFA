//! The Companies page's layout: settings in tabs with the advanced ones
//! behind a switch, and a new company made in the two-step panel.
use super::companies::company_page;
use super::*;
use crate::company::{self, Companies, Company, Edit};
use pages::companies::{Field, Tab, edit_for};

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
    // Overview, Workflow, Basics and Team only, until the switch shows the rest.
    assert!(cx.debug_bounds("companies-overview").is_some());
    assert!(cx.debug_bounds("companies-tab-3").is_some());
    assert!(cx.debug_bounds("companies-tab-4").is_none());
    click(cx, "companies-tab-3");
    assert!(cx.debug_bounds("companies-role-0").is_some());
    click(cx, "companies-advanced-toggle");
    click(cx, "companies-tab-5");
    assert!(cx.debug_bounds("companies-budget-soft").is_some());
    // Hiding the advanced settings again leaves their tab for the overview.
    click(cx, "companies-advanced-toggle");
    assert!(cx.debug_bounds("companies-tab-4").is_none());
    assert!(cx.debug_bounds("companies-budget-soft").is_none());
    assert!(cx.debug_bounds("companies-overview").is_some());
}

#[gpui::test]
fn switches_the_file_used_to_hold_are_on_their_tabs(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shop.toml");
    std::fs::write(&file, "name = \"Shop\"\n").unwrap();
    std::fs::write(dir.path().join("company.json"), "{\"company\":\"shop\"}").unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    let read = || std::fs::read_to_string(&file).unwrap();
    page.update(cx, |page, cx| page.open_tab(Tab::Rules, cx));
    draw(cx);
    click(cx, "companies-review-gate-toggle");
    cx.run_until_parked();
    assert!(read().contains("review_gate = true"), "{}", read());
    page.update(cx, |page, cx| page.open_tab(Tab::Automation, cx));
    draw(cx);
    assert!(cx.debug_bounds("companies-assistant-model").is_none());
    click(cx, "companies-assistant-toggle");
    cx.run_until_parked();
    draw(cx);
    assert!(
        read().contains("[assistant]") && read().contains("enabled = true"),
        "{}",
        read()
    );
    assert!(cx.debug_bounds("companies-assistant-model").is_some());
}

#[test]
fn a_helper_model_must_be_a_model_name() {
    let company = Company::default();
    assert_eq!(
        edit_for(&Field::AssistantModel, "", &company),
        Some(Edit::AssistantModel(None))
    );
    assert_eq!(
        edit_for(&Field::AssistantModel, "sonnet", &company),
        Some(Edit::AssistantModel(Some("sonnet".into())))
    );
    assert_eq!(
        edit_for(&Field::AssistantModel, "bad model; rm", &company),
        None
    );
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

#[gpui::test]
fn a_members_persona_shows_its_role_text(cx: &mut TestAppContext) {
    let persona = crate::personas::all()[0].id;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("shop.toml"),
        format!(
            "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n[[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\npersona = \"{persona}\"\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.path().join("company.json"), "{\"company\":\"shop\"}").unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    page.update(cx, |page, cx| page.open_tab(Tab::Team, cx));
    draw(cx);
    assert!(cx.debug_bounds("companies-member-persona-body").is_none());
    click(cx, "companies-member-persona-text-0");
    assert!(cx.debug_bounds("companies-member-persona-body").is_some());
    click(cx, "companies-member-persona-text-0");
    assert!(cx.debug_bounds("companies-member-persona-body").is_none());
}

#[gpui::test]
fn the_overview_charts_who_is_doing_what(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("shop.toml"),
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n\
         [[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n\
         [[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"lead\"\nreports_to = \"ada\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("company.json"), "{\"company\":\"shop\"}").unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (_page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    draw(cx);
    // Every member is a card of the chart, the manager first; with no
    // open runs both are free.
    for selector in [
        "companies-activity",
        "companies-activity-0",
        "companies-activity-1",
        "companies-activity-state-0",
        "companies-activity-state-1",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
    let manager = cx.debug_bounds("companies-activity-0").unwrap();
    let report = cx.debug_bounds("companies-activity-1").unwrap();
    assert!(report.top() > manager.top(), "the report is drawn below");
}
