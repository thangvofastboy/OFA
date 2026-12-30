//! Remote confirm target for `checkpoint restore ID`: resolves the checkout,
//! `HEAD`, and checkpoint metadata off the UI thread; on redeem, verifies the
//! checkout path, branch, and `HEAD` under a per-checkout lock before running
//! the restore script (which saves a fresh checkpoint first).
use super::{Confirmed, Resolved, Unconfirmable};
use crate::checkpoint;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) checkout: checkpoint::Checkout,
    pub(crate) checkout_path: PathBuf,
    pub(crate) head: String,
    pub(crate) id: String,
    pub(crate) label: String,
}

type CheckoutLocks = HashMap<(String, String), Arc<Mutex<()>>>;

fn target_lock(checkout: &checkpoint::Checkout) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<CheckoutLocks>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .entry((checkout.repo_key.clone(), checkout.branch.clone()))
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn head_sha(checkout_path: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(checkout_path)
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

fn clean_label(label: &str) -> String {
    let cleaned = crate::remote::display_text::printable(label, 80);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Checkpoint".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn repo_name(repo_key: &str) -> &str {
    let trimmed = repo_key.trim_end_matches('/');
    let trimmed = trimmed.strip_suffix("/.git").unwrap_or(trimmed);
    trimmed
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(repo_key)
}

/// Resolves a checkpoint restore target from the focused checkout's input.
/// Runs Git off the UI thread.
pub(crate) fn resolve(
    input: &crate::pull_request::Input,
    id: &str,
) -> Result<Resolved, Unconfirmable> {
    let path = input.checkout.as_deref().ok_or(Unconfirmable::NoCheckout)?;
    resolve_path(Path::new(path), id)
}

/// Resolves a checkpoint restore target at `path`. Runs Git off the UI thread.
pub(crate) fn resolve_path(path: &Path, id: &str) -> Result<Resolved, Unconfirmable> {
    if !checkpoint::valid_id(id) {
        return Err(Unconfirmable::MissingCheckpoint);
    }
    let canonical = path.canonicalize().map_err(|_| Unconfirmable::NoCheckout)?;
    let checkout =
        checkpoint::local::checkout(&canonical).map_err(|_| Unconfirmable::NoCheckout)?;
    let head = head_sha(&canonical).ok_or(Unconfirmable::NoCheckout)?;
    let list = checkpoint::direct::list(&checkout, checkpoint::direct::here)
        .map_err(|_| Unconfirmable::NoCheckout)?;
    let found = list
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or(Unconfirmable::MissingCheckpoint)?;
    let label = clean_label(&found.label);
    let repo = repo_name(&checkout.repo_key);
    let text = format!(
        "Restore checkpoint {id} ({label}) on branch {} of {repo}; current work is saved as a new checkpoint first",
        checkout.branch
    );
    Ok(Resolved {
        target: Confirmed::RestoreCheckpoint(Target {
            checkout,
            checkout_path: canonical,
            head,
            id: id.to_owned(),
            label,
        }),
        text,
    })
}

/// Re-verifies the checkout, branch, and `HEAD` under the per-checkout lock
/// and restores the checkpoint. Runs Git off the UI thread.
pub(crate) fn run(target: &Target, device: &str) -> Result<(), Unconfirmable> {
    let lock = target_lock(&target.checkout);
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let now =
        checkpoint::local::checkout(&target.checkout_path).map_err(|_| Unconfirmable::Changed)?;
    if now != target.checkout {
        return Err(Unconfirmable::Changed);
    }
    if head_sha(&target.checkout_path).as_deref() != Some(target.head.as_str()) {
        return Err(Unconfirmable::Changed);
    }
    if let Err(error) =
        checkpoint::direct::restore(&target.checkout, &target.id, checkpoint::direct::here)
    {
        tracing::warn!(%error, id = %target.id, "Confirmed checkpoint restore failed");
        // It saves the current state before restoring, so part may be done.
        return Err(Unconfirmable::FailedPartway);
    }
    tracing::info!(
        device,
        id = %target.id,
        branch = %target.checkout.branch,
        "A paired device confirmed restoring a checkpoint"
    );
    Ok(())
}
