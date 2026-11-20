use super::*;

#[gpui::test]
fn link_needs_a_running_bridge_an_agent_pane_and_a_channel_id(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            connected(view);
            let link = |view: &mut HerdrWindow,
                        pane: Option<&str>,
                        channel: &str,
                        window: &mut gpui::Window,
                        cx: &mut gpui::Context<HerdrWindow>| {
                let caller = Caller {
                    pane_id: pane.map(str::to_owned),
                    ..caller(Some("w0"))
                };
                super::super::discord::link(view, &caller, channel, window, cx)
            };
            // No pane: nothing says which tab is meant.
            assert_eq!(
                error_code(&link(view, None, "123456789012345678", window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            // Not a channel id.
            assert_eq!(
                error_code(&link(view, Some("p0"), "../etc", window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            // A valid request, but the link is off in tests: no bridge runs.
            assert_eq!(
                error_code(&link(view, Some("p0"), "123456789012345678", window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            assert_eq!(view.menu.page, None, "a refusal opens no dialog");
            // Unlinking a tab that was never linked says so, without failing.
            let caller = Caller {
                pane_id: Some("p0".into()),
                ..caller(Some("w0"))
            };
            assert!(matches!(
                super::super::discord::unlink(view, &caller, cx),
                Response::Done { .. }
            ));
        })
    });
}
