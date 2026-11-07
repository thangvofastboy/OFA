// Not a glob: the parent's imports would bring in GPUI's `test` macro.
use super::{Error, Job, Kind};
use crate::sidebar::layout_tests::{fixture_window, snapshot};
use gpui::TestAppContext;
use std::{collections::BTreeMap, sync::Arc};

fn job(endpoint: (u64, u64)) -> Job {
    Job {
        kind: Kind::Database,
        endpoint,
        endpoint_id: String::new(),
        boot: String::new(),
        request: "r1".into(),
        line: "true",
    }
}

#[gpui::test]
fn one_tab_opens_at_a_time(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, _| {
        view.tool_tab = Some(job((0, 0)));
        let refused = view.open_command_tab(Kind::Database, "db", BTreeMap::new(), "true");
        assert!(
            matches!(refused, Err(crate::Error::ToolTab(Error::Busy))),
            "{refused:?}"
        );
    });
}

#[gpui::test]
fn a_tab_needs_a_connection_and_a_focused_workspace(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, _| {
        view.live.snapshot = None;
        let offline = view.open_command_tab(Kind::Database, "db", BTreeMap::new(), "true");
        assert!(
            matches!(offline, Err(crate::Error::NotConnected)),
            "{offline:?}"
        );

        let mut unfocused = snapshot(1);
        unfocused.focused_workspace_id = None;
        view.live.snapshot = Some(Arc::new(unfocused));
        let nowhere = view.open_command_tab(Kind::Database, "db", BTreeMap::new(), "true");
        assert!(
            matches!(nowhere, Err(crate::Error::ToolTab(Error::NoWorkspace))),
            "{nowhere:?}"
        );
        assert!(view.tool_tab.is_none(), "a refused tab leaves no job");
    });
}

/// A job begun under another connection is dropped, typing nothing, and the
/// user is told.
#[gpui::test]
fn a_job_from_a_replaced_connection_is_dropped(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.tool_tab = Some(job((u64::MAX, u64::MAX)));
        view.poll_tool_tab(cx);
        assert!(view.tool_tab.is_none());
        assert!(view.flash.is_some());
    });
}
