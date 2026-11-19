//! The app's side of the link. At start it reads the settings and the token
//! off the UI thread; when the link is enabled it starts the [`Bridge`] and
//! once a second, on the UI thread, types what allowed users wrote into the
//! linked agent and posts the agent's status changes back. Links live until
//! OFA quits: a tab's id means nothing once its daemon is gone.
#[cfg(unix)]
use super::rest::valid_id;
use super::{Bridge, Error, Inbound, Settings, bridge::Status};
#[cfg(unix)]
use crate::HerdrWindow;
use crate::{
    agent_message::{
        AgentMessage,
        log::{self, Entry, Outcome},
    },
    i18n::{tr, trf, trk},
    notifications::safe_text,
};
use gpui::{App, Global};
use herdr_client::protocol::{AgentStatus, ClientShellAgent, ClientShellSnapshot};
use std::{collections::HashMap, sync::Arc, time::Duration};

const TICK: Duration = Duration::from_secs(1);
#[cfg(unix)]
const MAX_LINKS: usize = 16;
const LABEL_CHARS: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    /// The daemon session the tab belongs to. A tab id means nothing outside
    /// it: another daemon, or this one after a restart, may reuse the id.
    pub(crate) boot: String,
    pub(crate) channel: String,
    pub(crate) tab: String,
}

/// The link as the app knows it.
#[derive(Debug, Default)]
pub(crate) struct Discord {
    bridge: Option<Bridge>,
    /// Why the link is not running, when it is enabled but cannot be.
    pub(crate) error: Option<String>,
    pub(crate) links: Vec<Link>,
    seen: HashMap<String, AgentStatus>,
}

impl Global for Discord {}

pub(super) fn label(agent: &ClientShellAgent) -> String {
    let name = agent
        .name
        .as_deref()
        .or(agent.display_agent.as_deref())
        .or(agent.agent.as_deref())
        .unwrap_or("agent");
    safe_text(name, LABEL_CHARS)
}

/// The agent of `tab` a message goes to: the focused one, else the first.
pub(super) fn target<'a>(
    snapshot: &'a ClientShellSnapshot,
    tab: &str,
) -> Option<&'a ClientShellAgent> {
    let mut in_tab = snapshot.agents.iter().filter(|agent| agent.tab_id == tab);
    let first = in_tab.next()?;
    Some(
        std::iter::once(first)
            .chain(in_tab)
            .find(|agent| agent.focused)
            .unwrap_or(first),
    )
}

/// What the agent's change of status is worth saying, if anything.
pub(super) fn change(before: AgentStatus, now: AgentStatus) -> Option<&'static str> {
    match (before, now) {
        (before, now) if before == now => None,
        (_, AgentStatus::Blocked) => Some(trk("{} needs your input")),
        (_, AgentStatus::Done) => Some(trk("{} has finished")),
        (AgentStatus::Working, AgentStatus::Idle) => Some(trk("{} is idle")),
        _ => None,
    }
}

/// The posts the agents' status changes call for, remembering `seen`. An
/// agent seen for the first time says nothing. Only links of this snapshot's
/// daemon session are looked at.
pub(super) fn announce(
    links: &[Link],
    snapshot: &ClientShellSnapshot,
    seen: &mut HashMap<String, AgentStatus>,
) -> Vec<(String, String)> {
    let mut posts = Vec::new();
    for link in links.iter().filter(|link| link.boot == snapshot.boot_id) {
        for agent in snapshot
            .agents
            .iter()
            .filter(|agent| agent.tab_id == link.tab)
        {
            let key = format!("{}/{}", snapshot.boot_id, agent.pane_id);
            let before = seen.insert(key, agent.agent_status);
            if let Some(template) = before.and_then(|before| change(before, agent.agent_status)) {
                posts.push((link.channel.clone(), trf(template, &[&label(agent)])));
            }
        }
    }
    posts
}

/// The links whose tab no snapshot shows any more: its daemon session ended
/// or restarted, or the tab closed. With no snapshot at all (a reconnect in
/// progress) nothing is stale yet.
pub(super) fn stale(links: &[Link], snapshots: &[Arc<ClientShellSnapshot>]) -> Vec<Link> {
    if snapshots.is_empty() {
        return Vec::new();
    }
    links
        .iter()
        .filter(|link| {
            !snapshots.iter().any(|snapshot| {
                snapshot.boot_id == link.boot && target(snapshot, &link.tab).is_some()
            })
        })
        .cloned()
        .collect()
}

