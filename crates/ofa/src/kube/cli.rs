//! The kubectl calls. Each names its context with `--context=` and its
//! namespace with `--namespace=`, joined to the option so a value can never
//! be read as one.

use super::{Error, Pod, Result, parse};
use crate::process;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_OUTPUT: usize = 4 << 20;
const NO_ENV: [(&str, &str); 0] = [];

/// Whether kubectl's complaint says there is no current context.
pub(super) fn no_current_context(stderr: &str) -> bool {
    stderr.contains("current-context is not set")
}

/// Runs kubectl with `args`, and gives its output or, when it fails, its
/// complaint. A missing kubectl is told apart.
fn kubectl(args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>) -> Result<process::Output> {
    let output = match process::run_bounded("kubectl", args, NO_ENV, "", TIMEOUT, MAX_OUTPUT) {
        Err(process::Error::Spawn(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::Missing);
        }
        result => result?,
    };
    Ok(output)
}

/// What kubectl printed, or its complaint as the error.
fn text(output: process::Output) -> Result<String> {
    if !output.status.success() {
        return Err(Error::Kubectl(process::complaint(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The contexts in the user's kubeconfig.
pub(crate) fn contexts() -> Result<Vec<String>> {
    let output = kubectl(["config", "get-contexts", "-o", "name"])?;
    Ok(parse::lines(&text(output)?))
}

/// kubectl's current context, or none when the kubeconfig sets none.
pub(crate) fn current_context() -> Result<Option<String>> {
    let output = kubectl(["config", "current-context"])?;
    if !output.status.success() && no_current_context(&String::from_utf8_lossy(&output.stderr)) {
        return Ok(None);
    }
    Ok(parse::lines(&text(output)?).into_iter().next())
}

/// `context`'s namespaces.
pub(crate) fn namespaces(context: &str) -> Result<Vec<String>> {
    let output = kubectl([
        format!("--context={context}"),
        "get".into(),
        "namespaces".into(),
        "-o".into(),
        "jsonpath={.items[*].metadata.name}".into(),
    ])?;
    Ok(parse::words(&text(output)?))
}

/// The pods of `namespace` in `context`, and whether any were left out,
/// by the row limit or the output cap.
pub(crate) fn pods(context: &str, namespace: &str) -> Result<(Vec<Pod>, bool)> {
    if !super::valid_name(namespace) {
        return Err(Error::Name(namespace.to_owned()));
    }
    let output = kubectl([
        format!("--context={context}"),
        format!("--namespace={namespace}"),
        "get".into(),
        "pods".into(),
        "-o".into(),
        format!("jsonpath={}", parse::PODS_TEMPLATE),
    ])?;
    let cut = output.truncated;
    let (rows, more) = parse::pods(&text(output)?);
    Ok((rows, more || cut))
}

/// Reads a deployment's `metadata.generation` so remote-confirmed mutations
/// fail closed if the resource changed since the ticket was issued.
pub(crate) fn deployment_generation(
    context: &str,
    namespace: &str,
    deployment: &str,
) -> Result<u64> {
    if !super::valid_name(namespace) {
        return Err(Error::Name(namespace.to_owned()));
    }
    if !super::valid_name(deployment) {
        return Err(Error::Name(deployment.to_owned()));
    }
    let output = kubectl([
        format!("--context={context}"),
        format!("--namespace={namespace}"),
        "get".into(),
        "deployment".into(),
        format!("--field-selector=metadata.name={deployment}"),
        "-o".into(),
        "jsonpath={.items[0].metadata.generation}".into(),
    ])?;
    let raw = text(output)?;
    raw.trim()
        .parse::<u64>()
        .map_err(|_| Error::Kubectl(format!("deployment {deployment} not found in {namespace}")))
}

/// Scales a deployment to `replicas` (0..=100) without a shell.
pub(crate) fn scale_deployment(
    context: &str,
    namespace: &str,
    deployment: &str,
    replicas: u32,
) -> Result<()> {
    if !super::valid_name(namespace) {
        return Err(Error::Name(namespace.to_owned()));
    }
    if !super::valid_name(deployment) {
        return Err(Error::Name(deployment.to_owned()));
    }
    let output = kubectl([
        format!("--context={context}"),
        format!("--namespace={namespace}"),
        "scale".into(),
        format!("deployment/{deployment}"),
        format!("--replicas={replicas}"),
    ])?;
    let _ = text(output)?;
    Ok(())
}

/// Performs a rollout restart on a deployment without a shell.
pub(crate) fn restart_deployment(context: &str, namespace: &str, deployment: &str) -> Result<()> {
    if !super::valid_name(namespace) {
        return Err(Error::Name(namespace.to_owned()));
    }
    if !super::valid_name(deployment) {
        return Err(Error::Name(deployment.to_owned()));
    }
    let output = kubectl([
        format!("--context={context}"),
        format!("--namespace={namespace}"),
        "rollout".into(),
        "restart".into(),
        format!("deployment/{deployment}"),
    ])?;
    let _ = text(output)?;
    Ok(())
}
