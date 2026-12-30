//! The actions a paired device confirms on itself (remote confirm), on the
//! UI thread: what each names when a ticket is asked for, and, when one is
//! redeemed, a fresh look that its target is still the one named before it
//! runs. They run inside the app, never through the control socket.
pub(crate) mod checkpoint;
pub(crate) mod git;
pub(crate) mod k8s;
pub(crate) mod process;
pub(crate) mod worktree;

use crate::{control::Action, controls::Command, pull_request::Origin};
use gpui::{App, WindowId};

/// An action with the target it was resolved to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Confirmed {
    ArgoRollback(k8s::ArgoRollbackTarget),
    ArgoSync(k8s::ArgoSyncTarget),
    CloseWindow {
        id: WindowId,
    },
    CloseWorkspace(worktree::CloseWorkspaceTarget),
    /// Detach the selected host of that window, while it is still the same
    /// connection.
    Detach {
        endpoint: usize,
        generation: u64,
        window: WindowId,
    },
    K8sRestart(k8s::K8sRestartTarget),
    K8sScale(k8s::K8sScaleTarget),
    KillProcess(process::Target),
    PrComment(git::PrCommentTarget),
    PrCreate(git::PrCreateTarget),
    PrQueue(git::PrQueueTarget),
    PrReview(git::PrReviewTarget),
    Push(git::PushTarget),
    Quit,
    RemoveWorktree(worktree::RemoveWorktreeTarget),
    RestoreCheckpoint(checkpoint::Target),
    TaskTidy(worktree::TaskTidyTarget),
}

/// What a confirmed action did once its target was found unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// It was handed to Herdr, which has not answered yet.
    Queued,
    Ran,
}

impl Unconfirmable {
    /// When it failed while running rather than being refused before it,
    /// whether part of it already happened (or may have).
    pub(crate) fn failed(self) -> Option<bool> {
        match self {
            Self::Failed => Some(false),
            Self::FailedPartway => Some(true),
            _ => None,
        }
    }
}

/// What a ticket confirms: the target, and the text the confirm shows.
#[derive(Debug)]
pub(crate) struct Resolved {
    pub(crate) target: Confirmed,
    pub(crate) text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Unconfirmable {
    // keep-sorted start
    #[error("The window or host changed since the confirmation was asked for")]
    Changed,
    #[error("That worktree has uncommitted or untracked changes")]
    DirtyWorktree,
    /// It was started and failed before anything changed.
    #[error("It failed on the computer before anything changed")]
    Failed,
    /// It was started and failed after part of it happened, or may have.
    #[error(
        "It failed on the computer after part of it may already have happened; check before trying again"
    )]
    FailedPartway,
    #[error("That checkpoint no longer exists")]
    MissingCheckpoint,
    #[error("That process is no longer running under that pane")]
    MissingProcess,
    #[error("That Kubernetes or Argo CD resource could not be read")]
    MissingResource,
    #[error("That window is no longer open")]
    MissingWindow,
    #[error("That workspace is no longer open")]
    MissingWorkspace,
    #[error("No local Git checkout on a branch is focused")]
    NoCheckout,
    #[error("No OFA window shows a connected host to detach")]
    NoHost,
    #[error("No writable pull request is focused on the computer")]
    NoPullRequest,
    #[error("No merged, clean worktrees are ready to remove for that task tree")]
    NothingToTidy,
    #[error("That worktree is on another host; remove it in OFA on the computer")]
    NotLocal,
    #[error("That workspace is not a linked Git worktree")]
    NotWorktree,
    #[error("This action is confirmed on the computer for now")]
    NotYet,
    #[error("The pane's root process and OFA itself cannot be killed remotely")]
    ProtectedProcess,
    // keep-sorted end
}

/// `action`'s target now, and what to show.
pub(crate) fn resolve(action: Action, cx: &App) -> Result<Resolved, Unconfirmable> {
    match action {
        Action::Quit => Ok(Resolved {
            target: Confirmed::Quit,
            text: quit_text(cx).to_owned(),
        }),
        Action::CloseWindow { id } => worktree::resolve_close_window(id, cx),
        Action::CloseWorkspace { id } => worktree::resolve_close_workspace(&id, cx),
        Action::RemoveWorktree { id } => {
            let target = worktree::lookup_remove_worktree(&id, cx)?;
            Ok(Resolved {
                text: String::new(),
                target: Confirmed::RemoveWorktree(target),
            })
        }
        Action::Detach => {
            let (target, host) = detachable(cx).ok_or(Unconfirmable::NoHost)?;
            Ok(Resolved {
                target,
                text: format!("Detach OFA's window from {host}; its terminals keep running"),
            })
        }
        // Handled off the UI thread in `pump::jobs::resolve_confirm`.
        Action::ArgoRollback { .. }
        | Action::ArgoSync { .. }
        | Action::K8sRestart { .. }
        | Action::K8sScale { .. }
        | Action::KillProcess { .. }
        | Action::PrComment { .. }
        | Action::PrCreate { .. }
        | Action::PrQueue
        | Action::PrReview { .. }
        | Action::Push
        | Action::RestoreCheckpoint { .. }
        | Action::TaskTidy { .. } => Err(Unconfirmable::NotYet),
    }
}

