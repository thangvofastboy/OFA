//! The app interface's status bar: its buttons are pills that stop short of
//! the bar's edges, and neither it nor the header changes height.
use super::*;
use crate::config::Interface;
use gpui::{px, size};

fn bounds(
    interface: Interface,
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::Bounds<gpui::Pixels>,
    gpui::Bounds<gpui::Pixels>,
    gpui::Bounds<gpui::Pixels>,
) {
    let (_view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = crate::titlebar::tests::header_window(window, cx);
        view.config.interface = interface;
        view
    });
    cx.simulate_resize(size(px(1200.), px(600.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (
        cx.debug_bounds("titlebar").unwrap(),
        cx.debug_bounds("connection-status").unwrap(),
        cx.debug_bounds("status-theme").unwrap(),
    )
}

#[gpui::test]
fn app_status_buttons_are_pills_inside_the_bar(cx: &mut gpui::TestAppContext) {
    let (header, bar, _) = bounds(Interface::Terminal, cx);
    let (app_header, app_bar, pill) = bounds(Interface::App, cx);
    assert_eq!(
        app_header.size.height, header.size.height,
        "the header keeps its height"
    );
    assert_eq!(
        app_bar.size.height, bar.size.height,
        "the bar keeps its height"
    );
    let inset = px(crate::window::app_chrome::PILL_INSET);
    assert_eq!(pill.top() - app_bar.top(), inset, "room above");
    assert_eq!(app_bar.bottom() - pill.bottom(), inset, "room below");
}

/// The sidebar's header row and the terminal under the tab row beside it.
fn merged_row(
    interface: Interface,
    cx: &mut gpui::TestAppContext,
) -> (gpui::Bounds<gpui::Pixels>, gpui::Bounds<gpui::Pixels>) {
    let (_view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = fixture_window(window, cx);
        view.config.interface = interface;
        view
    });
    cx.simulate_resize(size(px(1200.), px(600.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (
        cx.debug_bounds("sidebar-titlebar").unwrap(),
        cx.debug_bounds("terminal").unwrap(),
    )
}

#[gpui::test]
fn the_hairline_under_the_tab_row_takes_no_room(cx: &mut gpui::TestAppContext) {
    let terminal = merged_row(Interface::Terminal, cx);
    assert_eq!(merged_row(Interface::App, cx), terminal);
}
