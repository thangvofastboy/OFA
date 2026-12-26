//! `ofa grid`: the agents grid of the caller's workspace.
use super::windows::{queued, socket_dir};
use super::*;

fn open_grid(cx: &mut VisualTestContext, server: &socket::Server) -> (u64, String) {
    let (call, incoming, waiting) = queued(server, TabOp::Grid, Caller::default());
    let mut watches = Watches::default();
    cx.cx.update(|cx| serve(call, incoming, &mut watches, cx));
    let Response::Tab {
        reply: Reply::Opened { id, workspace },
    } = waiting.join().unwrap().unwrap()
    else {
        panic!("not opened");
    };
    (id, workspace)
}

#[gpui::test]
fn the_grid_opens_once_in_the_shown_workspace(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    let directory = socket_dir();
    let server = socket::Server::bind(&directory.path().join("control.sock")).unwrap();
    let (id, workspace) = open_grid(cx, &server);
    assert_eq!(workspace, "w0");
    cx.cx.update(|cx| {
        let tab = cx.global::<Store>().get(TabId::from(id)).cloned().unwrap();
        assert_eq!(tab.location, Some(Location::Agents));
    });
    view.read_with(cx, |view, _| {
        assert!(view.agents_grid.pages.contains_key(&TabId::from(id)));
    });
    // A second request brings the same tab forward.
    let (again, _) = open_grid(cx, &server);
    assert_eq!(again, id);
    cx.cx.update(|cx| {
        let grids = cx
            .global::<Store>()
            .tabs()
            .filter(|tab| matches!(tab.location, Some(Location::Agents)))
            .count();
        assert_eq!(grids, 1);
    });
}
