//! The Overview's reports: the flow of runs by stage and the members
//! compared on spend and merges, each bar as long as its share.
use super::companies::company_page;
use super::*;
use crate::{
    company::{self, Companies},
    ledger::{OpenRun, ReviewState, RunMeta, StoredMeta},
};

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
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

fn width(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"))
        .size
        .width
}

#[gpui::test]
fn reports_compare_stages_and_members(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("shop.toml"),
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n\
         [[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n\
         [[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"lead\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("company.json"), "{\"company\":\"shop\"}").unwrap();
    cx.update(|cx| cx.set_global(Companies::fixture_in(dir.path())));
    let (page, cx) = company_page(cx);
    cx.simulate_resize(size(px(1200.), px(3000.)));
    // Before the first read there is nothing to report.
    draw(cx);
    assert!(cx.debug_bounds("companies-report-flow").is_none());
    page.update(cx, |page, cx| {
        let shop = company::active(cx);
        page.show_ledger(
            &shop,
            vec![
                run("ada", "ada-1", ReviewState::NeedsReview),
                run("bob", "bob-1", ReviewState::Approved),
            ],
            vec![("ada".into(), 3.), ("bob".into(), 1.)],
            vec![("bob".into(), 2)],
            vec![run("bob", "bob-0", ReviewState::Merged)],
        );
    });
    draw(cx);
    for selector in [
        "companies-report-flow",
        "companies-report-spend",
        "companies-report-merged",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
    // A row per stage, in the board's order.
    let flow = [
        "companies-report-flow-0",
        "companies-report-flow-1",
        "companies-report-flow-2",
        "companies-report-flow-3",
        "companies-report-flow-4",
        "companies-report-flow-5",
        "companies-report-flow-6",
        "companies-report-flow-7",
        "companies-report-flow-8",
    ];
    let rows = company::Stage::ALL.len();
    for (row, selector) in flow.into_iter().enumerate() {
        assert_eq!(
            cx.debug_bounds(selector).is_some(),
            row < rows,
            "{selector}"
        );
    }
    // Ada spent most, so she is listed first; both rows are as wide.
    assert_eq!(
        width(cx, "companies-report-spend-0"),
        width(cx, "companies-report-spend-1")
    );
    // Only Bob merged anything this week.
    assert!(cx.debug_bounds("companies-report-merged-0").is_some());
    assert!(cx.debug_bounds("companies-report-merged-1").is_none());
}