/// The linked tab a message from an allowed user is for.
pub(super) fn route<'a>(
    settings: &Settings,
    links: &'a [Link],
    message: &Inbound,
) -> Option<&'a Link> {
    if !settings.allows(&message.author) {
        return None;
    }
    links.iter().find(|link| link.channel == message.channel)
}

/// Starts the link once the settings are read. Only the normal app calls it.
/// Without `enabled = true` nothing connects.
pub(crate) fn install(cx: &mut App) {
    let loading = cx.background_executor().spawn(async move {
        let settings = Settings::path().and_then(|path| Settings::load(&path));
        let token = match &settings {
            Ok(settings) if settings.enabled => Some(super::load_token()),
            _ => None,
        };
        (settings, token)
    });
    cx.spawn(async move |cx| {
        let (settings, token) = loading.await;
        cx.update(|cx| {
            let mut discord = Discord::default();
            let mut allowed = Settings::default();
            match (settings, token) {
                (Err(error), _) => discord.error = Some(error.to_string()),
                (Ok(settings), Some(Ok(Some(token)))) => {
                    allowed = settings;
                    discord.bridge = Some(Bridge::start(token));
                }
                (Ok(_), Some(Ok(None))) => {
                    discord.error = Some(
                        Error::InvalidToken.to_string() + ": save one with `ofa discord token`",
                    );
                }
                (Ok(_), Some(Err(error))) => discord.error = Some(error.to_string()),
                (Ok(_), None) => {}
            }
            let running = discord.bridge.is_some();
            cx.set_global(discord);
            if running {
                pump(allowed, cx);
            }
        });
    })
    .detach();
}

fn pump(settings: Settings, cx: &mut App) {
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        loop {
            timer.timer(TICK).await;
            cx.update(|cx| tick(&settings, cx));
        }
    })
    .detach();
}

fn tick(settings: &Settings, cx: &mut App) {
    let Some(discord) = cx.try_global::<Discord>() else {
        return;
    };
    let Some(bridge) = &discord.bridge else {
        return;
    };
    let rejected = match bridge.status() {
        Status::Failed(reason) => Some(reason),
        Status::Connecting | Status::Online => None,
    };
    let arrived = bridge.drain();
    let orders: Vec<(Link, String)> = arrived
        .iter()
        .filter_map(|message| {
            route(settings, &discord.links, message)
                .map(|link| (link.clone(), message.text.clone()))
        })
        .collect();
    if rejected.is_some() {
        cx.global_mut::<Discord>().error = rejected;
    }
    let mut posts = Vec::new();
    for (link, text) in orders {
        let reply = match deliver(cx, &link, &text) {
            Ok(to) => trf("Sent to {}.", &[&to]),
            Err(reason) => reason,
        };
        posts.push((link.channel, reply));
    }
    let snapshots = snapshots(cx);
    let discord = cx.global_mut::<Discord>();
    let ended = stale(&discord.links, &snapshots);
    discord.links.retain(|link| !ended.contains(link));
    posts.extend(ended.into_iter().map(|link| {
        (
            link.channel,
            tr("This link ended: its agent's session is gone. Link it again from the agent's pane.")
                .to_owned(),
        )
    }));
    let links = discord.links.clone();
    for snapshot in &snapshots {
        posts.extend(announce(&links, snapshot, &mut discord.seen));
    }
    post_all(cx, posts);
}

fn post_all(cx: &App, posts: Vec<(String, String)>) {
    if let Some(bridge) = cx.try_global::<Discord>().and_then(|d| d.bridge.as_ref()) {
        for (channel, text) in posts {
            if !bridge.post(&channel, &text) {
                tracing::warn!("Discord post queue is full; a post was dropped");
            }
        }
    }
}

/// What every open window knows of its daemon, one per daemon session.
fn snapshots(cx: &App) -> Vec<Arc<ClientShellSnapshot>> {
    let mut all: Vec<Arc<ClientShellSnapshot>> = Vec::new();
    for handle in crate::autopilot::windows(cx) {
        let Ok(view) = handle.read(cx) else { continue };
        if let Some(snapshot) = view.live.snapshot.clone()
            && !all.iter().any(|known| known.boot_id == snapshot.boot_id)
        {
            all.push(snapshot);
        }
    }
    all
}

