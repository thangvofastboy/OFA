use super::*;
use crate::menu::Page;

#[gpui::test]
fn message_send_asks_first_and_refuses_what_cannot_be_sent(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            connected(view);
            let caller = caller(Some("w0"));
            let ask = |view: &mut HerdrWindow,
                       to: &str,
                       text: &str,
                       window: &mut gpui::Window,
                       cx: &mut gpui::Context<HerdrWindow>| {
                super::super::message::ask(view, &caller, to, text, window, cx)
            };
            assert_eq!(
                error_code(&ask(view, "nope", "hi", window, cx)),
                Some(ErrorCode::NotFound)
            );
            assert_eq!(
                error_code(&ask(view, "p0", "  ", window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            assert_eq!(view.menu.page, None, "a refusal opens no dialog");

            assert!(matches!(
                ask(view, "p0", "run the tests", window, cx),
                Response::Done { .. }
            ));
            assert_eq!(view.menu.page, Some(Page::AgentMessage));
            assert_eq!(
                error_code(&ask(view, "p1", "again", window, cx)),
                Some(ErrorCode::WindowBusy)
            );

            // The fixture has no daemon connection, so confirming fails and
            // the question stays up with the reason.
            view.confirm_agent_message(window, cx);
            assert_eq!(view.menu.page, Some(Page::AgentMessage));
            assert!(view.menu.agent_message.as_ref().unwrap().error.is_some());
        })
    });
}
