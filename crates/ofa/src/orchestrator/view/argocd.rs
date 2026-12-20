//! The Argo CD tab: the applications the user's `argocd` login lists, with
//! their sync and health in colour. Details and diff open in a terminal tab;
//! sync takes two clicks, and the second opens a tab that runs it visibly. A
//! read runs on a worker and is fenced by a counter, so an older answer never
//! replaces a newer one. The list is read again every 30 s, only while the
//! tab is on screen and the app is in front.

use super::{
    Event, OrchestratorView,
    look::{GREEN, RED, YELLOW},
    rows::Tab,
};
use crate::argocd::{self, Action, App, Health, Launch, SyncState};
use gpui::{prelude::*, *};
use std::time::Duration;

/// How often the applications are read again while the tab is shown.
const REFRESH: Duration = Duration::from_secs(30);

/// What the tab knows of Argo CD.
#[derive(Default)]
pub(super) struct Argo {
    pub(super) apps: Vec<App>,
    pub(super) error: Option<String>,
    pub(super) loading: bool,
    /// Counts reads, so an answer to an older one is dropped.
    pub(super) asked: u64,
    /// Whether the list has been read once; the tab reads it on first show.
    pub(super) started: bool,
    /// The application whose sync waits for its second click.
    pub(super) confirm_sync: Option<String>,
    pub(super) refresh: Option<Task<()>>,
}

impl OrchestratorView {
    /// Reads the list the first time the tab shows, and keeps it fresh while
    /// it is on screen.
    pub(super) fn ensure_argocd(&mut self, cx: &mut Context<Self>) {
        if !self.argocd.started {
            self.argocd.started = true;
            self.read_argocd(cx);
        }
        if self.argocd.refresh.is_none() {
            self.argocd.refresh = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(REFRESH).await;
                    let read = this.update(cx, |this, cx| {
                        // Selected is not enough: a closed drawer keeps its view.
                        let shown = this.tab == Tab::ArgoCd
                            && this.tab.shown(&this.right_bar)
                            && this.visible
                            && crate::power::foreground();
                        if shown && !this.argocd.loading {
                            this.read_argocd(cx);
                        }
                    });
                    if read.is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// Starts a read and returns its number.
    pub(super) fn argo_ask(&mut self, cx: &mut Context<Self>) -> u64 {
        self.argocd.asked = self.argocd.asked.wrapping_add(1);
        self.argocd.loading = true;
        cx.notify();
        self.argocd.asked
    }

    pub(super) fn read_argocd(&mut self, cx: &mut Context<Self>) {
        let asked = self.argo_ask(cx);
        let task = cx
            .background_executor()
            .spawn(async move { argocd::apps() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| this.argo_answer(asked, result, cx));
        })
        .detach();
    }

    /// Ends read `asked` with `result`, if it is still the latest. A pending
    /// sync is disarmed: what it was armed against may have changed, so a
    /// sync is never confirmed against a state the user did not see.
    pub(super) fn argo_answer(
        &mut self,
        asked: u64,
        result: argocd::Result<Vec<App>>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.argocd.asked != asked {
            return false;
        }
        self.argocd.loading = false;
        self.argocd.confirm_sync = None;
        match result {
            Ok(apps) => {
                self.argocd.error = None;
                self.argocd.apps = apps;
            }
            Err(error) => self.argocd.error = Some(error.to_string()),
        }
        cx.notify();
        true
    }

    /// The Refresh button: reads the list unless a read is under way.
    pub(super) fn refresh_argocd(&mut self, cx: &mut Context<Self>) {
        if !self.argocd.loading {
            self.read_argocd(cx);
        }
    }

    /// Details and diff open at once. Sync asks again first: the first click
    /// arms it, the second opens the tab that runs it.
    fn argo_action(&mut self, action: Action, app: &str, cx: &mut Context<Self>) {
        if action == Action::Sync && self.argocd.confirm_sync.as_deref() != Some(app) {
            self.argocd.confirm_sync = Some(app.to_owned());
            cx.notify();
            return;
        }
        self.argocd.confirm_sync = None;
        cx.emit(Event::OpenArgo(Box::new(Launch {
            action,
            app: app.to_owned(),
        })));
        cx.notify();
    }

    pub(super) fn render_argocd(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let argo = &self.argocd;
        let status = match (&argo.error, argo.loading) {
            (Some(error), _) => div()
                .debug_selector(|| "argocd-error".into())
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(rgb(look.hue(RED))).child(error.clone()))
                .child(look.muted(crate::i18n::tr(
                    "Not logged in? Run `argocd login <server>` in a terminal, then refresh.",
                ))),
            (None, true) if argo.apps.is_empty() => {
                look.muted(crate::i18n::tr("Reading Argo CD\u{2026}"))
            }
            (None, _) => look.muted(crate::i18n::trf("{} applications", &[&argo.apps.len()])),
        };
        let rows = argo.apps.iter().enumerate().map(|(index, app)| {
            let sync = match app.sync {
                SyncState::Synced => GREEN,
                SyncState::OutOfSync => YELLOW,
                SyncState::Unknown => RED,
            };
            let health = match app.health {
                Health::Healthy => GREEN,
                Health::Progressing => YELLOW,
                Health::Degraded | Health::Missing | Health::Unknown => RED,
            };
            let name = app.name.clone();
            let button = |action: Action, id: &'static str, label: SharedString| {
                let name = name.clone();
                look.button((id, index), label, false)
                    .debug_selector(move || format!("{id}-{index}"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.argo_action(action, &name, cx)),
                    )
            };
            let armed = argo.confirm_sync.as_deref() == Some(app.name.as_str());
            let sync_label: SharedString = match (armed, app.revision.is_empty()) {
                // A multi-source app has no single revision to name.
                (true, true) => crate::i18n::tr("Confirm sync").into(),
                (true, false) => crate::i18n::trf("Confirm sync to {}", &[&app.revision]).into(),
                (false, _) => crate::i18n::tr("Sync").into(),
            };
            div()
                .id(("argocd-app", index))
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .border_b_1()
                .border_color(rgb(theme.active))
                .child(div().flex_1().min_w_0().truncate().child(app.name.clone()))
                .child(look.muted(app.project.clone()).flex_none().w(px(90.)))
                .child(
                    look.mono(app.revision.clone())
                        .flex_none()
                        .w(px(80.))
                        .truncate(),
                )
                .child(
                    look.muted(app.namespace.clone())
                        .flex_none()
                        .w(px(90.))
                        .truncate(),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(120.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(look.dot(look.hue(sync), 7.))
                        .child(look.muted(crate::i18n::tr(app.sync.label()))),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(120.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(look.dot(look.hue(health), 7.))
                        .child(look.muted(crate::i18n::tr(app.health.label()))),
                )
                .child(button(
                    Action::Details,
                    "argocd-details",
                    crate::i18n::tr("Details").into(),
                ))
                .child(button(
                    Action::Diff,
                    "argocd-diff",
                    crate::i18n::tr("Diff").into(),
                ))
                .child(button(Action::Sync, "argocd-sync", sync_label))
        });
        div()
            .id("orchestrator-argocd")
            .debug_selector(|| "orchestrator-argocd".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(look.small())
            .child(
                look.icon_button("argocd-refresh", "icons/refresh.svg")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_argocd(cx))),
            )
            .child(status)
            .children(rows)
            .into_any_element()
    }
}
