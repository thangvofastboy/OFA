//! What an application's terminal tab runs. Each action is one fixed line
//! typed into the new tab's shell; the app name reaches it through the tab's
//! environment, so nothing read from Argo CD is part of a shell line.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Details,
    Diff,
    Sync,
}

/// An application's tab to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Launch {
    pub(crate) action: Action,
    pub(crate) app: String,
}

impl Launch {
    /// The line the tab runs.
    pub(crate) const fn line(&self) -> &'static str {
        match self.action {
            Action::Details => "sh -c 'argocd app get \"$OFA_ARGO_APP\"'",
            Action::Diff => "sh -c 'argocd app diff \"$OFA_ARGO_APP\"'",
            Action::Sync => "sh -c 'argocd app sync \"$OFA_ARGO_APP\"'",
        }
    }

    /// The values `line` reads, once the name is checked: the only way to a
    /// tab's environment, so no caller can skip the check.
    pub(crate) fn env(&self) -> super::Result<BTreeMap<&'static str, String>> {
        if !super::valid_name(&self.app) {
            return Err(super::Error::Name(self.app.clone()));
        }
        Ok(BTreeMap::from([("OFA_ARGO_APP", self.app.clone())]))
    }

    /// The tab's label.
    pub(crate) fn label(&self) -> String {
        let verb = match self.action {
            Action::Details => "details",
            Action::Diff => "diff",
            Action::Sync => "sync",
        };
        format!("{verb} {}", self.app)
    }
}
