//! Telling the user when a member of the active company starts waiting for
//! them: a red count on the sidebar's company switcher while any does, and
//! a desktop notification naming the member as one starts to, whose click
//! shows their workspace. A background loop reads the company's open runs
//! from the ledger every half minute and matches them to the frontmost
//! window's workspaces every few seconds, as the activity chart does; it
//! never reads on the UI thread.
//!
//! A member already waiting when the app opens or the company changes is
//! counted but not announced, so a restart is not a burst of banners.
//!
//! The loop also keeps the workspaces it last read, which the activity
//! chart draws from: a page inside a main window cannot read that window
//! while it draws.
use super::{Activity, Company, MemberActivity, activity};
use crate::ledger::OpenRun;
use chrono::Utc;
use gpui::{App, AsyncApp, Global};
use herdr_client::protocol::ClientShellWorkspace;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// How often the open runs are read again.
const READ_EVERY: Duration = Duration::from_secs(30);
/// How often the runs are matched to the agents again.
const CHECK_EVERY: Duration = Duration::from_secs(3);
/// Runs untouched for longer are not open work, as on the chart.
const OPEN_FOR: chrono::Duration = chrono::Duration::days(7);
/// The tag prefix of the notifications posted here.
pub(crate) const TAG: &str = "ofa-company:";

/// A member waiting for the user, on the branch of the run that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Needing {
    pub(crate) member: String,
    pub(crate) name: String,
    pub(crate) branch: Option<String>,
}

/// Who of the active company waits for the user, as last checked.
#[derive(Debug, Default)]
pub(crate) struct Alerts {
    slug: Option<String>,
    needing: Vec<Needing>,
    /// What every member was doing, to redraw when it changes.
    lines: Vec<MemberActivity>,
    /// The frontmost main window's workspaces.
    workspaces: Vec<ClientShellWorkspace>,
}

impl Global for Alerts {}

impl Alerts {
    /// Takes `needing` as `slug`'s waiting members, returning the ones that
    /// were not waiting at the last check of the same company.
    fn update(&mut self, slug: &str, needing: Vec<Needing>) -> Vec<Needing> {
        let known = self.slug.as_deref() == Some(slug);
        let new = match known {
            true => needing
                .iter()
                .filter(|now| !self.needing.contains(now))
                .cloned()
                .collect(),
            false => Vec::new(),
        };
        self.slug = Some(slug.to_owned());
        self.needing = needing;
        new
    }
}

/// How many members of the active company wait for the user.
pub(crate) fn needing(cx: &App) -> usize {
    cx.try_global::<Alerts>()
        .map_or(0, |alerts| alerts.needing.len())
}

/// The workspaces the daemons report, as the loop last read them, or
/// read now where no loop runs.
pub(crate) fn workspaces(cx: &App) -> Vec<ClientShellWorkspace> {
    match cx.try_global::<Alerts>() {
        Some(alerts) => alerts.workspaces.clone(),
        None => crate::autopilot::window_facts(cx).workspaces,
    }
}

/// The members of `company` that `lines` say wait for the user.
fn waiting(company: &Company, lines: &[MemberActivity]) -> Vec<Needing> {
    lines
        .iter()
        .filter(|line| line.activity == Activity::NeedsYou)
        .map(|line| Needing {
            name: company
                .member(&line.member)
                .map_or_else(|| line.member.clone(), |member| member.name.clone()),
            member: line.member.clone(),
            branch: line.branch.clone(),
        })
        .collect()
}

/// The tag of the notification for `needing` in the company `slug`.
pub(crate) fn tag(slug: &str, needing: &Needing) -> String {
    format!(
        "{TAG}{slug}:{}:{}",
        needing.member,
        needing.branch.as_deref().unwrap_or_default()
    )
}

/// The branch a notification's `tag` shows; none for another tag or a run
/// without a branch.
pub(crate) fn branch_of(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix(TAG)?;
    let mut parts = rest.splitn(3, ':');
    let (_, _, branch) = (parts.next()?, parts.next()?, parts.next()?);
    (!branch.is_empty()).then_some(branch)
}

/// Starts the loop; only the user's own app does, with a ledger.
pub(crate) fn install(cx: &mut App) {
    let Some(path) = crate::ledger::global().map(|ledger| ledger.path().to_owned()) else {
        return;
    };
    cx.set_global(Alerts::default());
    cx.spawn(async move |cx| run(path, cx).await).detach();
}

async fn run(path: PathBuf, cx: &mut AsyncApp) {
    let mut runs: Vec<OpenRun> = Vec::new();
    let mut read: Option<(String, Instant)> = None;
    loop {
        let company: Arc<Company> = cx.update(|cx| super::active(cx));
        let watched = !company.implicit && !company.agents.is_empty();
        let stale = read
            .as_ref()
            .is_none_or(|(slug, at)| *slug != company.slug || at.elapsed() >= READ_EVERY);
        if watched && stale {
            let (path, slug) = (path.clone(), company.slug.clone());
            let since = Utc::now() - OPEN_FOR;
            let result = cx
                .background_executor()
                .spawn(async move { crate::ledger::read_company_open_runs(&path, &slug, since) })
                .await;
            match result {
                Ok(read_runs) => runs = read_runs,
                Err(error) => tracing::warn!(%error, "Cannot read the company's open runs"),
            }
            read = Some((company.slug.clone(), Instant::now()));
        }
        cx.update(|cx| check(&company, if watched { &runs } else { &[] }, cx));
        cx.background_executor().timer(CHECK_EVERY).await;
    }
}

fn check(company: &Company, runs: &[OpenRun], cx: &mut App) {
    let workspaces = crate::autopilot::window_facts(cx).workspaces;
    let lines = activity(company, runs, &workspaces);
    let now = waiting(company, &lines);
    let alerts = cx.default_global::<Alerts>();
    // Only the active company's states redraw at once; another company's
    // chart catches up when the Overview reads again.
    let changed = alerts.lines != lines;
    alerts.lines = lines;
    alerts.workspaces = workspaces;
    let new = alerts.update(&company.slug, now);
    if changed {
        cx.refresh_windows();
    }
    for member in new {
        crate::window::system_notifications::post_company_alert(company, &member, cx);
    }
}

#[cfg(test)]
mod tests;
