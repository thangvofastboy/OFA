//! Read-only `k8s`, `argocd`, and `grafana` commands answered directly via
//! bounded CLI/HTTP helpers. Cluster mutations are refused here: they run
//! only as remote-confirm jobs off the UI thread, never on the control socket.
use super::Output;
use crate::{
    argocd,
    cli::control::{ArgoCdCommand, GrafanaCommand, K8sCommand},
    config::Config,
    control::ErrorCode,
    grafana, kube,
};
use serde_json::json;

fn rejected(code: ErrorCode, message: impl Into<String>) -> crate::Error {
    crate::Error::ControlRejected {
        code,
        message: message.into(),
    }
}

pub(crate) fn k8s(command: K8sCommand) -> crate::Result<Output> {
    match command {
        K8sCommand::Contexts => {
            let current = kube::current_context().unwrap_or(None);
            let contexts =
                kube::contexts().map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
            let text = if contexts.is_empty() {
                "No Kubernetes contexts found".to_owned()
            } else {
                contexts.join("\n")
            };
            Output::data(text, &json!({ "current": current, "contexts": contexts }))
        }
        K8sCommand::Namespaces { context } => {
            let ctx = match context {
                Some(ctx) => ctx,
                None => kube::current_context()
                    .map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?
                    .ok_or_else(|| {
                        rejected(ErrorCode::NotFound, "No current Kubernetes context")
                    })?,
            };
            let namespaces =
                kube::namespaces(&ctx).map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
            let text = if namespaces.is_empty() {
                format!("No namespaces in {ctx}")
            } else {
                namespaces.join("\n")
            };
            Output::data(text, &json!({ "context": ctx, "namespaces": namespaces }))
        }
        K8sCommand::Pods { context, namespace } => {
            let ctx = match context {
                Some(ctx) => ctx,
                None => kube::current_context()
                    .map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?
                    .ok_or_else(|| {
                        rejected(ErrorCode::NotFound, "No current Kubernetes context")
                    })?,
            };
            let (pods, truncated) = kube::pods(&ctx, &namespace)
                .map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
            let rows: Vec<_> = pods
                .iter()
                .map(|pod| {
                    json!({
                        "name": pod.name.as_ref(),
                        "status": pod.status.as_ref(),
                        "ready": pod.ready,
                        "containers": pod.containers,
                        "restarts": pod.restarts,
                        "started": pod.started.map(|dt| dt.to_rfc3339()),
                    })
                })
                .collect();
            let text = if pods.is_empty() {
                format!("No pods in {namespace}")
            } else {
                pods.iter()
                    .map(|p| format!("{}  {}  {}/{}", p.name, p.status, p.ready, p.containers))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Output::data(
                text,
                &json!({ "context": ctx, "namespace": namespace, "pods": rows, "truncated": truncated }),
            )
        }
        K8sCommand::Scale { .. } | K8sCommand::Restart { .. } => Err(rejected(
            ErrorCode::InvalidRequest,
            "Run Kubernetes changes from OFA, or from a paired device with remote confirm enabled",
        )),
    }
}

pub(crate) fn argocd(command: ArgoCdCommand) -> crate::Result<Output> {
    match command {
        ArgoCdCommand::Apps => {
            let apps = argocd::apps().map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
            let rows: Vec<_> = apps
                .iter()
                .map(|app| {
                    json!({
                        "name": app.name,
                        "project": app.project,
                        "namespace": app.namespace,
                        "revision": app.revision,
                        "sync": app.sync.label(),
                        "health": app.health.label(),
                    })
                })
                .collect();
            let text = if apps.is_empty() {
                "No Argo CD applications found".to_owned()
            } else {
                apps.iter()
                    .map(|a| format!("{}  {}  {}", a.name, a.sync.label(), a.health.label()))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Output::data(text, &json!({ "apps": rows }))
        }
        ArgoCdCommand::Sync { .. } | ArgoCdCommand::Rollback { .. } => Err(rejected(
            ErrorCode::InvalidRequest,
            "Run Argo CD changes from OFA, or from a paired device with remote confirm enabled",
        )),
    }
}

pub(crate) fn grafana(command: GrafanaCommand) -> crate::Result<Output> {
    let config = Config::load().map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
    if config.grafana.url.is_empty() {
        return Err(rejected(
            ErrorCode::NotFound,
            "Set the Grafana URL under Settings > Integrations",
        ));
    }
    let base = crate::config::grafana::parse(&config.grafana.url)
        .map_err(|e| rejected(ErrorCode::NotFound, e.to_string()))?;
    let token = grafana::token().map_err(|e| rejected(ErrorCode::NotFound, e.to_string()))?;
    match command {
        GrafanaCommand::Alerts => {
            let alerts = grafana::alerts(&base, &token)
                .map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
            let rows: Vec<_> = alerts
                .iter()
                .map(|a| {
                    json!({
                        "name": a.name,
                        "summary": a.summary,
                        "state": a.state,
                        "since": a.since.map(|dt| dt.to_rfc3339()),
                    })
                })
                .collect();
            let text = if alerts.is_empty() {
                "No firing alerts".to_owned()
            } else {
                alerts
                    .iter()
                    .map(|a| format!("[{}] {}: {}", a.state, a.name, a.summary))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Output::data(text, &json!({ "alerts": rows }))
        }
        GrafanaCommand::Dashboards { query } => {
            let dashboards = grafana::search(&base, &token, &query)
                .map_err(|e| rejected(ErrorCode::Failed, e.to_string()))?;
            let rows: Vec<_> = dashboards
                .iter()
                .map(|d| json!({ "title": d.title, "url": d.url }))
                .collect();
            let text = if dashboards.is_empty() {
                "No matching dashboards".to_owned()
            } else {
                dashboards
                    .iter()
                    .map(|d| format!("{}  {}", d.title, d.url))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Output::data(text, &json!({ "dashboards": rows }))
        }
    }
}
