//! The app's processes: this app and every process it started (language
//! servers, debug adapters, the tools it runs), each with its CPU and memory
//! refreshed while the dialog is open, and an End button that asks before
//! signalling exactly that process. The app's own row has no button: quitting
//! is the app's to do. Terminals are the daemon's, not listed here; a pane's
//! own processes are in its menu.
use super::Page;
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow,
    processes::{Identity, Listing, Outcome, Refusal, Row, Update, Watch, cpu_text, memory_text},
};
use gpui::{prelude::*, *};

/// The dialog's state, kept while it is open.
pub(crate) struct AppProcesses {
    /// None once the list stopped updating.
    watch: Option<Watch>,
    listing: Option<Listing>,
    /// The process whose End button was pressed, waiting on the user.
    confirming: Option<Identity>,
    /// A kill is with the worker.
    ending: bool,
    error: Option<String>,
    /// What the last kill did.
    report: Option<String>,
    scroll: ScrollHandle,
}

impl AppProcesses {
    fn new(watch: Watch) -> Self {
        Self {
            watch: Some(watch),
            listing: None,
            confirming: None,
            ending: false,
            error: None,
            report: None,
            scroll: ScrollHandle::new(),
        }
    }

    fn apply(&mut self, update: Update) {
        match update {
            Update::Listing(Ok(listing)) => {
                // A process that exited, or whose pid now names another, is
                // no longer offered for ending.
                if self
                    .confirming
                    .is_some_and(|identity| !listing.contains(identity))
                {
                    self.confirming = None;
                }
                self.listing = Some(listing);
                self.error = None;
            }
            Update::Listing(Err(error)) => self.error = Some(describe(&error)),
            Update::Killed(outcomes) => {
                self.ending = false;
                self.confirming = None;
                self.report = outcomes.first().map(|(_, outcome)| report(*outcome));
            }
        }
    }

    fn row(&self, identity: Identity) -> Option<&Row> {
        self.listing
            .as_ref()?
            .rows
            .iter()
            .find(|row| row.entry.identity == identity)
    }
}

