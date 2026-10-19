use super::*;

#[gpui::test]
fn retry_refuses_what_it_cannot_open_and_names_runs_nobody_lists(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            connected(view);
            let open = |view: &mut HerdrWindow,
                        run: &str,
                        note: &str,
                        window: &mut gpui::Window,
                        cx: &mut gpui::Context<HerdrWindow>| {
                super::super::retry::open(view, run, note, window, cx)
            };
            assert_eq!(
                error_code(&open(view, " ", "", window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            assert_eq!(
                error_code(&open(view, "r1", &"x".repeat(5000), window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            assert_eq!(
                error_code(&open(view, "r1", "note", window, cx)),
                Some(ErrorCode::NotFound),
                "no orchestrator lists it"
            );
        })
    });
}
