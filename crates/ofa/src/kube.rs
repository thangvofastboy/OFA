//! Kubernetes, read through the user's own `kubectl` and kubeconfig: the
//! contexts it knows, a context's namespaces, and a namespace's pods. OFA
//! keeps no cluster credential and never changes kubectl's current context;
//! every call names its context and namespace itself. Reads run without a
//! shell and are bounded (`crate::process`). A pod's logs, shell or
//! description open in a terminal tab as one fixed line, with every value in
//! the tab's environment (`launch`). Every read blocks: call it from a worker.

mod cli;
mod launch;
mod parse;
mod tab;

pub(crate) use cli::{
    contexts, current_context, deployment_generation, namespaces, pods, restart_deployment,
    scale_deployment,
};
pub(crate) use launch::{Action, Launch};
pub(crate) use parse::{Health, Pod};

#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    /// kubectl's own words, cleaned and bounded.
    #[error("{0}")]
    Kubectl(String),
    #[error("kubectl is not installed on this machine")]
    Missing,
    #[error("{0:?} is not a Kubernetes name")]
    Name(String),
    #[error(transparent)]
    Process(#[from] crate::process::Error),
    #[error("Kubernetes opens on this machine; switch to it first")]
    Remote,
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

/// Whether `name` is a namespace or pod name as Kubernetes allows them:
/// lowercase letters, digits, `-` and `.`, starting and ending with a letter
/// or digit, at most 253 characters. A name a launch line uses must be one,
/// so none can be read as an option.
pub(crate) fn valid_name(name: &str) -> bool {
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    name.len() <= 253
        && edge(name.chars().next())
        && edge(name.chars().last())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}
