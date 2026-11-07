//! The Grafana tab: the alerts firing now on the configured server, and a
//! dashboard search. The token is read on the worker and never kept by the
//! view. Reads run on a worker and are fenced by a counter. The alerts repeat
//! every 60 s, only while the tab is on screen and the app is in front.

use super::{
    Event, OrchestratorView,
    look::{RED, age},
    rows::Tab,
};
use crate::grafana::{self, Alert, Dashboard};
use crate::search_input::SearchInput;
use gpui::{prelude::*, *};
use std::time::Duration;

/// How often the alerts are read again while the tab is shown.
const REFRESH: Duration = Duration::from_secs(60);

/// What the tab knows of Grafana.
#[derive(Default)]
pub(super) struct Gf {
    /// The configured server, from `[grafana] url`, as the window last set it.
    pub(super) url: String,
    pub(super) alerts: Vec<Alert>,
    pub(super) dashboards: Vec<Dashboard>,
    pub(super) error: Option<String>,
    pub(super) loading: bool,
    /// Counts reads, so an answer to an older one is dropped.
    pub(super) asked: u64,
    /// Whether the alerts have been read once; the tab reads them on first show.
    pub(super) started: bool,
    pub(super) query: Option<Entity<SearchInput>>,
    pub(super) refresh: Option<Task<()>>,
}

