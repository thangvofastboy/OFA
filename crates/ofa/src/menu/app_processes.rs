//! The app's processes: this app and every process it started (language
//! servers, debug adapters, the tools it runs), each with its CPU and memory
//! refreshed while the dialog is open, and an End button that asks before
//! signalling exactly that process. The app's own row has no button: quitting
//! is the app's to do. Terminals are the daemon's, not listed here; a pane's
//! own processes are in its menu.
//!
//! It opens as a drawer down the window's left side, as System Monitor
//! lists processes: headers that sort each parent's children by name, pid,
//! CPU or memory (`order`), parents that collapse, and an icon to end one.
mod order;
mod render;

pub(crate) use order::{Column, Sort};
pub(crate) use render::DRAWER_WIDTH;

use super::Page;
use crate::i18n::tr;
use crate::{
    HerdrWindow,
    processes::{Identity, Listing, Outcome, Refusal, Row, Update, Watch},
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
    sort: Sort,
    /// Parents whose children are folded away.
    collapsed: std::collections::HashSet<Identity>,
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
            sort: Sort::default(),
            collapsed: std::collections::HashSet::new(),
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

    fn sort_app_processes(&mut self, column: Column, cx: &mut Context<Self>) {
        if let Some(processes) = &mut self.menu.app_processes {
            processes.sort = processes.sort.clicked(column);
            cx.notify();
        }
    }

    fn fold_app_process(&mut self, identity: Identity, cx: &mut Context<Self>) {
        if let Some(processes) = &mut self.menu.app_processes {
            if !processes.collapsed.remove(&identity) {
                processes.collapsed.insert(identity);
            }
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
}

#[cfg(test)]
mod tests;