/// Runs `target` once a fresh look finds it unchanged.
pub(crate) fn run(
    target: &Confirmed,
    device: &str,
    cx: &mut App,
) -> Result<Outcome, Unconfirmable> {
    match target {
        Confirmed::Quit => {
            tracing::info!(device, "A paired device confirmed quitting OFA");
            quit(cx);
            Ok(Outcome::Ran)
        }
        Confirmed::CloseWindow { id } => {
            worktree::run_close_window(*id, device, cx).map(|()| Outcome::Ran)
        }
        Confirmed::CloseWorkspace(target) => {
            worktree::run_close_workspace(target, device, cx).map(|()| Outcome::Ran)
        }
        Confirmed::RemoveWorktree(target) => {
            worktree::queue_remove_worktree(target, device, cx).map(|()| Outcome::Queued)
        }
        Confirmed::ArgoRollback(_)
        | Confirmed::ArgoSync(_)
        | Confirmed::K8sRestart(_)
        | Confirmed::K8sScale(_)
        | Confirmed::KillProcess(_)
        | Confirmed::PrComment(_)
        | Confirmed::PrCreate(_)
        | Confirmed::PrQueue(_)
        | Confirmed::PrReview(_)
        | Confirmed::Push(_)
        | Confirmed::RestoreCheckpoint(_)
        | Confirmed::TaskTidy(_) => Err(Unconfirmable::Changed),
        Confirmed::Detach { window, .. } => {
            if detachable(cx).map(|(now, _)| now).as_ref() != Some(target) {
                return Err(Unconfirmable::Changed);
            }
            let handle = crate::autopilot::windows(cx)
                .into_iter()
                .find(|handle| handle.window_id() == *window)
                .ok_or(Unconfirmable::Changed)?;
            tracing::info!(device, "A paired device confirmed detaching a host");
            handle
                .update(cx, |view, window, cx| {
                    view.command(Command::Detach, window, cx);
                    let text =
                        crate::i18n::trf("{} confirmed detaching this window's host", &[&device]);
                    view.show_flash(crate::window::Flash::warning(text), cx);
                })
                .map(|()| Outcome::Ran)
                .map_err(|_| Unconfirmable::Changed)
        }
    }
}

/// The frontmost window's selected host, while it is connected.
fn detachable(cx: &App) -> Option<(Confirmed, String)> {
    let handle = crate::autopilot::windows(cx).into_iter().next()?;
    let view = handle.read(cx).ok()?;
    let index = view.selected_endpoint;
    if !view.live.status.is_connected() {
        return None;
    }
    let generation = view.endpoints.get(index)?.generation;
    let host = host_name(view.endpoint_origin(index).as_ref());
    let target = Confirmed::Detach {
        endpoint: index,
        generation,
        window: handle.window_id(),
    };
    Some((target, host))
}

/// What a confirm calls the Herdr a window's host is: an SSH device by its
/// target, shown as data.
pub(crate) fn host_name(origin: Option<&Origin>) -> String {
    match origin {
        Some(Origin::Ssh(target)) => crate::remote::display_text::printable(target, 80),
        Some(Origin::Local) => "this computer's Herdr".to_owned(),
        None => "its Herdr socket".to_owned(),
    }
}

fn quit_text(cx: &App) -> &'static str {
    #[cfg(target_os = "linux")]
    if crate::window_mode::headless_capable(cx) {
        return "Close OFA's windows; it runs on as a service and keeps serving phones";
    }
    let _ = cx;
    "Quit OFA; Herdr and its terminals keep running, and remote control stops until OFA starts again"
}

fn quit(cx: &mut App) {
    #[cfg(target_os = "linux")]
    if crate::window_mode::headless_capable(cx) {
        crate::window_mode::go_headless(cx);
        return;
    }
    // After the answer is sent, as `ofa app quit` waits.
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        timer.timer(std::time::Duration::from_millis(500)).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}
