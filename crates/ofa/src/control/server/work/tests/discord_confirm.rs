use super::*;
use crate::{
    discord::{Discord, Link, install_idle_bridge},
    menu::Page,
};
use gpui::{Context, Window};

const CHANNEL: &str = "123456789012345678";

fn link(
    view: &mut HerdrWindow,
    channel: &str,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let caller = Caller {
        pane_id: Some("p0".into()),
        ..caller(Some("w0"))
    };
    super::super::discord::link(view, &caller, channel, window, cx)
}

fn links(cx: &mut Context<HerdrWindow>) -> Vec<Link> {
    cx.default_global::<Discord>().links.clone()
}

#[gpui::test]
fn linking_only_asks_and_the_link_exists_once_the_user_confirms(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        install_idle_bridge(cx);
        view.update(cx, |view, cx| {
            connected(view);
            assert!(matches!(
                link(view, CHANNEL, window, cx),
                Response::Done { .. }
            ));
            assert_eq!(view.menu.page, Some(Page::DiscordLink));
            assert!(links(cx).is_empty(), "the request alone links nothing");

            // Another request while the question is up is refused, and the
            // question stays about the first channel.
            assert_eq!(
                error_code(&link(view, "987654321098765432", window, cx)),
                Some(ErrorCode::WindowBusy)
            );

            view.confirm_discord_link(window, cx);
            assert_eq!(view.menu.page, None, "confirming closes the question");
            let linked = links(cx);
            assert_eq!(linked.len(), 1);
            assert_eq!(linked[0].channel, CHANNEL);
            assert_eq!(linked[0].tab, "t0");
        })
    });
}

#[gpui::test]
fn declining_or_dismissing_the_question_links_nothing(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        install_idle_bridge(cx);
        view.update(cx, |view, cx| {
            connected(view);
            assert!(matches!(
                link(view, CHANNEL, window, cx),
                Response::Done { .. }
            ));
            view.dismiss_menu(window, cx);
            assert_eq!(view.menu.page, None);
            assert!(links(cx).is_empty());
            // Confirming a question that is gone does nothing.
            view.confirm_discord_link(window, cx);
            assert!(links(cx).is_empty());
        })
    });
}

#[gpui::test]
fn a_question_about_a_vanished_session_stays_open_without_linking(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        install_idle_bridge(cx);
        view.update(cx, |view, cx| {
            connected(view);
            assert!(matches!(
                link(view, CHANNEL, window, cx),
                Response::Done { .. }
            ));
            // The daemon restarted while the question was open: its boot ID
            // changed, so the tab the question names may be another tab now.
            std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap()).boot_id =
                "another-boot".into();
            view.confirm_discord_link(window, cx);
            assert_eq!(view.menu.page, Some(Page::DiscordLink));
            assert!(links(cx).is_empty());
        })
    });
}
