//! Remote-confirmed Kubernetes and Argo CD mutations: snapshots the
//! deployment `metadata.generation` or Argo CD application revision when the
//! ticket is issued, re-checks it under `SERVICES_LOCK` before running, and
//! fails closed with `Unconfirmable::Changed` on drift. Always runs off the
//! UI thread; never reachable via the control socket.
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgoSyncTarget {
    pub(crate) app: String,
    pub(crate) revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ArgoRollbackTarget {
    pub(crate) app: String,
    pub(crate) current_revision: Option<String>,
    pub(crate) revision: Option<u64>,
}

pub(crate) fn verify_generation(expected: u64, current: u64) -> Result<(), Unconfirmable> {
    if expected == current {
        Ok(())
    } else {
        Err(Unconfirmable::Changed)
    }
}

pub(crate) fn verify_revision(
    expected: Option<&str>,
    current: Option<&str>,
) -> Result<(), Unconfirmable> {
    if expected == current {
        Ok(())
    } else {
        Err(Unconfirmable::Changed)
    }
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
    let revision = argocd::app_revision(&app).map_err(|_| Unconfirmable::MissingResource)?;
    let text = match revision.as_deref() {
        Some(rev) if !rev.is_empty() => format!("Sync Argo CD application {app} (revision {rev})"),
        _ => format!("Sync Argo CD application {app}"),
    };
    Ok(Resolved {
        target: Confirmed::ArgoSync(ArgoSyncTarget { app, revision }),
        text,
    })
}

pub(crate) fn resolve_argo_rollback(
    app: String,
    revision: Option<u64>,
) -> Result<Resolved, Unconfirmable> {
    let current_revision =
        argocd::app_revision(&app).map_err(|_| Unconfirmable::MissingResource)?;
    let text = match revision {
        Some(rev) => format!("Roll back Argo CD application {app} to revision {rev}"),
        None => format!("Roll back Argo CD application {app} to its previous revision"),
    };
    Ok(Resolved {
        target: Confirmed::ArgoRollback(ArgoRollbackTarget {
            app,
            current_revision,
            revision,
        }),
        text,
    })
}

pub(crate) fn run_k8s_scale(target: &K8sScaleTarget, device: &str) -> Result<(), Unconfirmable> {
    let _guard = SERVICES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let now = kube::deployment_generation(&target.context, &target.namespace, &target.deployment)
        .map_err(|_| Unconfirmable::Changed)?;
    verify_generation(target.generation, now)?;
    kube::scale_deployment(
        &target.context,
        &target.namespace,
        &target.deployment,
        target.replicas,
    )
    .map_err(|_| Unconfirmable::Changed)?;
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
        .map_err(|_| Unconfirmable::Changed)?;
    verify_generation(target.generation, now)?;
    kube::restart_deployment(&target.context, &target.namespace, &target.deployment)
        .map_err(|_| Unconfirmable::Changed)?;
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
    let now = argocd::app_revision(&target.app).map_err(|_| Unconfirmable::Changed)?;
    verify_revision(target.revision.as_deref(), now.as_deref())?;
    argocd::sync_app(&target.app).map_err(|_| Unconfirmable::Changed)?;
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
    let now = argocd::app_revision(&target.app).map_err(|_| Unconfirmable::Changed)?;
    verify_revision(target.current_revision.as_deref(), now.as_deref())?;
    argocd::rollback_app(&target.app, target.revision).map_err(|_| Unconfirmable::Changed)?;
    tracing::info!(
        device,
        app = %target.app,
        revision = ?target.revision,
        "A paired device confirmed rolling back an Argo CD application"
    );
    Ok(())
}
