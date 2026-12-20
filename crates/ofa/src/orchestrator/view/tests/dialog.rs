//! The dispatch dialog fits short windows and large text by scrolling.
use super::*;
use crate::orchestrator::{
    Request, Timing,
    view::{Look, OrchestratorView},
};
use gpui::{TestAppContext, px, size};
use std::sync::Arc;

#[gpui::test]
fn the_dispatch_dialog_stays_within_a_short_window(cx: &mut TestAppContext) {
    let card = dispatch_card_bounds(cx, size(px(640.), px(400.)), "orchestrator-overlay-card");
    assert!(
        card.top() >= px(0.) && card.bottom() <= px(400.),
        "{card:?}"
    );
}

#[gpui::test]
fn the_dispatch_dialog_narrows_with_its_tab(cx: &mut TestAppContext) {
    let card = dispatch_card_bounds(cx, size(px(420.), px(700.)), "orchestrator-dialog-card");
    assert!(
        card.left() >= px(0.) && card.right() <= px(420.),
        "{card:?}"
    );
}

#[gpui::test]
fn the_dispatch_dialog_keeps_its_width_in_a_wide_tab(cx: &mut TestAppContext) {
    let card = dispatch_card_bounds(cx, size(px(1000.), px(700.)), "orchestrator-dialog-card");
    assert_eq!(card.size.width, px(600.), "{card:?}");
}

fn dispatch_card_bounds(
    cx: &mut TestAppContext,
    window: gpui::Size<gpui::Pixels>,
    selector: &'static str,
) -> gpui::Bounds<gpui::Pixels> {
    let dir = tempfile::tempdir().unwrap();
    let request = Request {
        target: herdr_client::ConnectTarget::Local,
        checkout: dir.path().to_string_lossy().into_owned(),
        workspace_id: "w1".into(),
        token: None,
        data_root: Some(dir.path().join("data")),
        tracker_rules: Vec::new(),
        timing: Timing::default(),
    };
    let config = crate::config::Config::default();
    let mut ui = config.ui.clone();
    ui.size = 48.;
    let look = Look {
        theme: crate::config::Theme::default(),
        ui,
        mono: config.terminal.clone(),
    };
    let (view, cx) = cx.add_window_view(|_, cx| OrchestratorView::new(request, look, cx));
    cx.simulate_resize(window);
    let issue = item(Provider::Github, "377", "Icons", "2026-10-04T00:00:00Z");
    let key = issue.key.canonical();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![issue]);
            view.refresh_rows();
            view.open_dispatch(key, window, cx);
        })
    });
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("the dialog's card"))
}
