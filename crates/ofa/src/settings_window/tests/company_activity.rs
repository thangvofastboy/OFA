//! The activity chart's cards: their numbers, Give work on the active
//! company's free members, and a click that shows the member's work.
use super::companies::company_page;
use super::*;
use crate::{
    company::{self, Companies},
    ledger::{OpenRun, ReviewState, RunMeta, StoredMeta},
};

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

fn open_run(member: &str, branch: &str) -> OpenRun {
    OpenRun {
        run: branch.into(),
        stored: StoredMeta {
            repo: uuid::Uuid::nil(),
            meta: RunMeta {
                branch: Some(branch.into()),
                company: Some("shop".into()),
                member_id: Some(member.into()),
                ..RunMeta::default()
            },
            review: ReviewState::NeedsReview,
        },
        started: Some(chrono::Utc::now() - chrono::Duration::minutes(90)),
    }
}

fn shop(dir: &std::path::Path, chosen: &str) {
    std::fs::write(
        dir.join("shop.toml"),
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n\
         [[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n\
         [[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"lead\"\nreports_to = \"ada\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("lab.toml"), "name = \"Lab\"\n").unwrap();
    std::fs::write(
        dir.join("company.json"),
        format!("{{\"company\":\"{chosen}\"}}"),
    )
    .unwrap();
}

#[gpui::test]
fn cards_show_numbers_and_offer_work_to_free_members(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), "shop");
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    page.update(cx, |page, cx| {
        let shop = company::active(cx);
        page.show_ledger(
            &shop,
            vec![open_run("bob", "bob-1")],
            vec![("bob".into(), 1.5)],
            vec![("ada".into(), 3)],
            Vec::new(),
        );
    });
    draw(cx);
    // Ada is free with three runs merged: one line of numbers and Give work.
    assert!(cx.debug_bounds("companies-activity-detail-0-0").is_some());
    assert!(cx.debug_bounds("companies-activity-give-0").is_some());
    // Bob's run waits for review: its branch, then his numbers; no Give work.
    assert!(cx.debug_bounds("companies-activity-detail-1-1").is_some());
    assert!(cx.debug_bounds("companies-activity-give-1").is_none());
    // Without a main window, Give work and a click on a card say so.
    click(cx, "companies-activity-give-0");
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert_eq!(page.shown_error(), Some("No ofa window is open"));
    });
    click(cx, "companies-activity-open-1");
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert_eq!(page.shown_error(), Some("No ofa window is open"));
    });
}

#[gpui::test]
fn another_companys_members_are_not_offered_work(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    shop(dir.path(), "lab");
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (_page, cx) = company_page(cx);
    cx.simulate_resize(size(px(960.), px(3000.)));
    draw(cx);
    let index = cx.update(|_, cx| {
        company::all(cx)
            .iter()
            .position(|entry| entry.slug == "shop")
            .unwrap()
    });
    click(
        cx,
        [
            "companies-select-0",
            "companies-select-1",
            "companies-select-2",
        ][index],
    );
    assert!(cx.debug_bounds("companies-activity-0").is_some());
    assert!(cx.debug_bounds("companies-activity-give-0").is_none());
}
