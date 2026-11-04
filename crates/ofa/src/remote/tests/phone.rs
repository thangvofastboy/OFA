use serde_json::json;

#[gpui::test]
fn the_phones_views_of_the_autopilot_are_empty_before_anything_is_queued(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        // Without an autopilot there is nothing waiting and nothing to decide.
        assert_eq!(crate::autopilot::queue(cx), json!({ "items": [] }));
        let overview = crate::autopilot::overview(cx);
        assert_eq!(overview["waiting"], 0);
        assert_eq!(overview["mode"], "off");
        assert_eq!(
            crate::autopilot::agents(cx),
            json!({ "workspaces": [], "tabs": [], "agents": [] })
        );
        let refused = crate::autopilot::decide_waiting(&[1, 2], false, cx).unwrap_err();
        assert!(refused.contains("None of those proposals"), "{refused}");
        assert!(crate::autopilot::decide_waiting(&[1], true, cx).is_err());
    });
}

#[gpui::test]
fn the_emergency_stop_needs_the_ledger_and_then_reports(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        assert!(crate::autopilot::stop(cx).is_err());
        let dir = tempfile::tempdir().unwrap();
        cx.set_global(crate::autopilot::Autopilot::new(
            dir.path().join("ledger.sqlite3"),
        ));
        let stopped = crate::autopilot::stop(cx).unwrap();
        assert!(
            stopped["message"]
                .as_str()
                .unwrap()
                .contains("waiting proposals cleared"),
            "{stopped}"
        );
    });
}
