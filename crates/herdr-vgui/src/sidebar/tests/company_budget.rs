//! The switcher's budget chip follows the active company's spend: amber
//! past the soft budget, red at the hard one.
use super::layout_tests::{fixture_window, full_draw, snapshot};
use crate::company::{Companies, Company, Spend};
use gpui::{TestAppContext, px, size};
use std::sync::Arc;

const CHIPS: [&str; 2] = ["company-budget-chip", "company-budget-chip-hard"];

fn shop() -> Company {
    let mut company = Company {
        name: "Shop".into(),
        slug: "shop".into(),
        ..Company::default()
    };
    company.budgets.soft_usd = Some(50.);
    company.budgets.hard_usd = Some(100.);
    company
}

fn chips(cx: &mut TestAppContext, spend: Option<f64>) -> Vec<bool> {
    cx.update(|cx| {
        cx.set_global(Companies::fixture(vec![shop()], Some("shop")));
        cx.set_global(Spend::fixture(
            spend.map(|spend| ("shop".to_owned(), spend)),
        ));
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.snapshot = Some(Arc::new(snapshot(3)));
        view
    });
    cx.simulate_resize(size(px(800.), px(700.)));
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    CHIPS
        .iter()
        .map(|selector| cx.debug_bounds(selector).is_some())
        .collect()
}

#[gpui::test]
fn no_chip_within_budget_or_unknown(cx: &mut TestAppContext) {
    assert_eq!(chips(cx, Some(10.)), [false, false]);
    assert_eq!(chips(cx, None), [false, false]);
}

#[gpui::test]
fn amber_past_the_soft_budget(cx: &mut TestAppContext) {
    assert_eq!(chips(cx, Some(60.)), [true, false]);
}

#[gpui::test]
fn red_at_the_hard_budget(cx: &mut TestAppContext) {
    assert_eq!(chips(cx, Some(100.)), [false, true]);
}