/// The display boundary: the message, then each cause.
fn describe(error: &crate::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push(' ');
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

pub(super) fn report(outcome: Outcome) -> String {
    match outcome {
        Outcome::Signalled => tr("Asked the process to quit.").to_owned(),
        Outcome::Refused(Refusal::Exited) => tr("The process had already exited.").to_owned(),
        Outcome::Refused(Refusal::Root | Refusal::Elsewhere | Refusal::RootExited) => {
            tr("The process is no longer this app's, left running.").to_owned()
        }
        Outcome::Failed => tr("The process could not be signalled.").to_owned(),
    }
}

impl HerdrWindow {
    pub(crate) fn open_app_processes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Watch::app() {
            Ok(watch) => self.show_app_processes(watch, window, cx),
            Err(error) => {
                self.menu.error = Some(describe(&error));
                cx.notify();
            }
        }
    }

    pub(super) fn show_app_processes(
        &mut self,
        watch: Watch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu.app_processes = Some(AppProcesses::new(watch));
        self.menu.page = Some(Page::AppProcesses);
        self.menu.error = None;
        window.focus(&self.menu.focus, cx);
        cx.notify();
    }

    /// Takes the worker's answers while the dialog is open, and stops the
    /// worker once it closes. Runs every window tick.
    pub(crate) fn poll_app_processes(&mut self, cx: &mut Context<Self>) {
        if self.menu.page != Some(Page::AppProcesses) {
            self.menu.app_processes = None;
            return;
        }
        let Some(processes) = &mut self.menu.app_processes else {
            return;
        };
        let mut changed = false;
        while let Some(watch) = &processes.watch {
            match watch.try_update() {
                Ok(Some(update)) => {
                    processes.apply(update);
                    changed = true;
                }
                Ok(None) => break,
                Err(error) => {
                    processes.watch = None;
                    processes.ending = false;
                    processes.error = Some(describe(&error));
                    changed = true;
                }
            }
        }
        if changed {
            cx.notify();
        }
    }

    fn ask_end_app_process(&mut self, identity: Identity, cx: &mut Context<Self>) {
        if let Some(processes) = &mut self.menu.app_processes
            && !processes.ending
        {
            processes.confirming = Some(identity);
            processes.report = None;
            cx.notify();
        }
    }

    fn cancel_end_app_process(&mut self, cx: &mut Context<Self>) {
        if let Some(processes) = &mut self.menu.app_processes {
            processes.confirming = None;
            cx.notify();
        }
    }

    fn end_app_process(&mut self, cx: &mut Context<Self>) {
        let Some(processes) = &mut self.menu.app_processes else {
            return;
        };
        let Some(identity) = processes.confirming.filter(|_| !processes.ending) else {
            return;
        };
        let sent = processes
            .watch
            .as_ref()
            .ok_or(crate::Error::ProcessesStopped)
            .and_then(|watch| watch.kill(vec![identity]));
        match sent {
            Ok(()) => processes.ending = true,
            Err(error) => {
                processes.confirming = None;
                processes.error = Some(describe(&error));
            }
        }
        cx.notify();
    }

    pub(crate) fn app_processes_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.prevent_default();
        let confirming = self
            .menu
            .app_processes
            .as_ref()
            .is_some_and(|processes| processes.confirming.is_some());
        match event.keystroke.key.as_str() {
            "escape" if confirming => self.cancel_end_app_process(cx),
            "enter" if confirming => self.end_app_process(cx),
            "escape" => self.dismiss_menu(window, cx),
            _ => {}
        }
    }

    pub(super) fn render_app_processes(&self, cx: &mut Context<Self>) -> Div {
        let Some(processes) = &self.menu.app_processes else {
            return div();
        };
        let theme = &self.theme;
        let muted = rgb(theme.muted);
        let header = div()
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("App Processes")),
            )
            .when_some(processes.listing.as_ref(), |header, listing| {
                header.child(
                    div()
                        .debug_selector(|| "app-processes-total".into())
                        .flex_none()
                        .text_color(muted)
                        .child(format!(
                            "{} · {}",
                            cpu_text(Some(listing.cpu)),
                            memory_text(listing.memory)
                        )),
                )
            });
        let mut list = div()
            .id("app-processes-list")
            .debug_selector(|| "app-processes-list".into())
            .flex()
            .flex_col()
            .max_h(px(420.))
            .overflow_y_scroll()
            .track_scroll(&processes.scroll);
        match &processes.listing {
            None if processes.error.is_none() => {
                list = list.child(div().text_color(muted).child(tr("Listing processes…")));
            }
            None => {}
            Some(listing) => {
                let root = listing.root();
                for (index, row) in listing.rows.iter().enumerate() {
                    list = list.child(self.app_process_row(
                        index,
                        row,
                        Some(row.entry.identity) != root,
                        processes,
                        cx,
                    ));
                }
                if listing.hidden > 0 {
                    list = list.child(
                        div()
                            .px(px(6.))
                            .text_color(muted)
                            .child(trf("{} more not shown", &[&listing.hidden])),
                    );
                }
            }
        }
        let status = processes
            .error
            .clone()
            .or_else(|| processes.ending.then(|| tr("Ending processes…").to_owned()))
            .or_else(|| processes.report.clone());
        div()
            .debug_selector(|| "app-processes".into())
            .w(px(620.))
            .max_w_full()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(header)
            .child(div().text_color(muted).child(tr(
                "This app and the processes it started, such as language servers and debug adapters. Terminals belong to Herdr: a pane's processes are in its menu.",
            )))
            .child(list)
            .children(processes.confirming.and_then(|identity| {
                let row = processes.row(identity)?;
                Some(self.app_process_confirmation(row, processes.ending, cx))
            }))
            .when_some(status, |body, status| {
                body.child(
                    div()
                        .debug_selector(|| "app-processes-status".into())
                        .text_color(muted)
                        .child(status),
                )
            })
    }

    fn app_process_row(
        &self,
        index: usize,
        row: &Row,
        endable: bool,
        processes: &AppProcesses,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let muted = rgb(theme.muted);
        let identity = row.entry.identity;
        let waiting = processes.confirming == Some(identity);
        div()
            .id(("app-process", index))
            .debug_selector(move || format!("app-process-{index}"))
            .min_h(px(self.config.ui.line_height() + 8.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(crate::config::corners::CONTROL))
            .when(waiting, |line| line.bg(rgb(theme.active)))
            .hover(|line| line.bg(rgb(theme.active)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(12. * row.depth.min(8) as f32))
                    .flex()
                    .gap(px(6.))
                    .overflow_hidden()
                    .child(div().flex_none().child(row.entry.name.clone()))
                    .when(!endable, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .text_color(crate::menu::accent(theme))
                                .child(tr("this app")),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(muted)
                            .child(row.entry.command.clone()),
                    ),
            )
            .child(
                div()
                    .w(px(52.))
                    .flex_none()
                    .text_right()
                    .text_color(muted)
                    .child(identity.pid.to_string()),
            )
            .child(
                div()
                    .w(px(48.))
                    .flex_none()
                    .text_right()
                    .child(cpu_text(row.entry.cpu)),
            )
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .text_right()
                    .child(memory_text(row.entry.memory)),
            )
            .child(
                div()
                    .id(("app-process-end", index))
                    .debug_selector(move || format!("app-process-end-{index}"))
                    .w(px(44.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .rounded(px(crate::config::corners::SMALL))
                    .when(endable, |button| {
                        button
                            .text_color(crate::menu::danger(theme))
                            .cursor_pointer()
                            .hover(|button| button.bg(rgb(theme.surface)))
                            .child(tr("End"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ask_end_app_process(identity, cx)
                            }))
                    }),
            )
    }

    fn app_process_confirmation(&self, row: &Row, ending: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let button = |selector: &'static str| {
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .px(px(12.))
                .py(px(6.))
                .rounded(px(crate::config::corners::CONTROL))
                .cursor_pointer()
        };
        div()
            .debug_selector(|| "app-processes-confirm".into())
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(crate::config::corners::CONTROL))
            .border_1()
            .border_color(crate::menu::danger(theme))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf("End {} (pid {})?", &[&row.entry.name, &row.entry.identity.pid])),
            )
            .child(div().text_color(rgb(theme.subtext())).child(tr(
                "It is asked to quit (SIGTERM) and may lose unsaved work. A language server ended here starts again only when the app does; a debug session ends.",
            )))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("app-processes-cancel")
                            .border_1()
                            .border_color(rgb(theme.active))
                            .hover(|s| s.bg(rgb(theme.active)))
                            .child(tr("Cancel"))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.cancel_end_app_process(cx)),
                            ),
                    )
                    .child(
                        button("app-processes-end")
                            .bg(rgb(theme.active))
                            .text_color(crate::menu::danger(theme))
                            .when(ending, |button| button.opacity(0.5))
                            .child(tr("End Process"))
                            .on_click(cx.listener(|this, _, _, cx| this.end_app_process(cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests;