impl OrchestratorView {
    /// Reads the alerts the first time the tab shows, and keeps them fresh
    /// while it is on screen.
    pub(super) fn ensure_grafana(&mut self, cx: &mut Context<Self>) {
        if self.grafana.query.is_none() {
            let (font, theme) = (self.look.ui.clone(), self.look.theme.clone());
            let field = cx.new(|cx| {
                let mut field = SearchInput::new(cx);
                field.set_placeholder(crate::i18n::tr("Search dashboards"), cx);
                field.set_appearance(font, theme, cx);
                field
            });
            self.grafana.query = Some(field);
        }
        if !self.grafana.started {
            self.grafana.started = true;
            self.read_grafana_alerts(cx);
        }
        if self.grafana.refresh.is_none() {
            self.grafana.refresh = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(REFRESH).await;
                    let read = this.update(cx, |this, cx| {
                        let shown =
                            this.tab == Tab::Grafana && this.visible && crate::power::foreground();
                        if shown && !this.grafana.loading {
                            this.read_grafana_alerts(cx);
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
    pub(super) fn grafana_ask(&mut self, cx: &mut Context<Self>) -> u64 {
        self.grafana.asked = self.grafana.asked.wrapping_add(1);
        self.grafana.loading = true;
        cx.notify();
        self.grafana.asked
    }

    /// The configured server as a parsed address, or why there is none.
    fn grafana_base(&self) -> std::result::Result<url::Url, String> {
        if self.grafana.url.is_empty() {
            return Err(grafana::Error::NoUrl.to_string());
        }
        crate::config::grafana::parse(&self.grafana.url).map_err(|error| error.to_string())
    }

    pub(super) fn read_grafana_alerts(&mut self, cx: &mut Context<Self>) {
        let base = match self.grafana_base() {
            Ok(base) => base,
            Err(error) => {
                self.grafana.error = Some(error);
                self.grafana.alerts.clear();
                cx.notify();
                return;
            }
        };
        let asked = self.grafana_ask(cx);
        let task = cx.background_executor().spawn(async move {
            let token = grafana::token()?;
            grafana::alerts(&base, &token)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| this.grafana_answer(asked, result, cx));
        })
        .detach();
    }

    /// Searches the dashboards whose title matches the field.
    pub(super) fn search_grafana(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.grafana.query.clone() else {
            return;
        };
        let query = field.read(cx).text().trim().to_owned();
        if query.is_empty() {
            return;
        }
        let base = match self.grafana_base() {
            Ok(base) => base,
            Err(error) => {
                self.grafana.error = Some(error);
                cx.notify();
                return;
            }
        };
        let asked = self.grafana_ask(cx);
        let task = cx.background_executor().spawn(async move {
            let token = grafana::token()?;
            grafana::search(&base, &token, &query)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.grafana.asked != asked {
                    return;
                }
                this.grafana.loading = false;
                match result {
                    Ok(found) => {
                        this.grafana.error = None;
                        this.grafana.dashboards = found;
                    }
                    Err(error) => this.grafana.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ends read `asked` with `alerts`, if it is still the latest. A search's
    /// answer is kept apart, so an alert read never blanks the results.
    pub(super) fn grafana_answer(
        &mut self,
        asked: u64,
        result: grafana::Result<Vec<Alert>>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.grafana.asked != asked {
            return false;
        }
        self.grafana.loading = false;
        match result {
            Ok(alerts) => {
                self.grafana.error = None;
                self.grafana.alerts = alerts;
            }
            Err(error) => self.grafana.error = Some(error.to_string()),
        }
        cx.notify();
        true
    }

    /// Opens a dashboard's page on the configured server in a browser tab.
    fn open_dashboard(&mut self, path: &str, cx: &mut Context<Self>) {
        let Ok(base) = self.grafana_base() else {
            return;
        };
        let full = format!("{}{}", base.as_str().trim_end_matches('/'), path);
        cx.emit(Event::OpenUrl(full));
    }

    pub(super) fn render_grafana(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let grafana = &self.grafana;
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                look.icon_button("grafana-refresh", "icons/refresh.svg")
                    .on_click(cx.listener(|this, _, _, cx| {
                        // A read under way is left to finish: a refresh now would
                        // drop a search's results.
                        if !this.grafana.loading {
                            this.read_grafana_alerts(cx);
                        }
                    })),
            )
            .children(grafana.query.clone().map(|field| {
                div()
                    .flex_1()
                    .min_w_0()
                    .border_1()
                    .rounded(px(crate::config::corners::control()))
                    .border_color(rgb(theme.active))
                    .child(field)
            }))
            .child(
                look.button("grafana-search", crate::i18n::tr("Search"), false)
                    .on_click(cx.listener(|this, _, _, cx| this.search_grafana(cx))),
            );
        let status = match (&grafana.error, grafana.loading) {
            (Some(error), _) => div()
                .debug_selector(|| "grafana-error".into())
                .text_color(rgb(look.hue(RED)))
                .child(error.clone()),
            (None, true) => look.muted(crate::i18n::tr("Reading Grafana\u{2026}")),
            (None, false) => look.muted(crate::i18n::trf(
                "{} firing alerts",
                &[&grafana.alerts.len()],
            )),
        };
        let now = chrono::Utc::now();
        let alerts = grafana.alerts.iter().enumerate().map(|(index, alert)| {
            div()
                .id(("grafana-alert", index))
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .border_b_1()
                .border_color(rgb(theme.active))
                .child(look.dot(look.hue(RED), 7.))
                .child(
                    div()
                        .flex_none()
                        .w(px(160.))
                        .truncate()
                        .child(SharedString::from(alert.name.clone())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(alert.summary.clone())),
                )
                .child(look.muted(age(alert.since, now)).flex_none().w(px(40.)))
        });
        let dashboards = grafana
            .dashboards
            .iter()
            .enumerate()
            .map(|(index, dashboard)| {
                let path = dashboard.url.clone();
                div()
                    .id(("grafana-dashboard", index))
                    .py_1()
                    .cursor_pointer()
                    .hover(|row| row.bg(rgb(theme.active)))
                    .child(SharedString::from(dashboard.title.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_dashboard(&path, cx)))
            });
        div()
            .id("orchestrator-grafana")
            .debug_selector(|| "orchestrator-grafana".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(look.small())
            .child(header)
            .child(status)
            .children(alerts)
            .children(dashboards)
            .into_any_element()
    }
}
