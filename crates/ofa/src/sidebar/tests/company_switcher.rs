use super::layout_tests::{fixture_window, full_draw, snapshot};
use crate::company::{Companies, Company};
use gpui::{TestAppContext, px, size};
use std::sync::Arc;

fn company(slug: &str) -> Company {
    Company {
        name: slug.to_uppercase(),
        slug: slug.into(),
        ..Company::default()
    }
}

/// Draws a fixture window and reports which of `selectors` rendered.
fn rendered(cx: &mut TestAppContext, selectors: &[&'static str]) -> Vec<bool> {
    let (_, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.snapshot = Some(Arc::new(snapshot(3)));
        view
    });
    cx.simulate_resize(size(px(800.), px(700.)));
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    selectors
        .iter()
        .map(|selector| cx.debug_bounds(selector).is_some())
        .collect()
}

#[gpui::test]
fn no_switcher_without_companies(cx: &mut TestAppContext) {
    assert_eq!(
        rendered(cx, &["header-spaces", "company-switcher"]),
        [true, false]
    );
}

#[gpui::test]
fn the_switcher_shows_once_a_company_exists(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Companies::fixture(vec![company("shop")], Some("shop"))));
    // No spend is known per company, so no budget warning shows.
    assert_eq!(
        rendered(cx, &["company-switcher", "company-budget-chip"]),
        [true, false]
    );
}
