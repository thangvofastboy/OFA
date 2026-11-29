//! The startup dialog for what OFA works with: a newer Herdr, the installed
//! Claude plugins, and the programs this machine lacks. Every action runs only
//! when its button is clicked, and an install is typed into a terminal the
//! user can watch, except what `[updates] herdr` and `extensions` (both on
//! by default) ask each launch to update on its own.
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow, NavigationTarget, background_run,
    config::Config,
    dependencies::{self, Missing, Need, Pending, Steps},
    menu::Page,
};
use gpui::{prelude::*, *};
use herdr_client::Method;
use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

/// Whether a window has started this run's launch-time update already.
static AUTO_UPDATE_STARTED: AtomicBool = AtomicBool::new(false);
/// Whether a round of updates is running in any window.
static RUNNING: background_run::Slot = background_run::Slot::new();

impl HerdrWindow {
    /// Opens the dialog over the window, from the startup check or a menu.
    pub(crate) fn open_dependencies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open_menu(window, cx) {
            return;
        }
        self.menu.page = Some(Page::Dependencies);
        // Seeing the dialog again takes the run back from the background.
        self.dependencies_background = false;
        cx.notify();
    }

    /// The missing tools that were not ignored.
    pub(crate) fn visible_missing(&self) -> Vec<Missing> {
        self.dependencies
            .report
            .as_ref()
            .map(|report| {
                report
                    .missing
                    .iter()
                    .filter(|tool| !self.config.ignored_tools.iter().any(|id| id == tool.id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Runs `action` on a thread of its own, since updates take minutes and
    /// the shared background pool is small. While it runs, the dialog shows
    /// the step it reports, checked a few times a second; nothing is polled
    /// otherwise. Its end is reported by `finish_dependency_action`.
    fn start_dependency_action(
        &mut self,
        round: dependencies::Round,
        action: impl FnOnce(&Mutex<Steps>) -> dependencies::Result<String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dependencies.busy {
            return;
        }
        // One round of updates at a time across every window: two would run
        // the same updaters side by side.
        let run = match background_run::start(
            &RUNNING,
            "ofa-dependencies",
            Steps::default(),
            move |job| action(job.progress()),
        ) {
            Ok(run) => run,
            Err(background_run::Error::Spawn(error)) => {
                self.dependencies.message = Some(error.to_string());
                return cx.notify();
            }
            Err(background_run::Error::AlreadyRunning) => {
                self.dependencies.message =
                    Some(tr("An update is already running in another window.").to_owned());
                return cx.notify();
            }
            // Only a started run ends without an outcome.
            Err(background_run::Error::Stopped) => {
                self.dependencies.message = Some(dependencies::Error::Stopped.to_string());
                return cx.notify();
            }
        };
        self.dependencies.busy = true;
        self.dependencies.round = round;
        self.dependencies.message = None;
        self.dependencies.steps = run.progress();
        let task = background_run::watch(run, window, cx, |this, outcome, window, cx| {
            // The thread ended without an outcome: the action panicked.
            let outcome = outcome.unwrap_or_else(|error| match error {
                background_run::Error::Stopped
                | background_run::Error::AlreadyRunning
                | background_run::Error::Spawn(_) => Err(dependencies::Error::Stopped),
            });
            this.finish_dependency_action(outcome, window, cx);
        });
        self.dependencies.task = Some(task);
        cx.notify();
    }

    /// Reports how a run ended. The open dialog shows it. A run the user sent
    /// to the background says so in a toast, which waits behind another menu.
    /// Otherwise only a failure speaks: it opens the dialog, or with another
    /// menu up shows a note, so an update started at launch without the
    /// dialog still says why it failed.
    fn finish_dependency_action(
        &mut self,
        outcome: dependencies::Result<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dependencies.busy = false;
        // Taken first: reopening the dialog below clears it too.
        let background = std::mem::take(&mut self.dependencies_background);
        let failed = outcome.is_err();
        let message = match outcome {
            Ok(message) => message,
            Err(error) => error.to_string(),
        };
        self.dependencies.message = Some(message.clone());
        match self.menu.page {
            Some(Page::Dependencies) => {}
            _ if background => {
                let body = if failed {
                    trf("Update failed: {}", &[&message])
                } else {
                    message
                };
                self.background_toast(tr("Herdr and plugins"), body, cx);
            }
            _ if !failed => {}
            None => self.open_dependencies(window, cx),
            // Another menu is the user's: a note says what failed rather
            // than replacing it with the dialog.
            Some(_) => self.show_flash(crate::window::Flash::warning(message), cx),
        }
        cx.notify();
    }

    /// At launch, updates what `[updates] herdr` and `extensions` ask for:
    /// a newer Herdr, then the installed Herdr and Claude Code plugins. Each
    /// step runs even when one before it failed, and a tool this machine
    /// lacks is skipped rather than reported at every launch.
    pub(crate) fn auto_update_dependencies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let updates = self.config.updates;
        let Some(report) = &self.dependencies.report else {
            return;
        };
        let herdr_installed = !report.missing.iter().any(|tool| tool.id == "herdr");
        let herdr = updates.herdr && report.herdr.is_some();
        let herdr_plugins = updates.extensions && herdr_installed;
        let plugins = if updates.extensions {
            report.plugins.clone()
        } else {
            Vec::new()
        };
        if !herdr && !herdr_plugins && plugins.is_empty() {
            return;
        }
        // Every window checks at launch; only the first updates, so several
        // windows never run the same updaters side by side.
        if AUTO_UPDATE_STARTED.swap(true, Ordering::AcqRel) {
            return;
        }
        let round = if herdr {
            dependencies::Round::Herdr
        } else {
            dependencies::Round::Plugins
        };
        self.start_dependency_action(
            round,
            move |steps| {
                let mut done = Vec::new();
                let mut failed = None;
                let mut step =
                    |result: dependencies::Result<()>, message: &'static str| match result {
                        Ok(()) => done.push(tr(message)),
                        Err(error) => {
                            failed.get_or_insert(error);
                        }
                    };
                if herdr {
                    step(
                        dependencies::update_herdr(steps),
                        "Herdr is updated. Restart the Herdr daemon to run the new version.",
                    );
                }
                if herdr_plugins || !plugins.is_empty() {
                    let herdr_step = if herdr_plugins {
                        dependencies::update_herdr_plugins(steps)
                    } else {
                        Ok(())
                    };
                    let claude_step = dependencies::update_plugins(&plugins, steps);
                    step(
                        dependencies::both(herdr_step, claude_step),
                        "The extensions are updated. Restart Claude Code to use them.",
                    );
                }
                match failed {
                    Some(error) => Err(error),
                    None => Ok(done.join(" ")),
                }
            },
            window,
            cx,
        );
    }

    pub(super) fn start_herdr_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_dependency_action(
            dependencies::Round::Herdr,
            |steps| {
                dependencies::update_herdr(steps)?;
                Ok(
                    tr("Herdr is updated. Restart the Herdr daemon to run the new version.")
                        .to_owned(),
                )
            },
            window,
            cx,
        );
    }

    /// Updates the Herdr plugins and the Claude Code plugins, as
    /// `[updates] extensions` does at launch.
    pub(super) fn start_plugin_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(report) = self.dependencies.report.as_ref() else {
            return;
        };
        let ids = report.plugins.clone();
        let herdr_installed = !report.missing.iter().any(|tool| tool.id == "herdr");
        let count = ids.iter().filter(|id| dependencies::updatable(id)).count();
        // The plugins are a snapshot of the list the check read, so the
        // action updates exactly what the dialog showed.
        self.start_dependency_action(
            dependencies::Round::Plugins,
            move |steps| {
                // Each step runs whatever the other did.
                let herdr = if herdr_installed {
                    dependencies::update_herdr_plugins(steps)
                } else {
                    Ok(())
                };
                dependencies::both(herdr, dependencies::update_plugins(&ids, steps))?;
                Ok(trf(
                    "{} plugins are updated. Restart Claude Code to use them.",
                    &[&count],
                ))
            },
            window,
            cx,
        );
    }

    /// Asks the local daemon for a workspace to install `id` in. The command is
    /// typed in once the daemon answers, in [`Self::poll_tool_install`].
    pub(super) fn start_tool_install(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(command) = self
            .visible_missing()
            .into_iter()
            .find(|tool| tool.id == id)
            .and_then(|tool| tool.command)
        else {
            return;
        };
        if self.dependencies.pending.is_some() {
            return;
        }
        let local = &self.endpoints[0];
        let boot = local
            .live
            .snapshot
            .as_ref()
            .filter(|_| local.live.status.is_connected())
            .map(|snapshot| snapshot.boot_id.clone());
        let Some(boot) = boot else {
            self.dependencies.message = Some(
                tr("Herdr is not connected, so there is no terminal to install in. Run the command yourself.")
                    .to_owned(),
            );
            return cx.notify();
        };
        let request = local.connection.request_dialog(
            &boot,
            Method::WorkspaceCreate,
            serde_json::json!({"focus": true, "label": format!("Install {id}")}),
        );
        match request {
            Ok(request) => {
                self.dependencies.pending = Some(Pending {
                    request,
                    boot,
                    command,
                    since: std::time::Instant::now(),
                });
                self.dependencies.message = Some(tr("Opening a terminal...").to_owned());
            }
            Err(error) => self.dependencies.message = Some(error.to_string()),
        }
        cx.notify();
    }

    /// Types the install command into the workspace the daemon created, then
    /// shows it. The endpoint API has no method that starts a command in a
    /// pane, so the command goes in as keystrokes and the user sees it run.
    pub(crate) fn poll_tool_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = &self.dependencies.pending else {
            return;
        };
        let local = &self.endpoints[0];
        let boot = local
            .live
            .snapshot
            .as_ref()
            .filter(|_| local.live.status.is_connected())
            .map(|snapshot| snapshot.boot_id.as_str());
        if pending.abandoned(boot, std::time::Instant::now()) {
            self.dependencies.pending = None;
            self.dependencies.message = Some(
                tr("Herdr did not open a terminal for the install. Try again, or run the command yourself.")
                    .to_owned(),
            );
            return cx.notify();
        }
        let Some((id, Some(result))) = &local.live.dialog_response else {
            return;
        };
        if id != &pending.request {
            return;
        }
        let outcome = result
            .as_ref()
            .map_err(|error| error.to_string())
            .and_then(|response| match response.get("error") {
                Some(error) => {
                    let (code, message) = crate::menu::endpoint_error(error);
                    Err(format!("{code}: {message}"))
                }
                None => Ok(response["result"].clone()),
            });
        let created = outcome.and_then(|result| {
            let workspace = result["workspace"]["workspace_id"].as_str().unwrap_or("");
            let pane = result["root_pane"]["pane_id"].as_str().unwrap_or("");
            if result["type"] == "workspace_created" && !workspace.is_empty() && !pane.is_empty() {
                Ok((workspace.to_owned(), pane.to_owned()))
            } else {
                Err(tr("Unexpected daemon response").to_owned())
            }
        });
        let Some(pending) = self.dependencies.pending.take() else {
            return;
        };
        let local_id = local.id.clone();
        let typed = created.and_then(|(workspace, pane)| {
            let handle = self.endpoints[0]
                .connection
                .handle
                .as_ref()
                .ok_or_else(|| crate::Error::NotConnected.to_string())?;
            handle
                .send_input(
                    &pending.boot,
                    &pane,
                    [
                        herdr_client::protocol::ClientPaneInputEvent::TextCommit(pending.command),
                        crate::menu::enter_key(),
                    ],
                )
                .map_err(|error| error.to_string())?;
            Ok(workspace)
        });
        match typed {
            Ok(workspace) => {
                self.dependencies.message = None;
                self.dismiss_menu(window, cx);
                self.navigate_endpoint(&local_id, NavigationTarget::Workspace(&workspace), cx);
            }
            Err(error) => {
                self.dependencies.message = Some(error);
                cx.notify();
            }
        }
    }

    /// Stops offering `id`, and remembers that in the local config.
    pub(super) fn ignore_tool(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self
            .config
            .ignored_tools
            .iter()
            .any(|ignored| ignored == id)
        {
            self.config.ignored_tools.push(id.to_owned());
        }
        let ids = self.config.ignored_tools.clone();
        let save = cx
            .background_executor()
            .spawn(async move { Config::save_ignored_tools(&ids) });
        cx.spawn(async move |this, cx| {
            if let Err(error) = save.await {
                let _ = this.update(cx, |this, cx| {
                    this.dependencies.message = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_dependencies(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let report = self.dependencies.report.clone().unwrap_or_default();
        let missing = self.visible_missing();
        let busy = self.dependencies.busy || self.dependencies.pending.is_some();
        let title = if report.herdr.is_some() {
            tr("Updates available")
        } else if !missing.is_empty() {
            tr("Tools to install")
        } else {
            tr("Herdr and plugins")
        };
        let button = |id: SharedString| {
            div()
                .debug_selector({
                    let id = id.clone();
                    move || id.to_string()
                })
                .id(id)
                .px(px(12.))
                .py(px(6.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.foreground))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.active)))
        };
        let tools = missing.iter().map(|tool| {
            let id = tool.id;
            let need = match tool.need {
                Need::Required => tr("Required"),
                Need::Optional => tr("Optional"),
            };
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(10.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .items_baseline()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(tool.name))
                        .child(div().text_color(rgb(theme.muted)).child(need)),
                )
                .child(div().text_color(rgb(theme.subtext())).child(tr(tool.why)))
                .when_some(tool.command.clone(), |row, command| {
                    row.child(
                        div()
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(crate::config::corners::small()))
                            .bg(rgb(theme.active))
                            .child(command),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            button(format!("tool-ignore-{id}").into())
                                .child(tr("Ignore"))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.ignore_tool(id, cx)),
                                ),
                        )
                        .when_some(tool.url, |row, url| {
                            row.child(
                                button(format!("tool-page-{id}").into())
                                    .child(tr("Open page"))
                                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(url))),
                            )
                        })
                        .when(tool.command.is_some() && !busy, |row| {
                            row.child(
                                button(format!("tool-install-{id}").into())
                                    .bg(rgb(theme.active))
                                    .child(tr("Install now"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_tool_install(id, cx)
                                    })),
                            )
                        }),
                )
        });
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
                    .child(title),
            )
            .when_some(report.herdr.clone(), |panel, herdr| {
                panel.child(div().child(trf(
                    "Herdr {} is available; you have {}.",
                    &[&herdr.latest, &herdr.current],
                )))
            })
            .when(!report.plugins.is_empty(), |panel| {
                panel.child(div().text_color(rgb(theme.subtext())).child(trf(
                    "{} Claude Code plugins are installed.",
                    &[&report.plugins.len()],
                )))
            })
            .when(!missing.is_empty(), |panel| {
                panel
                    .child(
                        div()
                            .text_color(rgb(theme.subtext()))
                            .child(tr("Not installed on this machine:")),
                    )
                    .children(tools)
            })
            .when(self.dependencies.busy, |panel| {
                let steps = self
                    .dependencies
                    .steps
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let (label, progress) = busy_line(&steps);
                panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(div().text_color(rgb(theme.muted)).child(label))
                        .child(crate::progress::bar(
                            "dependencies-progress",
                            progress,
                            crate::menu::accent(theme).into(),
                            rgb(theme.active).into(),
                        )),
                )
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
                        // Only a headless update sets `busy`; a tool install
                        // runs in a terminal tab and leaves this as Later.
                        button("dependencies-later".into())
                            .child(if self.dependencies.busy {
                                tr("Run in background")
                            } else {
                                tr("Later")
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dependencies_background = this.dependencies.busy;
                                this.dismiss_menu(window, cx)
                            })),
                    )
                    .when(report.herdr.is_some() && !busy, |row| {
                        row.child(
                            button("dependencies-herdr".into())
                                .child(tr("Update Herdr"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_herdr_update(window, cx)
                                })),
                        )
                    })
                    .when(!report.plugins.is_empty() && !busy, |row| {
                        row.child(
                            button("dependencies-plugins".into())
                                .child(tr("Update plugins"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_plugin_update(window, cx)
                                })),
                        )
                    }),
            )
    }
}

/// The dialog's line and bar for a running action: a counted step shows how
/// far along it is, any other step slides while it runs.
pub(crate) fn busy_line(steps: &Steps) -> (String, crate::progress::Progress) {
    use crate::progress::Progress;
    if steps.total > 0 {
        let label = trf(
            "Updating {} of {}: {}",
            &[
                &(steps.done + 1).min(steps.total),
                &steps.total,
                &steps.current,
            ],
        );
        let fraction = steps.done as f32 / steps.total as f32;
        return (label, Progress::Working(fraction));
    }
    let label = match steps.current.as_str() {
        "" => tr("Updating...").to_owned(),
        current => trf("Updating {}...", &[&current]),
    };
    (label, Progress::Busy)
}

#[cfg(test)]
mod tests;
