//! Junk clean up runs from the windows' side. The entry reads the windows
//! (no I/O) and hands the run to its own thread; the second look and every
//! re-check hop back here for the panes, and the report lands as a toast
//! in the window that holds the run. It needs no drawer, takes no focus
//! and opens nothing.
use super::{HerdrWindow, bytes_text};
use crate::{
    housekeeping::{
        JobKind, Trigger,
        run::{self, Phase, Start},
        state::SkipReason,
    },
    i18n::{tr, trf},
    junk::{Ended, PaneEndpoint, PaneSets, PaneView, Report, Sample, Setup, Windows},
    notifications::Notice,
    pull_request::Origin,
};
use gpui::{App, AsyncApp, WindowId};
use herdr_client::protocol::{SemanticNotification, SemanticNotificationKind};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// A junk run of this process is looking, claimed or not.
static LOOKING: AtomicBool = AtomicBool::new(false);

/// Whether a junk run of this process is still at work: the schedule holds
/// the run lock until it is not.
pub(crate) fn junk_running() -> bool {
    LOOKING.load(Ordering::Acquire)
}

/// Lets `LOOKING` go when the run's thread ends, however it ends.
struct Looking;

impl Drop for Looking {
    fn drop(&mut self) {
        LOOKING.store(false, Ordering::Release);
    }
}

/// The window a run belongs to: the first, the active one first, whose
/// endpoint 0 is this machine's verified daemon.
struct Home {
    id: WindowId,
    title: String,
}

/// Reads every window's panes and the run's home window. UI thread, no I/O.
fn gather(cx: &App) -> (Windows, Option<Home>) {
    let views: Vec<(WindowId, &HerdrWindow)> = crate::autopilot::windows(cx)
        .into_iter()
        .filter_map(|handle| Some((handle.window_id(), handle.read(cx).ok()?)))
        .collect();
    let mut home = None;
    let mut cwds = Vec::new();
    let mut endpoints = Vec::new();
    for (id, view) in &views {
        if home.is_none() && view.endpoint_origin(0) == Some(Origin::Local) {
            home = Some(Home {
                id: *id,
                title: super::lifecycle::window_title(&view.live),
            });
        }
        for (index, endpoint) in view.endpoints.iter().enumerate() {
            let live = if index == view.selected_endpoint {
                &view.live
            } else {
                &endpoint.live
            };
            let snapshot = view.endpoint_snapshot(index);
            if live.local_daemon_peer
                && let Some(snapshot) = snapshot
            {
                let folders = snapshot
                    .panes
                    .iter()
                    .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
                    .flatten()
                    .map(PathBuf::from)
                    .filter(|cwd| cwd.is_absolute());
                cwds.extend(folders);
            }
            endpoints.push(PaneEndpoint {
                target: &endpoint.connection.target,
                verified: live.local_daemon_peer,
                view: snapshot.map(PaneView::of),
            });
        }
    }
    let panes = PaneSets::gather(endpoints);
    (Windows { cwds, panes }, home)
}

/// Starts a junk clean up for `trigger`. It refuses while another run holds
/// the claim or a junk run of this process still looks, without a window
/// on this machine's verified daemon, and when OFA runs as root. A phone's
/// run now stops processes only, never containers.
pub(crate) fn start_junk_run(trigger: Trigger, cx: &mut App) -> Result<(), SkipReason> {
    if run::active().is_some() || junk_running() {
        return Err(SkipReason::Busy);
    }
    let (first, home) = gather(cx);
    let home = home.ok_or(SkipReason::NoLocalPeer)?;
    let me = crate::processes::marker::own().ok_or(SkipReason::Unsupported)?;
    let config = cleanup_of(home.id, cx);
    let check = crate::housekeeping::schedule::JunkCheck::of(&config);
    if !check.supported {
        return Err(SkipReason::Unsupported);
    }
    if check.runs_as_root {
        return Err(SkipReason::RunsAsRoot);
    }
    let containers = !matches!(trigger, Trigger::PhoneRunNow { .. });
    if LOOKING.swap(true, Ordering::AcqRel) {
        return Err(SkipReason::Busy);
    }
    let looking = Looking;
    let (ask, asked) = async_channel::bounded::<()>(1);
    let (answer, answered) = async_channel::bounded::<Windows>(1);
    let (done, ended) = async_channel::bounded::<Ended>(1);
    // Answers the run's thread with the windows' panes, read here.
    cx.spawn(async move |cx: &mut AsyncApp| {
        while asked.recv().await.is_ok() {
            let (windows, _) = cx.update(|cx| gather(cx));
            if answer.send(windows).await.is_err() {
                break;
            }
        }
    })
    .detach();
    let window = home.id;
    let window_title = home.title;
    let claim_trigger = trigger.clone();
    let spawned = std::thread::Builder::new()
        .name("ofa-junk".into())
        .spawn(move || {
            let _looking = looking;
            let docker = containers && config.junk_docker && docker_armed();
            let setup = Setup {
                docker,
                keep: config.docker_keep.clone(),
                me,
                term: Duration::from_secs(config.junk_term_secs),
            };
            let ask = || {
                ask.send_blocking(()).ok()?;
                answered.recv_blocking().ok()
            };
            let claim = || {
                run::claim(Start {
                    host: None,
                    kind: JobKind::Processes,
                    phase: Phase::Sampling,
                    trigger: Some(claim_trigger),
                    window,
                    window_title,
                })
            };
            let (ended, claim) = crate::junk::run(&setup, first, ask, claim);
            settle(&ended, claim);
            let _ = done.send_blocking(ended);
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "Junk clean up could not start");
        return Err(SkipReason::Busy);
    }
    cx.spawn(async move |cx: &mut AsyncApp| {
        if let Ok(Ended::Ran(report)) = ended.recv().await {
            cx.update(|cx| show(&report, window, cx));
        }
    })
    .detach();
    tracing::info!(?trigger, "Junk clean up looks");
    Ok(())
}

