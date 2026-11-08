//! What a pod's terminal tab runs. Each action is one fixed line typed into
//! the new tab's shell; the context, namespace and pod reach it through the
//! tab's environment, so nothing read from a cluster is ever part of a shell
//! line. Single-quoted `sh -c` scripts mean the same in sh, bash, zsh and fish.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Describe,
    Logs,
    Shell,
}

/// A pod's tab to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Launch {
    pub(crate) action: Action,
    pub(crate) context: String,
    pub(crate) namespace: String,
    pub(crate) pod: String,
}

impl Launch {
    /// The line the tab runs.
    pub(crate) const fn line(&self) -> &'static str {
        match self.action {
            Action::Describe => {
                "sh -c 'kubectl describe pod --context=\"$OFA_K8S_CONTEXT\" --namespace=\"$OFA_K8S_NAMESPACE\" \"$OFA_K8S_POD\"'"
            }
            Action::Logs => {
                "sh -c 'kubectl logs -f --tail=200 --context=\"$OFA_K8S_CONTEXT\" --namespace=\"$OFA_K8S_NAMESPACE\" \"$OFA_K8S_POD\"'"
            }
            // bash when the image has it, else sh.
            Action::Shell => {
                "sh -c 'kubectl exec -it --context=\"$OFA_K8S_CONTEXT\" --namespace=\"$OFA_K8S_NAMESPACE\" \"$OFA_K8S_POD\" -- sh -c \"command -v bash >/dev/null && exec bash || exec sh\"'"
            }
        }
    }

    /// The values `line` reads, once the names are checked: the only way to
    /// a tab's environment, so no caller can skip [`Self::validate`].
    pub(crate) fn env(&self) -> super::Result<BTreeMap<&'static str, String>> {
        self.validate()?;
        Ok(BTreeMap::from([
            ("OFA_K8S_CONTEXT", self.context.clone()),
            ("OFA_K8S_NAMESPACE", self.namespace.clone()),
            ("OFA_K8S_POD", self.pod.clone()),
        ]))
    }

    /// The tab's label.
    pub(crate) fn label(&self) -> String {
        let verb = match self.action {
            Action::Describe => "describe",
            Action::Logs => "logs",
            Action::Shell => "shell",
        };
        format!("{verb} {}", self.pod)
    }

    /// Refuses a namespace or pod that is not a Kubernetes name, so neither
    /// can be read as an option. The context is any kubeconfig name and goes
    /// in joined to `--context=`.
    pub(crate) fn validate(&self) -> super::Result<()> {
        for name in [&self.namespace, &self.pod] {
            if !super::valid_name(name) {
                return Err(super::Error::Name(name.clone()));
            }
        }
        Ok(())
    }
}
