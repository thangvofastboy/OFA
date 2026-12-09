#![allow(clippy::unwrap_used)]

use super::{
    Page, WorkspaceAction,
    worktree_source::{Pending, Tab, item_request, pick_request},
};
use crate::{
    HerdrWindow,
    repo_items::{Branch, Item, Kind, Origin},
    sidebar,
};
use gpui::{Entity, VisualTestContext};

mod background_create;
mod base_picker;
mod branch_first;
mod branch_follows_name;
mod branch_only;
mod dialog_entry;
mod github_listings;
mod local_listings;
mod name_field;
mod open_remove_shortcuts;

fn origin() -> Origin {
    Origin {
        owner: "penso".into(),
        repo: "ofa".into(),
    }
}

fn items() -> Vec<Item> {
    vec![
        Item {
            kind: Kind::PullRequest,
            number: 48,
            title: "Centre the worktree dialog".into(),
            url: "https://github.com/thangvofastboy/OFA/pull/48".into(),
            author: "penso".into(),
            head: Some("worktree/rapid-forest".into()),
            fork_owner: None,
            draft: false,
        },
        Item {
            kind: Kind::PullRequest,
            number: 51,
            title: "Fork contribution".into(),
            url: "https://github.com/thangvofastboy/OFA/pull/51".into(),
            author: "outsider".into(),
            head: Some("patch-1".into()),
            fork_owner: Some("outsider".into()),
            draft: true,
        },
        Item {
            kind: Kind::Issue,
            number: 1255,
            title: "bug: agent end message is empty".into(),
            url: "https://github.com/thangvofastboy/OFA/issues/1255".into(),
            author: "penso".into(),
            head: None,
            fork_owner: None,
            draft: false,
        },
    ]
}

/// Open the new worktree dialog on the repository workspace, already on `tab`
/// and with a listing in hand, so the tabs never reach GitHub or the disk.
fn open_dialog(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, connected: bool, tab: Tab) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.workspaces = sidebar::layout_tests::snapshot(7).workspaces;
            view.live.status = crate::state::ConnectionStatus::Connected;
            // The listing reads a checkout, so it is owned-local-socket only.
            view.live.local_daemon_peer = true;
            view.menu.reset();
            view.menu.github = if connected {
                crate::github::Auth::connected_fixture()
            } else {
                Default::default()
            };
            view.open_workspace_menu("w3", Default::default(), window, cx);
            view.open_workspace_dialog(WorkspaceAction::NewWorktree, window, cx);
            if connected {
                let source = view.menu.worktree.as_mut().unwrap();
                source.install(origin(), items());
                view.select_worktree_tab(tab, window, cx);
            }
        });
    });
    draw(cx);
}

/// GPUI double-buffers frames and their debug bounds, so a selector that was
/// painted two frames ago is still readable. Draw both buffers before asking
/// whether something is on screen.
fn draw(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
    }
}

/// Move typing to the optional name field, as a click on it does.
fn click_name(cx: &mut VisualTestContext) {
    let field = cx.debug_bounds("worktree-name").unwrap();
    cx.simulate_click(field.center(), gpui::Modifiers::none());
}

fn tab(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Tab {
    cx.update(|_, cx| view.read(cx).menu.worktree.as_ref().unwrap().tab)
}

/// A window on a fixture daemon over an in-memory socket, with the sidebar
/// fixture's workspaces, so the requests a dialog submits can be read back.
struct Daemon<'a> {
    view: Entity<HerdrWindow>,
    cx: &'a mut VisualTestContext,
    server: herdr_client::Stream,
    client: herdr_client::Client,
    snapshot: herdr_client::protocol::ClientShellSnapshot,
}

fn on_daemon(cx: &mut gpui::TestAppContext) -> Daemon<'_> {
    use gpui::AppContext;
    use herdr_client::{
        ConnectOptions, ConnectTarget, Stream, connect_with_connector,
        protocol::{endpoint::*, *},
    };
    use serde_json::{Value, json};
    use std::time::Duration;
    let (stream, mut server) = Stream::pair().unwrap();
    server
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let client = connect_with_connector(
        ConnectTarget::Socket("/unused".into()),
        ConnectOptions::default(),
        true,
        move |_, _| Ok(stream),
    )
    .unwrap();
    assert!(matches!(
        read_message(&mut server, MAX_FRAME_SIZE).unwrap(),
        ClientMessage::EndpointControl { .. }
    ));
    let mut welcome: Value = serde_json::from_str(include_str!(
        "../../../herdr-protocol/tests/fixtures/endpoint-welcome-v1.json"
    ))
    .unwrap();
    welcome["methods"] = json!(["worktree.list", "worktree.create", "workspace.focus"]);
    let snapshot: ClientShellSnapshot = serde_json::from_str(include_str!(
        "../../../herdr-protocol/tests/fixtures/endpoint-snapshot-v1.json"
    ))
    .unwrap();
    for (kind, data) in [
        (ENDPOINT_WELCOME_KIND, welcome.to_string()),
        (
            ENDPOINT_SNAPSHOT_KIND,
            serde_json::to_string(&snapshot).unwrap(),
        ),
    ] {
        write_message(
            &mut server,
            &ServerMessage::EndpointControl {
                kind: kind.into(),
                data,
            },
            MAX_GRAPHICS_FRAME_SIZE,
        )
        .unwrap();
    }
    let connected = client.events.recv_timeout(Duration::from_secs(3)).unwrap();
    let snapshot_event = client.events.recv_timeout(Duration::from_secs(3)).unwrap();
    // No terminal render tree: it would enqueue unrelated resize requests.
    struct Fixture(Entity<HerdrWindow>);
    impl gpui::Render for Fixture {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
        }
    }
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        Fixture(cx.new(|cx| sidebar::layout_tests::fixture_window(window, cx)))
    });
    let view = fixture.update(cx, |fixture, _| fixture.0.clone());
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.live.apply(connected);
            view.live.apply(snapshot_event);
            std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap()).workspaces =
                sidebar::layout_tests::snapshot(7).workspaces;
            view.endpoints[0].connection.handle = Some(client.handle.clone());
            *view.endpoints[0].connection.inbox.lock().unwrap() = view.live.clone();
        });
    });
    Daemon {
        view,
        cx,
        server,
        client,
        snapshot,
    }
}

impl Daemon<'_> {
    /// Answer each request the window sends with an error until its
    /// `worktree.create` arrives, and return that one. The dialog also asks
    /// for the repository's checkouts on opening, and one request is in flight
    /// at a time, so each one is answered.
    fn created_request(&mut self) -> serde_json::Value {
        use herdr_client::{Method, protocol::*};
        use serde_json::{Value, json};
        loop {
            let ClientMessage::ClientShellEndpointRequest { request, .. } =
                read_message(&mut self.server, MAX_FRAME_SIZE).unwrap()
            else {
                continue;
            };
            let request: Value = serde_json::from_str(&request).unwrap();
            let id = request["id"].as_str().unwrap();
            let response = json!({"id": id, "error": {"code": "fixture", "message": "unused"}});
            write_message(
                &mut self.server,
                &ServerMessage::ClientShellEndpointResponseChunk {
                    boot_id: self.snapshot.boot_id.clone(),
                    request_id: id.into(),
                    final_chunk: true,
                    data: serde_json::to_vec(&response).unwrap(),
                },
                MAX_GRAPHICS_FRAME_SIZE,
            )
            .unwrap();
            if request["method"] == Method::WorktreeCreate.as_str() {
                return request;
            }
        }
    }
}
