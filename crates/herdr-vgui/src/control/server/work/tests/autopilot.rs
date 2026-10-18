use super::*;

#[gpui::test]
fn autopilot_stop_answers_at_once_without_a_window(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        // Without the app's ledger there is no autopilot to stop.
        let response = super::super::autopilot::stop(cx);
        assert_eq!(error_code(&response), Some(ErrorCode::Unsupported));
        let dir = tempfile::tempdir().unwrap();
        cx.set_global(crate::autopilot::Autopilot::new(
            dir.path().join("ledger.sqlite3"),
        ));
        match super::super::autopilot::stop(cx) {
            Response::Done { message } => {
                assert!(message.contains("waiting proposals cleared"), "{message}");
            }
            other => panic!("expected done, got {other:?}"),
        }
    });
}

#[test]
fn the_stop_names_the_companies_it_stopped() {
    let stopped = crate::autopilot::Stopped {
        companies: vec!["lab".into(), "shop".into()],
        cleared: 3,
    };
    assert_eq!(
        super::super::autopilot::message(&stopped),
        "Autopilot stopped for lab, shop; 3 waiting proposals cleared"
    );
}
