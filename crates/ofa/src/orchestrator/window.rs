//! The orchestrator in a window of its own. The same view entity a tab
//! hosted moves into it; the main window keeps polling it and feeding it the
//! theme, live agents, and GitHub account from its tick, and acts on its
//! events, until the window closes. The window closes with the main window
//! that hosts it, since nothing else would poll it or act on its events.

use super::{OrchestratorView, tab::Orchestrator};
use crate::{
    HerdrWindow,
    browser::{Store, TabId},
    i18n::tr,
    window::Flash,
};
use gpui::{prelude::*, *};

/// A window's root: its title bar and the view.
pub(crate) struct OrchestratorWindow {
    view: Entity<OrchestratorView>,
}

impl Render for OrchestratorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.view.read(cx).theme().clone();
        let header = crate::titlebar::header(&theme, window, |window, _| window.remove_window());
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme.background))
            .children(header)
            .child(div().flex_1().min_h_0().flex().child(self.view.clone()))
    }
}

/// An orchestrator moved into its own window.
pub(crate) struct Detached {
    pub(super) orchestrator: Orchestrator,
    pub(super) window: AnyWindowHandle,
}

#[cfg(test)]
impl Detached {
    pub(crate) fn window(&self) -> AnyWindowHandle {
        self.window
    }
}

impl HerdrWindow {
    /// Moves tab `id`'s view into a window of its own and closes the tab.
    pub(crate) fn detach_orchestrator(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(orchestrator) = self.orchestrators.remove(&id) else {
            return;
        };
        let view = orchestrator.view.clone();
        let bounds = Bounds::centered(None, size(px(1180.), px(760.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.), px(400.))),
                titlebar: Some(crate::titlebar::options(tr("Orchestrator"))),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                ..Default::default()
            },
            |_, cx| cx.new(|_| OrchestratorWindow { view: view.clone() }),
        );
        match opened {
            Ok(handle) => {
                view.update(cx, |view, cx| view.set_detached(true, cx));
                Store::update(cx, |store| store.detach(id));
                self.detached_orchestrators.insert(
                    id,
                    Detached {
                        orchestrator,
                        window: handle.into(),
                    },
                );
            }
            Err(error) => {
                tracing::error!(%error, "could not open an Orchestrator window");
                self.orchestrators.insert(id, orchestrator);
                self.show_flash(Flash::warning(tr("Could not open a new window")), cx);
            }
        }
    }

    /// Closes this window's detached orchestrators when it goes. Called once,
    /// as the window is made.
    pub(crate) fn close_orchestrator_windows_on_release(cx: &mut Context<Self>) {
        cx.on_release(|this, cx| {
            let windows: Vec<AnyWindowHandle> = this
                .detached_orchestrators
                .values()
                .map(|detached| detached.window)
                .collect();
            if windows.is_empty() {
                return;
            }
            cx.defer(move |cx| {
                for window in windows {
                    let _ = window.update(cx, |_, window, _| window.remove_window());
                }
            });
        })
        .detach();
    }

    /// Forgets detached views whose windows closed.
    pub(super) fn forget_closed_orchestrator_windows(&mut self, cx: &App) {
        let open: Vec<WindowId> = cx
            .windows()
            .iter()
            .map(AnyWindowHandle::window_id)
            .collect();
        self.detached_orchestrators
            .retain(|_, detached| open.contains(&detached.window.window_id()));
    }

    /// Tab or window `id`'s view, wherever it is hosted.
    pub(super) fn orchestrator_view(&self, id: TabId) -> Option<&Entity<OrchestratorView>> {
        self.orchestrators
            .get(&id)
            .map(|orchestrator| &orchestrator.view)
            .or_else(|| {
                self.detached_orchestrators
                    .get(&id)
                    .map(|detached| &detached.orchestrator.view)
            })
    }

    /// Every hosted orchestrator, in a tab or a window. A Tasks tab's view
    /// is left out: routines, gates and retries are for an orchestrator.
    pub(super) fn orchestrator_views(&self) -> Vec<(TabId, Entity<OrchestratorView>)> {
        self.hosted_views(false)
    }

    /// Every hosted view, Tasks tabs' included when `tasks`.
    pub(super) fn hosted_views(&self, tasks: bool) -> Vec<(TabId, Entity<OrchestratorView>)> {
        self.orchestrators
            .iter()
            .map(|(id, orchestrator)| (*id, orchestrator))
            .chain(
                self.detached_orchestrators
                    .iter()
                    .map(|(id, detached)| (*id, &detached.orchestrator)),
            )
            .filter(|(_, orchestrator)| tasks || !orchestrator.tasks_only)
            .map(|(id, orchestrator)| (id, orchestrator.view.clone()))
            .collect()
    }
}

impl HerdrWindow {
    /// Starts `gate` on run `run` in the orchestrator view listing it, for
    /// the user; `None` when no view of this window lists the run.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn start_gate(
        &mut self,
        run: &str,
        gate: crate::gates::GateKind,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), super::GateRefusal>> {
        let view = self
            .orchestrator_views()
            .into_iter()
            .map(|(_, view)| view)
            .find(|view| view.read(cx).lists_run(run))?;
        Some(view.update(cx, |view, cx| {
            view.start_gates(run, Some(gate), crate::policy::Actor::User, false, cx)
        }))
    }

    /// Opens the dispatch dialog again for the issue of run `run`, in the
    /// view listing it, and brings that view forward; `None` when no view
    /// of this window lists the run.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn open_retry(
        &mut self,
        run: &str,
        note: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), super::RetryRefusal>> {
        let (id, view) = self
            .orchestrator_views()
            .into_iter()
            .find(|(_, view)| view.read(cx).lists_run(run))?;
        let outcome = view.update(cx, |view, cx| view.retry_run(run, note, window, cx));
        if outcome.is_ok() {
            if self.orchestrators.contains_key(&id) {
                self.show_browser_tab(id, window, cx);
            } else if let Some(detached) = self.detached_orchestrators.get(&id) {
                let handle = detached.window;
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| window.activate_window());
                });
            }
        }
        Some(outcome)
    }

    /// Starts every gate on run `run` in the orchestrator view listing it,
    /// for the user who approved it; `None` when no view of this window
    /// lists the run.
    pub(crate) fn start_all_gates(
        &mut self,
        run: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), super::GateRefusal>> {
        let view = self
            .orchestrator_views()
            .into_iter()
            .map(|(_, view)| view)
            .find(|view| view.read(cx).lists_run(run))?;
        Some(view.update(cx, |view, cx| {
            view.start_gates(run, None, crate::policy::Actor::User, true, cx)
        }))
    }
}
