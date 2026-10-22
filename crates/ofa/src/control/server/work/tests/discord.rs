use super::*;

#[gpui::test]
fn link_needs_a_running_bridge_an_agent_pane_and_a_channel_id(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            connected(view);
            let run =
                |view: &HerdrWindow, pane: Option<&str>, channel: Option<&str>, cx: &mut App| {
                    let caller = Caller {
                        pane_id: pane.map(str::to_owned),
                        ..caller(Some("w0"))
                    };
                    super::super::discord::run(view, &caller, channel, cx)
                };
            // No pane: nothing says which tab is meant.
            assert_eq!(
                error_code(&run(view, None, Some("123456789012345678"), cx)),
                Some(ErrorCode::InvalidRequest)
            );
            // Not a channel id.
            assert_eq!(
                error_code(&run(view, Some("p0"), Some("../etc"), cx)),
                Some(ErrorCode::InvalidRequest)
            );
            // A valid request, but the link is off in tests: no bridge runs.
            assert_eq!(
                error_code(&run(view, Some("p0"), Some("123456789012345678"), cx)),
                Some(ErrorCode::InvalidRequest)
            );
            // Unlinking a tab that was never linked says so, without failing.
            assert!(matches!(
                run(view, Some("p0"), None, cx),
                Response::Done { .. }
            ));
        })
    });
}
