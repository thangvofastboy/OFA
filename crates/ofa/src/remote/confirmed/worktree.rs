//! Remote confirm targets for `window close [ID]`, `workspace close ID`,
//! `worktree remove ID`, and `task tidy ID`. Every target is re-verified
//! against live window/daemon state or local Git state (under a per-path or
//! per-root lock) before running; nothing here goes through the control socket.
use super::{Confirmed, Resolved, Unconfirmable};
use crate::pull_request::Origin;
use crate::tasks::{
    Env,
    tidy::{self, Tidy, Verdict},
};
use gpui::{App, WindowId};
use herdr_client::{ConnectTarget, Method};
use serde_json::json;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock, PoisonError, atomic::AtomicBool},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CloseWorkspaceTarget {
    pub(crate) boot_id: String,
    pub(crate) endpoint: usize,
    pub(crate) generation: u64,
    pub(crate) label: String,
    pub(crate) window: WindowId,
    pub(crate) workspace_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoveWorktreeTarget {
    pub(crate) boot_id: String,
    /// The folder as the daemon names it, compared as text on the UI thread.
    pub(crate) cwd: String,
    pub(crate) endpoint: usize,
    pub(crate) generation: u64,
    pub(crate) head: String,
    pub(crate) label: String,
    pub(crate) path: PathBuf,
    pub(crate) window: WindowId,
    pub(crate) workspace_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskTidyTarget {
    pub(crate) root: i64,
    /// Exact `(task_id, head_sha)` pairs confirmed by the caller.
    pub(crate) rows: Vec<(i64, String)>,
}

fn lock_for(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .entry(path.to_owned())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn tidy_lock(root: i64) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<i64, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .entry(root)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn clean_label(text: &str, fallback: &str) -> String {
    let cleaned = crate::remote::display_text::printable(text, 80);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn short_sha(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

/// Reads the current `HEAD` commit SHA at `path`. Blocks on Git.
pub(crate) fn head_sha(path: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["-c", "core.fsmonitor=false", "rev-parse", "-q", "--verify"])
        .arg("HEAD^{commit}")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let sha = String::from_utf8(output.stdout).ok()?;
    let trimmed = sha.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// True when `git status --porcelain` reports no tracked or untracked changes.
pub(crate) fn is_clean(path: &Path) -> bool {
    let Ok(output) = Command::new("git")
        .arg("-C")
        .arg(path)
        .args([
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain",
            "--untracked-files=normal",
        ])
        .output()
    else {
        return false;
    };
    output.status.success() && output.stdout.is_empty()
}

/// Resolves an exact open window by numeric id, or the frontmost window.
pub(crate) fn resolve_close_window(id: Option<u64>, cx: &App) -> Result<Resolved, Unconfirmable> {
    let windows = crate::autopilot::windows(cx);
    let handle = match id {
        Some(wanted) => windows
            .into_iter()
            .find(|handle| handle.window_id().as_u64() == wanted),
        None => windows.into_iter().next(),
    }
    .ok_or(Unconfirmable::MissingWindow)?;
    let window_id = handle.window_id();
    Ok(Resolved {
        target: Confirmed::CloseWindow { id: window_id },
        text: format!(
            "Close OFA window {}; Herdr and its terminals keep running",
            window_id.as_u64()
        ),
    })
}

/// Closes the confirmed window if it is still open (going headless on Linux
/// when it is the last window of a headless-capable service).
pub(crate) fn run_close_window(
    target_id: WindowId,
    device: &str,
    cx: &mut App,
) -> Result<(), Unconfirmable> {
    let windows = crate::autopilot::windows(cx);
    let handle = windows
        .iter()
        .find(|handle| handle.window_id() == target_id)
        .copied()
        .ok_or(Unconfirmable::Changed)?;
    tracing::info!(
        device,
        window = target_id.as_u64(),
        "A paired device confirmed closing a window"
    );
    #[cfg(target_os = "linux")]
    if windows.len() == 1 && crate::window_mode::headless_capable(cx) {
        crate::window_mode::go_headless(cx);
        return Ok(());
    }
    handle
        .update(cx, |_, window, _| window.remove_window())
        .map_err(|_| Unconfirmable::Changed)
}

/// Resolves an open workspace across connected windows.
pub(crate) fn resolve_close_workspace(
    workspace_id: &str,
    cx: &App,
) -> Result<Resolved, Unconfirmable> {
    for handle in crate::autopilot::windows(cx) {
        let Ok(view) = handle.read(cx) else { continue };
        if !view.live.status.is_connected() {
            continue;
        }
        let Some(snapshot) = view.live.snapshot.as_deref() else {
            continue;
        };
        let Some(ws) = snapshot
            .workspaces
            .iter()
            .find(|ws| ws.workspace_id == workspace_id)
        else {
            continue;
        };
        let endpoint = view.selected_endpoint;
        let Some(generation) = view.endpoints.get(endpoint).map(|e| e.generation) else {
            continue;
        };
        let label = clean_label(&ws.label, workspace_id);
        let host = super::host_name(view.endpoint_origin(endpoint).as_ref());
        let target = CloseWorkspaceTarget {
            boot_id: snapshot.boot_id.clone(),
            endpoint,
            generation,
            label: label.clone(),
            window: handle.window_id(),
            workspace_id: ws.workspace_id.clone(),
        };
        return Ok(Resolved {
            target: Confirmed::CloseWorkspace(target),
            text: format!("Close workspace {label} ({workspace_id}) on {host}"),
        });
    }
    Err(Unconfirmable::MissingWorkspace)
}

/// Re-verifies workspace identity and queues `workspace.close` on its window's
/// connection (never through the control socket).
pub(crate) fn run_close_workspace(
    target: &CloseWorkspaceTarget,
    device: &str,
    cx: &mut App,
) -> Result<(), Unconfirmable> {
    let handle = crate::autopilot::windows(cx)
        .into_iter()
        .find(|handle| handle.window_id() == target.window)
        .ok_or(Unconfirmable::Changed)?;
    handle
        .update(cx, |view, _, _| {
            if !view.live.status.is_connected() || view.selected_endpoint != target.endpoint {
                return Err(Unconfirmable::Changed);
            }
            let Some(endpoint) = view.endpoints.get(target.endpoint) else {
                return Err(Unconfirmable::Changed);
            };
            if endpoint.generation != target.generation {
                return Err(Unconfirmable::Changed);
            }
            let Some(snapshot) = view.live.snapshot.as_deref() else {
                return Err(Unconfirmable::Changed);
            };
            if snapshot.boot_id != target.boot_id
                || !snapshot
                    .workspaces
                    .iter()
                    .any(|ws| ws.workspace_id == target.workspace_id)
            {
                return Err(Unconfirmable::Changed);
            }
            endpoint
                .connection
                .request_cleanup(
                    &target.boot_id,
                    Method::WorkspaceClose,
                    json!({ "workspace_id": target.workspace_id, "close_group": false }),
                )
                .map_err(|_| Unconfirmable::Failed)?;
            tracing::info!(
                device,
                workspace = %target.workspace_id,
                "A paired device confirmed closing a workspace"
            );
            Ok(())
        })
        .map_err(|_| Unconfirmable::Changed)?
}

/// UI-thread lookup of a linked (non-main) worktree workspace before the
/// background Git cleanliness and `HEAD` check.
pub(crate) fn lookup_remove_worktree(
    workspace_id: &str,
    cx: &App,
) -> Result<RemoveWorktreeTarget, Unconfirmable> {
    for handle in crate::autopilot::windows(cx) {
        let Ok(view) = handle.read(cx) else { continue };
        if !view.live.status.is_connected() {
            continue;
        }
        let Some(snapshot) = view.live.snapshot.as_deref() else {
            continue;
        };
        let Some(ws) = snapshot
            .workspaces
            .iter()
            .find(|ws| ws.workspace_id == workspace_id)
        else {
            continue;
        };
        let Some(tree) = ws.worktree.as_ref() else {
            return Err(Unconfirmable::NotWorktree);
        };
        if !tree.is_linked_worktree {
            return Err(Unconfirmable::NotWorktree);
        }
        let endpoint = view.selected_endpoint;
        // Its folder and Git are checked on this computer's disk.
        local_only(view.endpoint_origin(endpoint).as_ref())?;
        let Some(generation) = view.endpoints.get(endpoint).map(|e| e.generation) else {
            continue;
        };
        let path = PathBuf::from(&ws.new_workspace_cwd);
        return Ok(RemoveWorktreeTarget {
            boot_id: snapshot.boot_id.clone(),
            cwd: ws.new_workspace_cwd.clone(),
            endpoint,
            generation,
            head: String::new(),
            label: clean_label(&ws.label, workspace_id),
            path,
            window: handle.window_id(),
            workspace_id: ws.workspace_id.clone(),
        });
    }
    Err(Unconfirmable::MissingWorkspace)
}

/// Refused unless the workspace is on this computer's own Herdr: an SSH
/// host's folder is not on this disk, and a path there could name another
/// folder here.
pub(crate) fn local_only(origin: Option<&Origin>) -> Result<(), Unconfirmable> {
    match origin {
        Some(Origin::Local) => Ok(()),
        Some(Origin::Ssh(_)) | None => Err(Unconfirmable::NotLocal),
    }
}

/// Off-thread Git check: verifies the worktree is clean and records its `HEAD`.
pub(crate) fn complete_remove_worktree(
    mut target: RemoveWorktreeTarget,
) -> Result<Resolved, Unconfirmable> {
    let canonical = Path::new(&target.cwd)
        .canonicalize()
        .map_err(|_| Unconfirmable::MissingWorkspace)?;
    if !is_clean(&canonical) {
        return Err(Unconfirmable::DirtyWorktree);
    }
    let head = head_sha(&canonical).ok_or(Unconfirmable::NoCheckout)?;
    target.path = canonical;
    target.head = head.clone();
    let text = format!(
        "Remove clean worktree {} ({}) at {}",
        target.label,
        target.workspace_id,
        short_sha(&head)
    );
    Ok(Resolved {
        target: Confirmed::RemoveWorktree(target),
        text,
    })
}

/// Off-thread re-check under a per-path lock: the daemon's folder still
/// resolves to the confirmed worktree, which is clean at the same `HEAD`.
pub(crate) fn verify_remove_worktree(target: &RemoveWorktreeTarget) -> Result<(), Unconfirmable> {
    let lock = lock_for(&target.path);
    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    if Path::new(&target.cwd).canonicalize().ok().as_deref() != Some(target.path.as_path()) {
        return Err(Unconfirmable::Changed);
    }
    if !is_clean(&target.path) {
        return Err(Unconfirmable::Changed);
    }
    if head_sha(&target.path).as_deref() != Some(target.head.as_str()) {
        return Err(Unconfirmable::Changed);
    }
    Ok(())
}

/// Re-verifies window/endpoint/boot_id/workspace and queues `worktree.remove`
/// with `force: false` on its window's connection (never via control socket).
pub(crate) fn queue_remove_worktree(
    target: &RemoveWorktreeTarget,
    device: &str,
    cx: &mut App,
) -> Result<(), Unconfirmable> {
    let handle = crate::autopilot::windows(cx)
        .into_iter()
        .find(|handle| handle.window_id() == target.window)
        .ok_or(Unconfirmable::Changed)?;
    handle
        .update(cx, |view, _, _| {
            if !view.live.status.is_connected() || view.selected_endpoint != target.endpoint {
                return Err(Unconfirmable::Changed);
            }
            let Some(endpoint) = view.endpoints.get(target.endpoint) else {
                return Err(Unconfirmable::Changed);
            };
            if endpoint.generation != target.generation {
                return Err(Unconfirmable::Changed);
            }
            let Some(snapshot) = view.live.snapshot.as_deref() else {
                return Err(Unconfirmable::Changed);
            };
            let Some(ws) = snapshot
                .workspaces
                .iter()
                .find(|ws| ws.workspace_id == target.workspace_id)
            else {
                return Err(Unconfirmable::Changed);
            };
            if snapshot.boot_id != target.boot_id
                || !ws
                    .worktree
                    .as_ref()
                    .is_some_and(|tree| tree.is_linked_worktree)
            {
                return Err(Unconfirmable::Changed);
            }
            // Resolved off this thread in `verify_remove_worktree`.
            if ws.new_workspace_cwd != target.cwd {
                return Err(Unconfirmable::Changed);
            }
            endpoint
                .connection
                .request_cleanup(
                    &target.boot_id,
                    Method::WorktreeRemove,
                    json!({
                        "workspace_id": target.workspace_id,
                        "force": false,
                        "trust_repository": false
                    }),
                )
                .map_err(|_| Unconfirmable::Failed)?;
            tracing::info!(
                device,
                workspace = %target.workspace_id,
                head = %target.head,
                "A paired device confirmed removing a clean worktree"
            );
            Ok(())
        })
        .map_err(|_| Unconfirmable::Changed)?
}

fn with_task_env<T>(ledger: &Path, run: impl FnOnce(&Env<'_>) -> T) -> T {
    let config = crate::config::Config::load_startup()
        .map(|config| config.tasks)
        .unwrap_or_default();
    let home = crate::config::home().ok();
    let connect = |target: &ConnectTarget| crate::teleport::host_for(target).ok();
    run(&Env {
        cancelled: &AtomicBool::new(false),
        config: &config,
        connect: &connect,
        guard: &crate::guard::install_for_dispatch,
        home: home.as_deref(),
        ledger,
        policy_home: home.as_deref(),
    })
}

/// Scans root `root`'s tree for removable worktrees, pinning their `(id, head)`.
/// Runs off the UI thread.
pub(crate) fn resolve_task_tidy(root: i64) -> Result<Resolved, Unconfirmable> {
    let ledger = crate::ledger::global().ok_or(Unconfirmable::NothingToTidy)?;
    resolve_task_tidy_in(ledger.path(), root)
}

/// Testable variant taking an explicit ledger path.
pub(crate) fn resolve_task_tidy_in(ledger: &Path, root: i64) -> Result<Resolved, Unconfirmable> {
    let scanned = with_task_env(ledger, |env| tidy::scan(env, root, |_| false))
        .map_err(|_| Unconfirmable::NothingToTidy)?;
    let rows: Vec<(i64, String)> = scanned
        .into_iter()
        .filter_map(|row| match row.verdict {
            Verdict::Removable { head } => Some((row.id, head)),
            Verdict::Kept(_) => None,
        })
        .collect();
    if rows.is_empty() {
        return Err(Unconfirmable::NothingToTidy);
    }
    let count = rows.len();
    let text = format!("Remove {count} merged, clean worktree(s) of task tree #{root}");
    Ok(Resolved {
        target: Confirmed::TaskTidy(TaskTidyTarget { root, rows }),
        text,
    })
}

/// Re-scans and removes ONLY the exact confirmed `(task_id, head)` pairs under
/// a per-root lock. Runs off the UI thread.
pub(crate) fn run_task_tidy(target: &TaskTidyTarget, device: &str) -> Result<(), Unconfirmable> {
    let ledger = crate::ledger::global().ok_or(Unconfirmable::Changed)?;
    run_task_tidy_in(ledger.path(), target, device)
}

/// Testable variant taking an explicit ledger path.
pub(crate) fn run_task_tidy_in(
    ledger: &Path,
    target: &TaskTidyTarget,
    device: &str,
) -> Result<(), Unconfirmable> {
    let lock = tidy_lock(target.root);
    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let picked: Vec<Tidy> = target
        .rows
        .iter()
        .map(|(id, head)| Tidy {
            branch: None,
            id: *id,
            verdict: Verdict::Removable { head: head.clone() },
            worktree: String::new(),
        })
        .collect();
    let results = with_task_env(ledger, |env| {
        tidy::remove(env, target.root, &picked, |_| false)
    })
    .map_err(|_| Unconfirmable::Changed)?;
    if results.is_empty() {
        return Err(Unconfirmable::Changed);
    }
    let removed_ok = results
        .iter()
        .filter(|(_, outcome)| matches!(outcome, tidy::Removed::Ok))
        .count();
    if removed_ok == 0 {
        return Err(Unconfirmable::Changed);
    }
    tracing::info!(
        device,
        root = target.root,
        removed = removed_ok,
        "A paired device confirmed tidying task worktrees"
    );
    Ok(())
}
