//! `k8s`, `argocd`, and `grafana` CLI commands. Read verbs run directly
//! through the existing bounded CLI/HTTP helpers; cluster mutations (`scale`,
//! `restart`, `sync`, `rollback`) are remote-confirm targets and never run as
//! control socket requests.
use super::{Args, CliError, unknown};

/// Maximum replicas accepted by `k8s scale`.
pub const MAX_REPLICAS: u32 = 100;
const MAX_CONTEXT_LEN: usize = 253;
const MAX_QUERY_LEN: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum K8sCommand {
    Contexts,
    Namespaces {
        context: Option<String>,
    },
    Pods {
        context: Option<String>,
        namespace: String,
    },
    Scale {
        context: String,
        namespace: String,
        deployment: String,
        replicas: u32,
    },
    Restart {
        context: String,
        namespace: String,
        deployment: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgoCdCommand {
    Apps,
    Sync { app: String },
    Rollback { app: String, revision: Option<u64> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrafanaCommand {
    Alerts,
    Dashboards { query: String },
}

fn valid_context(text: String) -> Result<String, CliError> {
    let ok = !text.is_empty()
        && text.len() <= MAX_CONTEXT_LEN
        && !text.starts_with('-')
        && !text.chars().any(|c| c.is_control() || c.is_whitespace());
    ok.then_some(text)
        .ok_or(CliError::InvalidValue("--context"))
}

fn kube_name(text: String, what: &'static str) -> Result<String, CliError> {
    (!text.is_empty() && crate::kube::valid_name(&text))
        .then_some(text)
        .ok_or(CliError::InvalidValue(what))
}

fn argo_name(text: String) -> Result<String, CliError> {
    crate::argocd::valid_name(&text)
        .then_some(text)
        .ok_or(CliError::InvalidValue("APP"))
}

pub(super) fn k8s(args: &mut Args) -> Result<K8sCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(K8sCommand::Contexts);
    };
    Ok(match verb.to_str() {
        Some("contexts") => K8sCommand::Contexts,
        Some("namespaces") => K8sCommand::Namespaces {
            context: args
                .text_option("--context")?
                .map(valid_context)
                .transpose()?,
        },
        Some("pods") => {
            let context = args
                .text_option("--context")?
                .map(valid_context)
                .transpose()?;
            let namespace = kube_name(
                args.text_option("--namespace")?
                    .ok_or(CliError::MissingValue("--namespace"))?,
                "--namespace",
            )?;
            K8sCommand::Pods { context, namespace }
        }
        Some("scale") => {
            let context = valid_context(
                args.text_option("--context")?
                    .ok_or(CliError::MissingValue("--context"))?,
            )?;
            let namespace = kube_name(
                args.text_option("--namespace")?
                    .ok_or(CliError::MissingValue("--namespace"))?,
                "--namespace",
            )?;
            let deployment = kube_name(
                args.text_option("--deployment")?
                    .ok_or(CliError::MissingValue("--deployment"))?,
                "--deployment",
            )?;
            let replicas = args
                .number::<u32>("--replicas", 0..=MAX_REPLICAS)?
                .ok_or(CliError::MissingValue("--replicas"))?;
            K8sCommand::Scale {
                context,
                namespace,
                deployment,
                replicas,
            }
        }
        Some("restart") => {
            let context = valid_context(
                args.text_option("--context")?
                    .ok_or(CliError::MissingValue("--context"))?,
            )?;
            let namespace = kube_name(
                args.text_option("--namespace")?
                    .ok_or(CliError::MissingValue("--namespace"))?,
                "--namespace",
            )?;
            let deployment = kube_name(
                args.text_option("--deployment")?
                    .ok_or(CliError::MissingValue("--deployment"))?,
                "--deployment",
            )?;
            K8sCommand::Restart {
                context,
                namespace,
                deployment,
            }
        }
        _ => return Err(unknown("k8s", verb)),
    })
}

pub(super) fn argocd(args: &mut Args) -> Result<ArgoCdCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(ArgoCdCommand::Apps);
    };
    Ok(match verb.to_str() {
        Some("apps") => ArgoCdCommand::Apps,
        Some("sync") => ArgoCdCommand::Sync {
            app: argo_name(args.required_text("APP")?)?,
        },
        Some("rollback") => {
            let revision = args.number::<u64>("--revision", 1..=i64::MAX as u64)?;
            let app = argo_name(args.required_text("APP")?)?;
            ArgoCdCommand::Rollback { app, revision }
        }
        _ => return Err(unknown("argocd", verb)),
    })
}

pub(super) fn grafana(args: &mut Args) -> Result<GrafanaCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(GrafanaCommand::Alerts);
    };
    Ok(match verb.to_str() {
        Some("alerts") => GrafanaCommand::Alerts,
        Some("dashboards") => {
            let query = args.words()?.unwrap_or_default();
            if query.chars().count() > MAX_QUERY_LEN || query.chars().any(char::is_control) {
                return Err(CliError::InvalidValue("QUERY"));
            }
            GrafanaCommand::Dashboards { query }
        }
        _ => return Err(unknown("grafana", verb)),
    })
}
