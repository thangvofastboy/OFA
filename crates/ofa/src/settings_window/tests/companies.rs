use super::*;
use crate::company::{self, BudgetField, Companies, Company, Edit};
use crate::settings_window::pages::CompaniesPage;
use pages::companies::{Field, Tab, edit_for};

/// The Companies page on its own in a window, as the Companies tab shows it.
pub(super) fn company_page(
    cx: &mut TestAppContext,
) -> (Entity<CompaniesPage>, &mut VisualTestContext) {
    cx.add_window_view(|_, _| CompaniesPage::new(Theme::default(), Config::default().ui))
}

fn shop() -> Company {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.toml");
    std::fs::write(
        &path,
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\nname = \"Lead\"\n[[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n[[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"lead\"\nreports_to = \"ada\"\n[repos.\"~/src/shop\"]\n",
    )
    .unwrap();
    company::load_file(&path).unwrap()
}

#[gpui::test]
fn the_page_shows_the_chosen_company(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Companies::fixture(vec![shop()], Some("shop"))));
    let (page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(4000.)));
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx))
    };
    let shown = |cx: &mut VisualTestContext, selectors: &[&'static str]| {
        for selector in selectors {
            assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
        }
    };
    // The overview opens first; each tab's settings wait for their tab.
    draw(cx);
    shown(cx, &["companies-overview", "companies-overview-team"]);
    assert!(cx.debug_bounds("companies-name").is_none());
    page.update(cx, |page, cx| page.open_tab(Tab::Basics, cx));
    draw(cx);
    shown(
        cx,
        &[
            "companies-list",
            "companies-new",
            "companies-company-default",
            "companies-company-shop",
            "companies-tabs",
            "companies-name",
            "companies-repo-0",
        ],
    );
    assert!(cx.debug_bounds("companies-role-0").is_none());
    for (tab, selectors) in [
        (
            Tab::Team,
            &["companies-role-0", "companies-member-1", "companies-org-1"][..],
        ),
        (
            Tab::Rules,
            &[
                "companies-budget-soft",
                "companies-perm-scope",
                "companies-perm-merge",
                "companies-perm-merge-1",
            ][..],
        ),
    ] {
        page.update(cx, |page, cx| page.open_tab(tab, cx));
        draw(cx);
        shown(cx, selectors);
    }
}

#[gpui::test]
fn the_default_company_shows_its_levels_read_only(cx: &mut TestAppContext) {
    let (_page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("companies-matrix").is_some());
    assert!(cx.debug_bounds("companies-perm-dispatch").is_some());
    assert!(cx.debug_bounds("companies-name").is_none());
}

#[test]
fn typed_text_becomes_typed_edits() {
    let company = shop();
    assert_eq!(
        edit_for(&Field::BudgetAmount(BudgetField::Soft), "$12.5", &company),
        Some(Edit::Budget {
            field: BudgetField::Soft,
            amount: Some(12.5),
        })
    );
    assert_eq!(
        edit_for(&Field::BudgetAmount(BudgetField::Hard), "", &company),
        Some(Edit::Budget {
            field: BudgetField::Hard,
            amount: None,
        })
    );
    assert_eq!(
        edit_for(&Field::BudgetAmount(BudgetField::Hard), "-3", &company),
        None
    );
    assert_eq!(edit_for(&Field::Name, "  ", &company), None);
    assert_eq!(
        edit_for(&Field::NewRole, "Lead", &company),
        Some(Edit::AddRole {
            id: "lead-2".into(),
            name: "Lead".into(),
        })
    );
    assert_eq!(
        edit_for(&Field::NewMember, "Cy Young", &company),
        Some(Edit::AddMember {
            id: "cy-young".into(),
            name: "Cy Young".into(),
            role: "lead".into(),
        })
    );
    assert_eq!(
        edit_for(
            &Field::RepoProtected("~/src/shop".into()),
            "main, release/*",
            &company
        ),
        Some(Edit::RepoProtected {
            repo: "~/src/shop".into(),
            globs: vec!["main".into(), "release/*".into()],
        })
    );
    assert_eq!(edit_for(&Field::NewCompany, "Acme", &company), None);
}