/// The clean up settings of window `id`, as it read its config.
fn cleanup_of(id: WindowId, cx: &App) -> crate::config::Cleanup {
    crate::autopilot::windows(cx)
        .into_iter()
        .find(|handle| handle.window_id() == id)
        .and_then(|handle| handle.read(cx).ok())
        .map(|view| view.config.cleanup.clone())
        .unwrap_or_default()
}

/// What `ofa cleanup junk --list` looks with: the windows read here, and
/// a look to run off the UI thread that claims nothing and signals
/// nothing. Refused without a window on this machine's verified daemon,
/// whose panes say what is open.
pub(crate) fn junk_sampler(
    cx: &App,
) -> Result<impl FnOnce() -> Result<Sample, crate::junk::Error> + Send + 'static, SkipReason> {
    let (windows, home) = gather(cx);
    let home = home.ok_or(SkipReason::NoLocalPeer)?;
    let me = crate::processes::marker::own().ok_or(SkipReason::Unsupported)?;
    let config = cleanup_of(home.id, cx);
    Ok(move || {
        let setup = Setup {
            docker: config.junk_docker && docker_armed(),
            keep: config.docker_keep,
            me,
            term: Duration::from_secs(config.junk_term_secs),
        };
        crate::junk::sample(&setup, &windows)
    })
}

/// Whether the junk Docker scope is confirmed in the state file. Blocking.
fn docker_armed() -> bool {
    let Ok(path) = crate::housekeeping::state::path() else {
        return false;
    };
    let scopes = crate::config::JunkScopes {
        docker: true,
        schedule: true,
    };
    crate::housekeeping::state::read_at(&path)
        .state
        .junk_active(scopes)
        .docker
}

/// Records the run, or drops an empty one without a record, and stamps
/// when the job last finished. Blocking.
fn settle(ended: &Ended, claim: Option<run::RunClaim>) {
    match (ended, claim) {
        (Ended::Ran(report), Some(mut claim)) if !report.is_empty() => {
            tracing::info!(
                stopped = report.stopped,
                forced = report.forced,
                left = report.left,
                units = report.units_stopped,
                cancelled = report.cancelled,
                "Junk clean up ended"
            );
            claim.settle(report.outcome(), report.result(), report.items.clone());
        }
        (ended, claim) => {
            if let Ended::Failed(error) = ended {
                tracing::warn!(%error, "Junk clean up stopped looking");
            }
            if let Some(claim) = claim {
                claim.discard();
            }
        }
    }
    let stamped = crate::housekeeping::state::path().and_then(|path| {
        crate::housekeeping::schedule::finished_at(&path, JobKind::Processes, chrono::Utc::now())
    });
    if let Err(error) = stamped {
        tracing::warn!(%error, "Junk clean up end not recorded");
    }
}

/// What the toast and the desktop notice say; `None` when the run stopped
/// nothing and left nothing.
pub(crate) fn report_text(report: &Report) -> Option<String> {
    if report.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let processes = report.stopped + report.forced;
    if processes > 0 {
        parts.push(trf(
            "Stopped {} processes, freeing {}.",
            &[&processes, &bytes_text(report.memory)],
        ));
    }
    if report.units_stopped > 0 {
        parts.push(trf("Stopped {} Docker projects.", &[&report.units_stopped]));
    }
    let left = report.left + report.units_left;
    if left > 0 {
        parts.push(trf("{} left running.", &[&left]));
    }
    if report.cancelled {
        parts.push(tr("Cancelled.").to_owned());
    }
    Some(parts.join(" "))
}

/// Shows the report in the run's window, or the active one, and on the
/// desktop when something was stopped and notifications are on.
fn show(report: &Report, window: WindowId, cx: &mut App) {
    let Some(body) = report_text(report) else {
        return;
    };
    let handles = crate::autopilot::windows(cx);
    let Some(handle) = handles
        .iter()
        .find(|handle| handle.window_id() == window)
        .or_else(|| handles.first())
    else {
        return;
    };
    let stopped = report.stopped + report.forced + report.units_stopped > 0;
    let _ = handle.update(cx, |view, window, cx| {
        view.announce_junk(&body, cx);
        if stopped {
            view.post_cleanup_done(tr("Junk clean up"), body.clone(), window, cx);
        }
    });
}

impl HerdrWindow {
    fn announce_junk(&mut self, body: &str, cx: &mut gpui::Context<Self>) {
        let now = Instant::now();
        let notice = Notice::new(
            SemanticNotification {
                kind: SemanticNotificationKind::Custom,
                title: tr("Junk clean up").to_owned(),
                body: Some(body.to_owned()),
                sound: None,
                agent: None,
                workspace_id: None,
                tab_id: None,
                pane_id: None,
                position: None,
            },
            now,
        )
        .with_snapshot(self.live.snapshot.as_deref());
        if let Some(endpoint) = self.endpoints.get_mut(self.selected_endpoint) {
            endpoint.toasts.receive([notice]);
        }
        self.tick_toasts(self.menu.page.is_some() || self.toasts_hidden, now);
        cx.notify();
    }
}
