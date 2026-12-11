//! Choosing a tab, and which tabs the strip lists: the integration tabs only
//! while their right-bar icon is on, so no one without kubectl sees one.

use super::{OrchestratorView, rows::Tab};
use gpui::Context;

impl OrchestratorView {
    pub(super) fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::Board {
            // The labels the active company's autopilot treats as ready.
            self.ready_labels = crate::company::active(cx).autopilot.ready_labels.clone();
        }
        match tab {
            Tab::Skills => self.load_skills(cx),
            Tab::Companies => self.ensure_companies(cx),
            Tab::Notes => self.ensure_notes(cx),
            Tab::Lessons => self.ensure_lessons(cx),
            Tab::Databases => self.ensure_databases(cx),
            Tab::Files => self.reload_files(cx),
            Tab::Kubernetes => self.ensure_kubernetes(cx),
            Tab::ArgoCd => self.ensure_argocd(cx),
            Tab::Grafana => self.ensure_grafana(cx),
            Tab::Security => self.ensure_security(cx),
            Tab::Issues | Tab::PullRequests | Tab::Runs | Tab::Board => {}
        }
        self.tab = tab;
        // A pending sync or fix confirm is for the tab it was armed on.
        self.argocd.confirm_sync = None;
        self.security.confirm_fix = None;
        self.selected = None;
        self.sort_open = false;
        self.refresh_rows();
        cx.notify();
    }

    /// The tabs the strip shows and Tab cycles through, in order. The tab
    /// shown now stays listed, as `show_*` may open a hidden one; a hidden
    /// integration tab is not refreshed.
    pub(super) fn shown_tabs(&self) -> Vec<Tab> {
        Tab::ALL
            .iter()
            .copied()
            .filter(|&tab| tab == self.tab || tab.shown(&self.right_bar))
            .collect()
    }

    /// Takes whether the view is on screen, which the integration tabs'
    /// refreshes wait for.
    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        // Gone from sight, a pending sync is forgotten: the user would come
        // back to an armed button against a state they no longer see.
        if self.visible && !visible {
            self.argocd.confirm_sync = None;
            self.security.confirm_fix = None;
        }
        let reopened = !self.visible && visible;
        self.visible = visible;
        // Back on screen, a tab read before is read again rather than shown
        // up to one refresh period stale.
        if reopened && self.tab.shown(&self.right_bar) {
            match self.tab {
                Tab::Kubernetes if self.kubernetes.started => self.refresh_kubernetes(cx),
                Tab::ArgoCd if self.argocd.started && !self.argocd.loading => self.read_argocd(cx),
                Tab::Grafana if self.grafana.started && !self.grafana.loading => {
                    self.read_grafana_alerts(cx)
                }
                Tab::Security if self.security.started && !self.security.loading => {
                    self.read_security(cx)
                }
                _ => {}
            }
        }
    }

    /// Takes the server the Grafana tab reads, from `[grafana] url`. A new
    /// server drops what the old one answered.
    pub(crate) fn set_grafana_url(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.grafana.url != url {
            self.grafana.url = url.to_owned();
            self.grafana.alerts.clear();
            self.grafana.dashboards.clear();
            self.grafana.error = None;
            // An answer still on its way is from the old server: drop it, and
            // read the new one if the tab has read before.
            self.grafana.asked = self.grafana.asked.wrapping_add(1);
            self.grafana.loading = false;
            self.grafana.searched = self.grafana.searched.wrapping_add(1);
            self.grafana.searching = false;
            if self.grafana.started {
                self.read_grafana_alerts(cx);
            }
            cx.notify();
        }
    }

    /// Takes the window's `[right_bar]`, which says which integration tabs
    /// the strip lists. Turning off the icon of the tab shown leaves it, so
    /// its refresh stops and an armed sync is dropped.
    pub(crate) fn set_right_bar(
        &mut self,
        right_bar: crate::config::RightBar,
        cx: &mut Context<Self>,
    ) {
        if right_bar != self.right_bar {
            self.right_bar = right_bar;
            if !self.tab.shown(&right_bar) {
                self.select_tab(Tab::Issues, cx);
            }
            cx.notify();
        }
    }
}
