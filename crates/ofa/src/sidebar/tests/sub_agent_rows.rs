//! The rows under Claude agents, drawn headless: where they sit,
//! how many, and that the agent's own row and the other host's stay as they
//! were. In the agents panel and in the Devices layout.
use super::*;
use crate::claude_session::activity::{Job, State};
use crate::sidebar::sub_agents::{Held, ReadKey, SubAgents};
use crate::state::ConnectionStatus;
use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use herdr_client::ConnectTarget;
use std::sync::Arc;

/// This machine and a remote host, each listing `p0` (focused) and `p1`,
/// both Claude, so pane ids repeat across hosts.
pub(super) fn window(
    cx: &mut TestAppContext,
    devices: bool,
) -> (Entity<crate::HerdrWindow>, &mut VisualTestContext) {
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let mut view = layout_tests::fixture_window(window, cx);
            if devices {
                view.config.layout.mode = crate::config::LayoutMode::Devices;
            }
            // The focused agent alone; `sub_agents_all` tests turn it on.
            view.config.show_sub_agents_all = false;
            let mut listing = layout_tests::snapshot(2);
            listing.agents[0].focused = true;
            listing.agents[1].workspace_id = "w0".into();
            listing.focused_pane_id = Some("p0".into());
            view.live.snapshot = Some(Arc::new(listing.clone()));
            view.live.status = ConnectionStatus::Connected;
            view.live.local_daemon_peer = true;
            let mut remote = crate::endpoint::Endpoint::new(
                "ssh:test".into(),
                "Remote".into(),
                ConnectTarget::Ssh {
                    target: "unused".into(),
                    session: "default".into(),
                },
                true,
            );
            remote.live.snapshot = Some(Arc::new(listing));
            remote.live.status = ConnectionStatus::Connected;
            view.endpoints.push(remote);
            view
        });
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        layout_tests::SidebarFixture(view)
    });
    let view = cx.update(|_, cx| fixture.read(cx).0.clone());
    cx.simulate_resize(size(px(800.), px(900.)));
    cx.update(|_, cx| view.update(cx, |view, cx| view.poll_devices_overview(cx)));
    cx.run_until_parked();
    (view, cx)
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub(super) fn job(label: &str, state: State, ended_ago: Option<i64>) -> Job {
    Job {
        ended: ended_ago.map(|ago| now() - ago),
        label: label.into(),
        started: Some(now() - 90),
        state,
    }
}

/// Holds `jobs` as read for the local host's `pane`, and draws.
fn hold(view: &Entity<crate::HerdrWindow>, cx: &mut VisualTestContext, pane: &str, jobs: Vec<Job>) {
    hold_each(view, cx, vec![(pane, jobs)]);
}

/// Holds each pane's jobs, as read for the local host, and draws.
pub(super) fn hold_each(
    view: &Entity<crate::HerdrWindow>,
    cx: &mut VisualTestContext,
    reads: Vec<(&str, Vec<Job>)>,
) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let open = std::mem::take(&mut view.sub_agents.open);
            view.sub_agents = SubAgents {
                agents: reads
                    .into_iter()
                    .map(|(pane, jobs)| (pane.to_owned(), held(pane, jobs)))
                    .collect(),
                open,
                ..Default::default()
            };
            cx.notify();
        });
        layout_tests::full_draw(window, cx).clear(cx);
    });
}

fn held(pane: &str, jobs: Vec<Job>) -> Held {
    Held {
        jobs,
        key: ReadKey {
            boot_id: "layout-test".into(),
            endpoint: crate::endpoint::LOCAL.into(),
            pane_id: pane.into(),
            terminal_id: None,
        },
        located: None,
        parsed: None,
        read_at: std::time::Instant::now(),
        shown: 0,
        status: AgentStatus::Working,
    }
}

pub(super) fn rows(cx: &mut VisualTestContext) -> usize {
    // Selectors are `'static`; more than the four rows ever drawn.
    [
        "sub-agent-p0-0",
        "sub-agent-p0-1",
        "sub-agent-p0-2",
        "sub-agent-p0-3",
        "sub-agent-p0-4",
        "sub-agent-p0-5",
    ]
    .into_iter()
    .filter(|selector| cx.debug_bounds(selector).is_some())
    .count()
}

