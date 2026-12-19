//! Opening a tab from outside the list: the sidebar, the status bar and the
//! right strip each name the tab they open, and the list keeps the rest.

use super::{OrchestratorView, rows::Tab};
use gpui::Context;

impl OrchestratorView {
    /// Shows the Companies tab, which the sidebar's "Manage companies" opens.
    pub(crate) fn show_companies(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Companies, cx);
    }

    /// Shows the Files tab, which the right strip's Files button opens.
    pub(crate) fn show_files(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Files, cx);
    }

    /// Shows the Notes tab, which the status bar's notes icon opens.
    pub(crate) fn show_notes(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Notes, cx);
    }

    /// Shows the saved database connections.
    pub(crate) fn show_databases(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Databases, cx);
    }

    /// Shows the Kubernetes tab, which the right strip's icon opens.
    pub(crate) fn show_kubernetes(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Kubernetes, cx);
    }

    /// Shows the Argo CD tab, which the right strip's icon opens.
    pub(crate) fn show_argocd(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::ArgoCd, cx);
    }

    /// Shows the Grafana tab, which the right strip's icon opens.
    pub(crate) fn show_grafana(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Grafana, cx);
    }

    /// Shows the Security tab, which the right strip's icon opens.
    pub(crate) fn show_security(&mut self, cx: &mut Context<Self>) {
        self.select_tab(Tab::Security, cx);
    }

    /// Shows the issues of one source, which the status bar's GitHub and
    /// Linear icons open.
    pub(crate) fn show_source(
        &mut self,
        provider: crate::orchestrator::Provider,
        cx: &mut Context<Self>,
    ) {
        self.select_tab(Tab::Issues, cx);
        self.filters.provider = Some(provider);
        self.refresh_rows();
        cx.notify();
    }
}
