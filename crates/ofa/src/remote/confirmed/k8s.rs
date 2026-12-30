//! Remote-confirmed Kubernetes and Argo CD mutations: snapshots the
//! deployment `metadata.generation`, or the Argo CD server, synced revision
//! and newest deployment, when the ticket is issued, re-checks it under
//! `SERVICES_LOCK` before running, and fails closed with
//! `Unconfirmable::Changed` on drift. Always runs off the UI thread; never
//! reachable via the control socket.
use super::{Confirmed, Resolved, Unconfirmable};
use crate::{argocd, kube};
use std::sync::{Mutex, PoisonError};

static SERVICES_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct K8sScaleTarget {
    pub(crate) context: String,
    pub(crate) deployment: String,
    pub(crate) generation: u64,
    pub(crate) namespace: String,
    pub(crate) replicas: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct K8sRestartTarget {
    pub(crate) context: String,
    pub(crate) deployment: String,
    pub(crate) generation: u64,
    pub(crate) namespace: String,
}

/// What an Argo CD confirm pins: the server the CLI talks to, the revision
/// the app is synced to (which a sync or rollback changes, unlike its target
/// revision), and its newest deployment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgoPin {
    pub(crate) latest: Option<u64>,
    pub(crate) server: String,
    pub(crate) synced: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgoSyncTarget {
    pub(crate) app: String,
    pub(crate) pin: ArgoPin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgoRollbackTarget {
    pub(crate) app: String,
    pub(crate) pin: ArgoPin,
    /// The history id named in the confirm, run as named.
    pub(crate) to: u64,
}

pub(crate) fn verify_generation(expected: u64, current: u64) -> Result<(), Unconfirmable> {
    if expected == current {
        Ok(())
    } else {
        Err(Unconfirmable::Changed)
    }
}

pub(crate) fn verify_pin(expected: &ArgoPin, current: &ArgoPin) -> Result<(), Unconfirmable> {
    if expected == current {
        Ok(())
    } else {
        Err(Unconfirmable::Changed)
    }
}

/// What a confirm calls the Argo CD server: `ARGOCD_SERVER` when set, as the
/// CLI prefers it, else the current context's server and name.
pub(crate) fn server_label(env: Option<&str>, context: Option<argocd::Server>) -> Option<String> {
    let label = match env.map(str::trim).filter(|server| !server.is_empty()) {
        Some(server) => format!("{server} (ARGOCD_SERVER)"),
        None => {
            let context = context?;
            format!("{} (context {})", context.server, context.name)
        }
    };
    Some(crate::remote::display_text::printable(&label, 160))
}

/// The Argo CD server the CLI would talk to now. Blocks on `argocd`.
fn argo_server() -> Option<String> {
    let env = std::env::var("ARGOCD_SERVER").ok();
    let context = match env.as_deref().map(str::trim) {
        Some(server) if !server.is_empty() => None,
        _ => argocd::current_server().ok().flatten(),
    };
    server_label(env.as_deref(), context)
}

pub(crate) fn pin(state: &argocd::AppState, server: String) -> ArgoPin {
    ArgoPin {
        latest: state.latest().map(|deployed| deployed.id),
        server,
        synced: state.synced.clone(),
    }
}

/// The deployment a rollback goes to: `wanted`, or the one before the newest.
/// Refused when there is none, so the ticket names an exact id.
pub(crate) fn rollback_to(
    state: &argocd::AppState,
    wanted: Option<u64>,
) -> Result<argocd::Deployed, Unconfirmable> {
    match wanted {
        Some(id) => state.deployed(id),
        None => state.previous(),
    }
    .cloned()
    .ok_or(Unconfirmable::MissingResource)
}

/// A revision as a confirm shows it.
fn revision(text: &str) -> String {
    match crate::remote::display_text::excerpt(text, 40) {
        shown if shown.is_empty() => "no revision".to_owned(),
        shown => shown,
    }
}

/// `app`'s pin now; an app `argocd` does not know is refused.
fn pinned(app: &str, missing: Unconfirmable) -> Result<(argocd::AppState, ArgoPin), Unconfirmable> {
    let state = argocd::app_state(app).map_err(|_| missing)?;
    let server = argo_server().ok_or(missing)?;
    let pin = pin(&state, server);
    Ok((state, pin))
}

pub(crate) fn resolve_k8s_scale(
    context: String,
    namespace: String,
    deployment: String,
    replicas: u32,
) -> Result<Resolved, Unconfirmable> {
    let generation = kube::deployment_generation(&context, &namespace, &deployment)
        .map_err(|_| Unconfirmable::MissingResource)?;
    let text = format!(
        "Scale deployment {deployment} in {namespace} (context {context}) to {replicas} replicas"
    );
    Ok(Resolved {
        target: Confirmed::K8sScale(K8sScaleTarget {
            context,
            deployment,
            generation,
            namespace,
            replicas,
        }),
        text,
    })
}

pub(crate) fn resolve_k8s_restart(
    context: String,
    namespace: String,
    deployment: String,
) -> Result<Resolved, Unconfirmable> {
    let generation = kube::deployment_generation(&context, &namespace, &deployment)
        .map_err(|_| Unconfirmable::MissingResource)?;
    let text = format!("Restart deployment {deployment} in {namespace} (context {context})");
    Ok(Resolved {
        target: Confirmed::K8sRestart(K8sRestartTarget {
            context,
            deployment,
            generation,
            namespace,
        }),
        text,
    })
}

pub(crate) fn resolve_argo_sync(app: String) -> Result<Resolved, Unconfirmable> {
    let (_, pin) = pinned(&app, Unconfirmable::MissingResource)?;
    let text = format!(
        "Sync Argo CD application {app} on {}; it is synced to {}",
        pin.server,
        revision(&pin.synced)
    );
    Ok(Resolved {
        target: Confirmed::ArgoSync(ArgoSyncTarget { app, pin }),
        text,
    })
}

pub(crate) fn resolve_argo_rollback(
    app: String,
    wanted: Option<u64>,
) -> Result<Resolved, Unconfirmable> {
    let (state, pin) = pinned(&app, Unconfirmable::MissingResource)?;
    let to = rollback_to(&state, wanted)?;
    let text = format!(
        "Roll back Argo CD application {app} on {} to deployment {} (revision {}); it is synced to {}",
        pin.server,
        to.id,
        revision(&to.revision),
        revision(&pin.synced)
    );
    Ok(Resolved {
        target: Confirmed::ArgoRollback(ArgoRollbackTarget {
            app,
            pin,
            to: to.id,
        }),
        text,
    })
}

pub(crate) fn run_k8s_scale(target: &K8sScaleTarget, device: &str) -> Result<(), Unconfirmable> {
    let _guard = SERVICES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let now = kube::deployment_generation(&target.context, &target.namespace, &target.deployment)
        .map_err(|_| Unconfirmable::Failed)?;
    verify_generation(target.generation, now)?;
    kube::scale_deployment(
        &target.context,
        &target.namespace,
        &target.deployment,
        target.replicas,
    )
    .map_err(|_| Unconfirmable::Failed)?;
    tracing::info!(
        device,
        context = %target.context,
        namespace = %target.namespace,
        deployment = %target.deployment,
        replicas = target.replicas,
        "A paired device confirmed scaling a Kubernetes deployment"
    );
    Ok(())
}

pub(crate) fn run_k8s_restart(
    target: &K8sRestartTarget,
    device: &str,
) -> Result<(), Unconfirmable> {
    let _guard = SERVICES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let now = kube::deployment_generation(&target.context, &target.namespace, &target.deployment)
        .map_err(|_| Unconfirmable::Failed)?;
    verify_generation(target.generation, now)?;
    kube::restart_deployment(&target.context, &target.namespace, &target.deployment)
        .map_err(|_| Unconfirmable::Failed)?;
    tracing::info!(
        device,
        context = %target.context,
        namespace = %target.namespace,
        deployment = %target.deployment,
        "A paired device confirmed restarting a Kubernetes deployment"
    );
    Ok(())
}

pub(crate) fn run_argo_sync(target: &ArgoSyncTarget, device: &str) -> Result<(), Unconfirmable> {
    let _guard = SERVICES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (_, now) = pinned(&target.app, Unconfirmable::Failed)?;
    verify_pin(&target.pin, &now)?;
    // `argocd app sync` waits for the sync it started: a failure may come after.
    argocd::sync_app(&target.app).map_err(|_| Unconfirmable::FailedPartway)?;
    tracing::info!(
        device,
        app = %target.app,
        "A paired device confirmed syncing an Argo CD application"
    );
    Ok(())
}

pub(crate) fn run_argo_rollback(
    target: &ArgoRollbackTarget,
    device: &str,
) -> Result<(), Unconfirmable> {
    let _guard = SERVICES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (_, now) = pinned(&target.app, Unconfirmable::Failed)?;
    verify_pin(&target.pin, &now)?;
    argocd::rollback_app(&target.app, target.to).map_err(|_| Unconfirmable::FailedPartway)?;
    tracing::info!(
        device,
        app = %target.app,
        to = target.to,
        "A paired device confirmed rolling back an Argo CD application"
    );
    Ok(())
}
