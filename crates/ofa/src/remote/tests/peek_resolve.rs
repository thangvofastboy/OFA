//! Where a phone's grid reads each pane, settled from a real window's
//! endpoints: only listed agents, an id on two hosts only with `host_id`, and
//! SSH as status only.
use crate::{
    endpoint::Endpoint,
    remote::{
        api::Failure,
        peek::{Entry, Resolved, Target, Unavailable, Via},
        pump::peek::{resolve, resolve_one},
    },
    sidebar::layout_tests::{fixture_window, snapshot},
    window::HerdrWindow,
};
use herdr_client::{
    ConnectTarget,
    protocol::{ClientShellPane, ClientShellSnapshot},
};
use std::{path::PathBuf, sync::Arc};

/// A snapshot of boot `boot` whose agents are `agents`, plus a shell `p9`.
fn listing(boot: &str, agents: &[&str]) -> Arc<ClientShellSnapshot> {
    let mut snapshot = snapshot(1);
    snapshot.boot_id = boot.to_owned();
    let model = snapshot.agents[0].clone();
    snapshot.agents = agents
        .iter()
        .map(|pane_id| {
            let mut agent = model.clone();
            agent.pane_id = (*pane_id).to_owned();
            agent
        })
        .collect();
    snapshot.panes.push(ClientShellPane {
        pane_id: "p9".to_owned(),
        workspace_id: "w0".to_owned(),
        tab_id: "t0".to_owned(),
        label: None,
        cwd: None,
        foreground_cwd: None,
        focused: false,
        right_click_passthrough: false,
    });
    Arc::new(snapshot)
}

fn host(id: &str, target: ConnectTarget, enabled: bool, agents: &[&str]) -> Endpoint {
    let mut endpoint = Endpoint::new(id.to_owned(), id.to_owned(), target, enabled);
    endpoint.live.snapshot = Some(listing(&format!("boot-{id}"), agents));
    endpoint
}

fn socket(dir: &str) -> ConnectTarget {
    ConnectTarget::Socket(PathBuf::from(format!("/run/{dir}/herdr-client.sock")))
}

/// The selected host `a` lists `p0` and `p1`; `b` lists `p0` too, `ssh`
/// lists `p5`, and the disabled `off` lists `p6`. Each also has a shell `p9`.
fn hosts(view: &mut HerdrWindow) {
    view.endpoints = vec![
        // The selected endpoint's own `live` is stale; the window's is read.
        host("a", socket("a"), true, &[]),
        host("b", socket("b"), true, &["p0"]),
        host(
            "ssh",
            ConnectTarget::Ssh {
                target: "box".to_owned(),
                session: "default".to_owned(),
            },
            true,
            &["p5"],
        ),
        host("off", socket("off"), false, &["p6"]),
    ];
    view.selected_endpoint = 0;
    view.live.snapshot = Some(listing("boot-a-now", &["p0", "p1"]));
}

fn entry(host_id: Option<&str>, pane_id: &str) -> Entry {
    Entry {
        host_id: host_id.map(str::to_owned),
        pane_id: pane_id.to_owned(),
    }
}

fn local(id: &str) -> Resolved {
    Ok(Target {
        // The selected host's boot comes from the window's live state.
        boot_id: match id {
            "a" => "boot-a-now".to_owned(),
            _ => format!("boot-{id}"),
        },
        endpoint_id: id.to_owned(),
        via: Via::LocalSocket(PathBuf::from(format!("/run/{id}/herdr.sock"))),
    })
}

#[gpui::test]
fn each_pane_resolves_to_the_host_that_lists_it(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let cases = [
        (entry(None, "p0"), Err(Unavailable::Ambiguous)),
        (entry(Some("a"), "p0"), local("a")),
        (entry(Some("b"), "p0"), local("b")),
        (entry(None, "p1"), local("a")),
        (entry(Some("b"), "p1"), Err(Unavailable::Gone)),
        (entry(None, "p7"), Err(Unavailable::Gone)),
        (entry(None, "p9"), Err(Unavailable::Gone)),
        (entry(None, "p6"), Err(Unavailable::Gone)),
        (entry(Some("off"), "p6"), Err(Unavailable::Gone)),
        (entry(Some("nowhere"), "p0"), Err(Unavailable::Gone)),
        (
            entry(None, "p5"),
            Ok(Target {
                boot_id: "boot-ssh".to_owned(),
                endpoint_id: "ssh".to_owned(),
                via: Via::Remote,
            }),
        ),
    ];
    let resolved: Vec<Resolved> = cx.update(|_, cx| {
        view.update(cx, |view, _| {
            hosts(view);
            cases
                .iter()
                .map(|(entry, _)| resolve_one(view, entry))
                .collect()
        })
    });
    for ((entry, expected), resolved) in cases.iter().zip(resolved) {
        assert_eq!(&resolved, expected, "{entry:?}");
    }
}

#[gpui::test]
fn a_standard_socket_name_is_needed_for_a_preview(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let resolved = cx.update(|_, cx| {
        view.update(cx, |view, _| {
            hosts(view);
            view.endpoints[1] = host(
                "b",
                ConnectTarget::Socket(PathBuf::from("/run/b/custom.sock")),
                true,
                &["p0"],
            );
            resolve_one(view, &entry(Some("b"), "p0"))
        })
    });
    assert_eq!(resolved, Err(Unavailable::NoSocket));
}

#[gpui::test]
fn the_frontmost_window_answers_every_entry(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| view.update(cx, |view, _| hosts(view)));
    let entries = [entry(None, "p1"), entry(None, "p0")];
    let resolved = cx.cx.update(|cx| resolve(cx, &entries));
    assert_eq!(resolved, Ok(vec![local("a"), Err(Unavailable::Ambiguous)]));
}

#[gpui::test]
fn without_a_window_nothing_is_resolved(cx: &mut gpui::TestAppContext) {
    let resolved = cx.update(|cx| resolve(cx, &[entry(None, "p1")]));
    assert_eq!(resolved, Err(Failure::Unavailable));
}
