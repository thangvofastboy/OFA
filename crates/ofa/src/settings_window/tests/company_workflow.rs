//! The Workflow tab: a column per stage, a card per run, and the picked
//! run's steps and timeline under the board.
use super::companies::company_page;
use super::*;
use crate::{
    company::{self, Companies},
    ledger::{OpenRun, ReviewState, RunMeta, StoredMeta},
};
use pages::companies::Tab;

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

fn run(member: &str, branch: &str, review: ReviewState) -> OpenRun {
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
            review,
        },
        started: Some(chrono::Utc::now() - chrono::Duration::minutes(30)),
    }
}

#[gpui::test]
fn runs_sit_in_the_column_of_their_stage(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("shop.toml"),
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n\
         [[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n\
         [[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"lead\"\n\
         [[agents]]\nid = \"cy\"\nname = \"Cy\"\nrole = \"lead\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("company.json"), "{\"company\":\"shop\"}").unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (page, cx) = company_page(cx);
    cx.simulate_resize(size(px(1600.), px(3000.)));
    page.update(cx, |page, cx| {
        let shop = company::active(cx);
        page.show_ledger(
            &shop,
            vec![
                run("ada", "ada-1", ReviewState::NeedsReview),
                run("bob", "bob-1", ReviewState::Approved),
            ],
            Vec::new(),
            Vec::new(),
            vec![run("ada", "ada-0", ReviewState::Merged)],
        );
        page.open_tab(Tab::Workflow, cx);
    });
    draw(cx);
    for column in 0..company::Stage::ALL.len() {
        let selector = [
            "companies-workflow-column-0",
            "companies-workflow-column-1",
            "companies-workflow-column-2",
            "companies-workflow-column-3",
            "companies-workflow-column-4",
            "companies-workflow-column-5",
            "companies-workflow-column-6",
        ][column];
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
    // In review, to merge, then done: left to right.
    let review = cx.debug_bounds("companies-workflow-card-0").unwrap();
    let merge = cx.debug_bounds("companies-workflow-card-1").unwrap();
    let done = cx.debug_bounds("companies-workflow-card-2").unwrap();
    assert!(review.left() < merge.left() && merge.left() < done.left());
    // Cy has nothing open, and is offered work.
    assert!(cx.debug_bounds("companies-workflow-give-2").is_some());
    assert!(cx.debug_bounds("companies-workflow-give-0").is_none());
    // A click shows the run's steps and timeline; another hides them.
    assert!(cx.debug_bounds("companies-workflow-details").is_none());
    click(cx, "companies-workflow-card-0");
    for selector in [
        "companies-workflow-details",
        "companies-workflow-steps",
        "companies-workflow-timeline",
        "companies-workflow-open",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
    click(cx, "companies-workflow-card-0");
    assert!(cx.debug_bounds("companies-workflow-details").is_none());
    click(cx, "companies-workflow-card-2");
    click(cx, "companies-workflow-close");
    assert!(cx.debug_bounds("companies-workflow-details").is_none());
}
