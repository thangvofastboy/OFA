use super::*;
use crate::{
    discord::{Discord, install_idle_bridge},
    menu::Page,
    sidebar::layout_tests::full_draw,
};
use gpui::{Modifiers, VisualTestContext};

fn open_question(cx: &mut VisualTestContext, view: &gpui::Entity<HerdrWindow>) {
    cx.update(|window, cx| {
        install_idle_bridge(cx);
        view.update(cx, |view, cx| {
            connected(view);
            let caller = Caller {
                pane_id: Some("p0".into()),
                ..caller(Some("w0"))
            };
            let response =
                super::super::discord::link(view, &caller, "123456789012345678", window, cx);
            assert!(matches!(response, Response::Done { .. }));
        })
    });
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
}

fn linked(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.default_global::<Discord>().links.len())
}

fn window(cx: &mut gpui::TestAppContext) -> (gpui::Entity<HerdrWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        let view = fixture_window(window, cx);
        view.focus.focus(window, cx);
        view
    })
}

/// The agent chose when the question opened, so a press of Enter meant for
/// the terminal must not answer it; only a click on Yes links.
#[gpui::test]
fn enter_does_not_confirm_the_link_but_a_click_on_yes_does(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open_question(cx, &view);
    cx.simulate_keystrokes("enter");
    assert_eq!(
        view.read_with(cx, |view, _| view.menu.page),
        Some(Page::DiscordLink)
    );
    assert_eq!(linked(cx), 0);

    let yes = cx.debug_bounds("discord-link-yes").unwrap();
    cx.simulate_click(yes.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(linked(cx), 1);
    assert_eq!(view.read_with(cx, |view, _| view.menu.page), None);
}

#[gpui::test]
fn escape_dismisses_the_question_without_linking(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open_question(cx, &view);
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |view, _| view.menu.page), None);
    assert_eq!(linked(cx), 0);
}
