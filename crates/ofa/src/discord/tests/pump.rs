use crate::{
    discord::{
        Inbound, Settings,
        pump::{Link, announce, change, route, stale, target},
    },
    sidebar::layout_tests::snapshot,
};
use herdr_client::protocol::AgentStatus;
use std::{collections::HashMap, sync::Arc};

const CHANNEL: &str = "111111111111111111";
const USER: &str = "222222222222222222";

fn link() -> Vec<Link> {
    vec![Link {
        boot: "layout-test".into(),
        channel: CHANNEL.into(),
        tab: "t0".into(),
    }]
}

fn said(channel: &str, author: &str) -> Inbound {
    Inbound {
        channel: channel.into(),
        author: author.into(),
        text: "go".into(),
    }
}

fn allowing(user: &str) -> Settings {
    let mut settings = Settings::default();
    settings.allow(user).unwrap();
    settings
}

#[test]
fn only_an_allowed_user_in_a_linked_channel_gives_orders() {
    let links = link();
    assert!(route(&allowing(USER), &links, &said(CHANNEL, USER)).is_some());
    assert!(
        route(
            &allowing(USER),
            &links,
            &said(CHANNEL, "333333333333333333")
        )
        .is_none()
    );
    assert!(route(&allowing(USER), &links, &said("999999999999999999", USER)).is_none());
    assert!(route(&Settings::default(), &links, &said(CHANNEL, USER)).is_none());
}

#[test]
fn a_message_goes_to_the_agent_of_the_linked_tab() {
    let shell = snapshot(1);
    assert_eq!(target(&shell, "t0").unwrap().pane_id, "p0");
    assert!(target(&shell, "missing").is_none());
}

#[test]
fn status_changes_worth_saying() {
    use AgentStatus::*;
    assert_eq!(change(Working, Blocked), Some("{} needs your input"));
    assert_eq!(change(Working, Done), Some("{} has finished"));
    assert_eq!(change(Working, Idle), Some("{} is idle"));
    assert_eq!(change(Idle, Working), None);
    assert_eq!(change(Done, Idle), None);
    assert_eq!(change(Blocked, Blocked), None);
}

#[test]
fn an_agent_is_announced_only_when_its_status_changes() {
    let links = link();
    let mut seen = HashMap::new();
    let mut shell = snapshot(1);
    // Seen for the first time: nothing to say about a change from nothing.
    assert!(announce(&links, &shell, &mut seen).is_empty());
    assert!(announce(&links, &shell, &mut seen).is_empty());
    shell.agents[0].agent_status = AgentStatus::Blocked;
    assert_eq!(
        announce(&links, &shell, &mut seen),
        [(CHANNEL.to_owned(), "review needs your input".to_owned())]
    );
    assert!(announce(&links, &shell, &mut seen).is_empty());
}

#[test]
fn a_closed_pane_is_forgotten_but_another_session_is_kept() {
    let mut seen = HashMap::from([("another-boot/p9".to_owned(), AgentStatus::Idle)]);
    let mut shell = snapshot(1);
    announce(&link(), &shell, &mut seen);
    let closed = format!("{}/{}", shell.boot_id, shell.agents[0].pane_id);
    shell.agents.remove(0);
    announce(&link(), &shell, &mut seen);
    assert!(!seen.contains_key(&closed));
    assert!(seen.contains_key("another-boot/p9"));
}

#[test]
fn an_unlinked_tab_is_never_announced() {
    let mut seen = HashMap::new();
    let mut shell = snapshot(1);
    announce(&link(), &shell, &mut seen);
    shell.agents[1].agent_status = AgentStatus::Done;
    assert!(announce(&link(), &shell, &mut seen).is_empty());
}

#[test]
fn a_link_follows_its_own_daemon_session_only() {
    let shell = Arc::new(snapshot(1));
    // Same tab id, but another daemon session: not this link's tab.
    let mut other = snapshot(1);
    other.boot_id = "another-boot".into();
    let other = Arc::new(other);
    let links = link();
    assert!(stale(&links, std::slice::from_ref(&shell)).is_empty());
    assert!(stale(&links, &[shell.clone(), other.clone()]).is_empty());
    assert_eq!(
        stale(&links, std::slice::from_ref(&other)),
        links,
        "the session restarted"
    );
    assert!(stale(&links, &[]).is_empty(), "a reconnect is not the end");
    let mut closed = snapshot(1);
    closed.agents.retain(|agent| agent.tab_id != "t0");
    assert_eq!(stale(&links, &[Arc::new(closed)]), links, "the tab closed");

    // Announcements come only from the link's own session.
    let mut seen = HashMap::new();
    let mut changed = snapshot(1);
    changed.boot_id = "another-boot".into();
    changed.agents[0].agent_status = AgentStatus::Blocked;
    announce(&links, &shell, &mut seen);
    assert!(announce(&links, &changed, &mut seen).is_empty());
}

#[test]
fn a_caller_names_only_the_agent_in_its_own_workspace() {
    let snapshot = snapshot(2);
    let own = crate::discord::pump::caller_agent(&snapshot, "w0", "p0");
    assert_eq!(own.map(|agent| agent.pane_id.as_str()), Some("p0"));
    assert!(
        crate::discord::pump::caller_agent(&snapshot, "w1", "p0").is_none(),
        "a pane of another workspace was taken for the caller's"
    );
}