#[gpui::test]
fn rows_sit_under_the_focused_local_agent_only(cx: &mut TestAppContext) {
    for devices in [false, true] {
        let (view, cx) = window(cx, devices);
        let label = if devices { "devices" } else { "panel" };
        hold(&view, cx, "p0", Vec::new());
        assert_eq!(rows(cx), 0, "{label}");
        let bare = cx.debug_bounds("agent-local-p0").unwrap();
        let neighbour = cx.debug_bounds("agent-local-p1").unwrap();
        assert_eq!(bare.size.height, neighbour.size.height, "{label}");

        hold(
            &view,
            cx,
            "p0",
            vec![job("Explore auth flow", State::Running, None)],
        );
        assert_eq!(rows(cx), 1, "{label}");
        let agent = cx.debug_bounds("agent-local-p0").unwrap();
        let row = cx.debug_bounds("sub-agent-p0-0").unwrap();
        // The agent's row is drawn as it was, the sub-agent right under it.
        assert_eq!(agent, bare, "{label}");
        assert_eq!(row.top(), agent.bottom(), "{label}");
        assert_eq!(
            (row.left(), row.size.width),
            (agent.left(), agent.size.width)
        );
        assert!(cx.debug_bounds("agent-local-p1").unwrap().top() >= row.bottom());
        // The other host's `p0` is focused too, and gets none.
        let remote = cx.debug_bounds("agent-ssh:test-p0").unwrap();
        let remote_next = cx.debug_bounds("agent-ssh:test-p1").unwrap();
        assert_eq!(remote_next.top(), remote.bottom(), "{label}");

        let many = (0..6)
            .map(|i| job(&format!("job {i}"), State::Running, None))
            .collect();
        hold(&view, cx, "p0", many);
        assert_eq!(rows(cx), 4, "{label}");
        assert!(cx.debug_bounds("sub-agents-more-p0").is_some(), "{label}");

        // Ended a minute ago shows; ten minutes and more, or with no end
        // time, does not.
        hold(
            &view,
            cx,
            "p0",
            vec![
                job("old", State::Done, Some(11 * 60)),
                job("timeless", State::Failed, None),
                job("recent", State::Done, Some(60)),
            ],
        );
        assert_eq!(rows(cx), 1, "{label}");
        assert!(cx.debug_bounds("sub-agents-more-p0").is_none(), "{label}");

        // Read for another pane: nothing, even before the poll clears it.
        hold(&view, cx, "p1", vec![job("a", State::Running, None)]);
        assert_eq!(rows(cx), 0, "{label}");
        assert!(cx.debug_bounds("sub-agent-p1-0").is_none(), "{label}");

        // The setting off.
        cx.update(|_, cx| view.update(cx, |view, _| view.config.show_sub_agents = false));
        hold(&view, cx, "p0", vec![job("a", State::Running, None)]);
        assert_eq!(rows(cx), 0, "{label}");
    }
}

#[gpui::test]
fn the_status_mark_and_the_reveal_stay_the_agents(cx: &mut TestAppContext) {
    let (view, cx) = window(cx, false);
    // This machine alone, so the agent's mark has one selector.
    cx.update(|_, cx| view.update(cx, |view, _| view.endpoints.truncate(1)));
    hold(&view, cx, "p0", Vec::new());
    let mark = cx.debug_bounds("mark-agent-p0").unwrap();
    let revealed = cx.update(|_, cx| view.read(cx).sidebar_revealed[1].get());
    assert!(revealed.is_some());
    // Measured again with rows: the reveal counts one child per agent, so
    // it points at the same one.
    cx.update(|_, cx| view.read(cx).sidebar_revealed[1].set(None));
    hold(&view, cx, "p0", vec![job("a", State::Running, None); 6]);
    assert_eq!(rows(cx), 4);
    assert_eq!(cx.debug_bounds("mark-agent-p0").unwrap(), mark);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).sidebar_revealed[1].get()),
        revealed
    );
}