/// Types `text` into the agent of the linked tab, as `message send` does once
/// the user has confirmed; here the allowlist is the confirmation. Only the
/// window showing the link's own daemon session is used, never another's.
/// The agent's label, or why not.
fn deliver(cx: &App, link: &Link, text: &str) -> Result<String, String> {
    let view = crate::autopilot::windows(cx)
        .into_iter()
        .filter_map(|handle| handle.read(cx).ok())
        .find(|view| {
            view.live
                .snapshot
                .as_deref()
                .is_some_and(|snapshot| snapshot.boot_id == link.boot)
        })
        .ok_or_else(|| tr("The linked agent's session is not open in OFA.").to_owned())?;
    let snapshot = view
        .live
        .snapshot
        .as_deref()
        .ok_or_else(|| tr("OFA is not connected to a terminal yet.").to_owned())?;
    let agent = target(snapshot, &link.tab)
        .ok_or_else(|| tr("No agent runs in the linked tab any more.").to_owned())?;
    let message =
        AgentMessage::new(snapshot, None, &agent.pane_id, text).map_err(|e| e.to_string())?;
    view.deliver_agent_message(&message)
        .map_err(|e| e.to_string())?;
    log::record_in_background(
        Entry::new(Some("discord"), &message.to, text, Outcome::Auto, None),
        cx,
    );
    Ok(message.to.clone())
}

/// The caller's agent: its pane in its own workspace. Pane IDs repeat across
/// daemons, so a pane ID alone could name another session's agent.
pub(super) fn caller_agent<'a>(
    snapshot: &'a ClientShellSnapshot,
    workspace: &str,
    pane: &str,
) -> Option<&'a ClientShellAgent> {
    snapshot
        .agents
        .iter()
        .find(|agent| agent.pane_id == pane && agent.workspace_id == workspace)
}

/// Links the agent in `pane` of `workspace` to `channel`, replacing any
/// earlier link of either. The caller resolved `workspace` on the window's
/// selected host, whose state `view.live` is. Answers with what it linked,
/// or why it could not.
#[cfg(unix)]
pub(crate) fn link(
    view: &HerdrWindow,
    workspace: &str,
    pane: &str,
    channel: &str,
    cx: &mut App,
) -> Result<String, String> {
    if !valid_id(channel) {
        return Err(
            "A Discord channel id is digits only. Copy it with Developer Mode on.".to_owned(),
        );
    }
    if cx
        .try_global::<Discord>()
        .is_none_or(|d| d.bridge.is_none())
    {
        return Err("The Discord link is not running: enable it and save a token first (`ofa discord status`).".to_owned());
    }
    let snapshot = view
        .live
        .snapshot
        .as_deref()
        .ok_or_else(|| "OFA has no state from the daemon yet.".to_owned())?;
    let agent = caller_agent(snapshot, workspace, pane)
        .ok_or_else(|| "Run this inside an agent's pane.".to_owned())?;
    let discord = cx.global_mut::<Discord>();
    let boot = snapshot.boot_id.as_str();
    discord
        .links
        .retain(|l| l.channel != channel && !(l.boot == boot && l.tab == agent.tab_id));
    if discord.links.len() >= MAX_LINKS {
        return Err(format!("At most {MAX_LINKS} tabs can be linked."));
    }
    discord.links.push(Link {
        boot: boot.to_owned(),
        channel: channel.to_owned(),
        tab: agent.tab_id.clone(),
    });
    Ok(format!("Linked {} to the channel.", label(agent)))
}

/// Removes the link of the tab the agent in `pane` runs in.
#[cfg(unix)]
pub(crate) fn unlink(
    view: &HerdrWindow,
    workspace: &str,
    pane: &str,
    cx: &mut App,
) -> Result<String, String> {
    let snapshot = view.live.snapshot.as_deref();
    let (boot, tab) = snapshot
        .and_then(|snapshot| {
            let agent = caller_agent(snapshot, workspace, pane)?;
            Some((snapshot.boot_id.clone(), agent.tab_id.clone()))
        })
        .ok_or_else(|| "Run this inside an agent's pane.".to_owned())?;
    let discord = cx.default_global::<Discord>();
    let before = discord.links.len();
    discord
        .links
        .retain(|link| !(link.boot == boot && link.tab == tab));
    Ok(if discord.links.len() < before {
        "Unlinked."
    } else {
        "This tab was not linked."
    }
    .to_owned())
}
