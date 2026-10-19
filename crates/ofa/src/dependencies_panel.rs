//! The dialog that offers a newer Herdr and the installed Claude plugins'
//! updates, each run only when its button is clicked.
use crate::i18n::{tr, trf};
use crate::{HerdrWindow, dependencies, menu::Page};
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// Opens the dialog over the window, from the startup check or a menu.
    pub(crate) fn open_dependencies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open_menu(window, cx) {
            return;
        }
        self.menu.page = Some(Page::Dependencies);
        cx.notify();
    }

    fn start_dependency_action(
        &mut self,
        action: impl FnOnce() -> dependencies::Result<String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.dependencies.busy {
            return;
        }
        self.dependencies.busy = true;
        self.dependencies.message = None;
        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { action() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.dependencies.busy = false;
                this.dependencies.message = Some(match outcome {
                    Ok(message) => message,
                    Err(error) => error.to_string(),
                });
                cx.notify();
            });
        });
        self.dependencies.task = Some(task);
        cx.notify();
    }

    pub(super) fn start_herdr_update(&mut self, cx: &mut Context<Self>) {
        self.start_dependency_action(
            || {
                dependencies::update_herdr()?;
                Ok(
                    tr("Herdr is updated. Restart the Herdr daemon to run the new version.")
                        .to_owned(),
                )
            },
            cx,
        );
    }

    pub(super) fn start_plugin_update(&mut self, cx: &mut Context<Self>) {
        let Some(ids) = self
            .dependencies
            .report
            .as_ref()
            .map(|report| report.plugins.clone())
        else {
            return;
        };
        let count = ids.len();
        // The plugins are a snapshot of the list the check read, so the
        // action updates exactly what the dialog showed.
        self.start_dependency_action(
            move || {
                dependencies::update_plugins(&ids)?;
                Ok(trf(
                    "{} plugins are updated. Restart Claude Code to use them.",
                    &[&count],
                ))
            },
            cx,
        );
    }

    pub(super) fn render_dependencies(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let report = self.dependencies.report.clone().unwrap_or_default();
        let busy = self.dependencies.busy;
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px(px(12.))
                .py(px(6.))
                .rounded(px(crate::config::corners::CONTROL))
                .border_1()
                .border_color(rgb(theme.foreground))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.active)))
        };
        div()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .debug_selector(|| "dependencies-dialog".into())
            .child(
                div()
                    .text_size(px(self.config.ui.size * 1.35))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Updates available")),
            )
            .when_some(report.herdr.clone(), |panel, herdr| {
                panel.child(div().child(trf(
                    "Herdr {} is available; you have {}.",
                    &[&herdr.latest, &herdr.current],
                )))
            })
            .when(!report.plugins.is_empty(), |panel| {
                panel.child(div().text_color(rgb(theme.subtext())).child(trf(
                    "{} Claude Code plugins are installed and can be updated.",
                    &[&report.plugins.len()],
                )))
            })
            .when_some(self.dependencies.message.clone(), |panel, message| {
                panel.child(div().bg(rgb(theme.active)).p(px(8.)).child(message))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("dependencies-later").child(tr("Later")).on_click(
                            cx.listener(|this, _, window, cx| this.dismiss_menu(window, cx)),
                        ),
                    )
                    .when(report.herdr.is_some() && !busy, |row| {
                        row.child(
                            button("dependencies-herdr")
                                .child(tr("Update Herdr"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.start_herdr_update(cx)),
                                ),
                        )
                    })
                    .when(!report.plugins.is_empty() && !busy, |row| {
                        row.child(
                            button("dependencies-plugins")
                                .child(tr("Update plugins"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.start_plugin_update(cx)),
                                ),
                        )
                    }),
            )
    }
}
