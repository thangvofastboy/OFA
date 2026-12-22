//! The Change profile dialog: restarts a running task's own Claude agent
//! in the same pane under another claude-swap profile, resuming its
//! conversation. It stops the agent's current step, so only this computer
//! confirms it; the phone can only ask for the dialog
//! (docs/plans/2026-12-22-task-profiles.md, "switch.rs").

use super::super::{OrchestratorView, dispatch::card, look::RED, rows::Tab};
use super::{ledger_path, profiles, render::danger, with_env};
use crate::i18n::{tr, trf};
use crate::ledger::{Store, Task, TaskState};
use crate::tasks::{Error, ProfilePick};
use gpui::{prelude::*, *};

/// The dialog's state.
pub(crate) struct Dialog {
    /// The profile the agent runs under as the dialog opened.
    pub(in super::super) from: Option<String>,
    pub(in super::super) id: i64,
    /// The profile picked; `None` until the user picks one.
    pub(in super::super) pick: Option<ProfilePick>,
    pub(in super::super) problem: Option<String>,
    /// Whether the restart is under way.
    pub(in super::super) switching: bool,
}

/// Why task `task`'s profile cannot be changed, if it cannot: only a
/// running Claude agent of this computer that was launched in a pane, in
/// the engine's order of checks.
pub(in super::super) fn refusal(task: &Task) -> Option<Error> {
    let id = task.id;
    if task.state != TaskState::Running {
        return Some(Error::NotOpen { id });
    }
    if task.pane.is_none() {
        return Some(Error::NotLaunched { id });
    }
    if task.host.is_some() {
        return Some(Error::OnHost { id });
    }
    if !profiles::applies(task) {
        return Some(Error::NotClaude { id });
    }
    None
}

/// What the restart did, in words.
fn switched(id: i64, done: &crate::tasks::Switched) -> String {
    let profile = done
        .profile
        .clone()
        .unwrap_or_else(|| tr("the default account").to_owned());
    if done.resumed {
        trf(
            "Task {} now runs under {} and resumed its conversation",
            &[&id, &profile],
        )
    } else {
        trf(
            "Task {} now runs under {} and continued its worktree's newest conversation",
            &[&id, &profile],
        )
    }
}

impl OrchestratorView {
    /// Opens the Change profile dialog on task `id`, as the tab loaded it.
    pub(in super::super) fn open_task_switch(
        &mut self,
        id: i64,
        cx: &mut Context<Self>,
    ) -> crate::tasks::Result<()> {
        let task = self.tasks.task(id).ok_or(Error::NotFound { id })?.clone();
        self.open_switch(&task, cx)
    }

    /// Opens the Change profile dialog for task `id`, as the phone asks:
    /// it confirms here, never on the phone. A task the tab has not loaded
    /// is read from the ledger on the background executor first. `answer`
    /// learns whether the dialog opened, or why not; it is dropped
    /// unanswered when the view closes first.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "the phone's ask opens it (R6.T1)")
    )]
    pub(crate) fn open_task_profile_by_id(
        &mut self,
        id: i64,
        answer: impl FnOnce(crate::tasks::Result<()>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(task) = self.tasks.task(id).cloned() {
            answer(self.open_switch(&task, cx));
            return;
        }
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            answer(Err(Error::NotFound { id }));
            return;
        };
        let read = cx
            .background_executor()
            .spawn(async move { Store::open(&ledger).and_then(|store| store.task(id)) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| {
                let opened = found
                    .map_err(Error::from)
                    .and_then(|task| task.ok_or(Error::NotFound { id }))
                    .and_then(|task| this.open_switch(&task, cx));
                if opened.is_ok() {
                    // The dialog's choices and the tree's list come from a read.
                    this.read_tasks(cx);
                }
                answer(opened);
            });
        })
        .detach();
    }

    /// Shows the dialog for `task` on the Tasks tab, unless its profile
    /// cannot change or another dialog is open.
    fn open_switch(&mut self, task: &Task, cx: &mut Context<Self>) -> crate::tasks::Result<()> {
        if let Some(refusal) = refusal(task) {
            return Err(refusal);
        }
        if self.has_dialog() {
            return Err(Error::DialogOpen);
        }
        if self.tab != Tab::Tasks {
            self.select_tab(Tab::Tasks, cx);
        }
        self.tasks.switch = Some(Dialog {
            from: task.launch_profile.clone(),
            id: task.id,
            pick: None,
            problem: None,
            switching: false,
        });
        cx.notify();
        Ok(())
    }

    /// Restarts the dialog's task under the picked profile on the
    /// background executor, as the user confirmed it.
    pub(in super::super) fn submit_task_switch(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.tasks.switch else {
            return;
        };
        let Some(pick) = dialog.pick.clone().filter(|_| !dialog.switching) else {
            return;
        };
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            dialog.problem = Some(tr("OFA's ledger is not running").to_owned());
            cx.notify();
            return;
        };
        dialog.switching = true;
        dialog.problem = None;
        let id = dialog.id;
        let config = self.tasks.config.clone();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            with_env(&ledger, config, |env| {
                crate::tasks::switch_profile(env, id, pick)
            })
        });
        cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |this, cx| {
                // A dialog closed meanwhile, or opened on another task, is
                // left alone; the outcome line tells what happened.
                let open = this
                    .tasks
                    .switch
                    .as_ref()
                    .is_some_and(|dialog| dialog.id == id);
                match done {
                    Ok(done) => {
                        if open {
                            this.tasks.switch = None;
                        }
                        this.tasks.outcome = Some(Ok(switched(id, &done)));
                    }
                    Err(error) => match this.tasks.switch.as_mut().filter(|_| open) {
                        Some(dialog) => {
                            dialog.switching = false;
                            dialog.problem = Some(error.to_string());
                        }
                        None => this.tasks.outcome = Some(Err(error.to_string())),
                    },
                }
                this.read_tasks(cx);
            });
        })
        .detach();
    }

    pub(in super::super) fn render_task_switch(
        &self,
        dialog: &Dialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let id = dialog.id;
        let now = dialog
            .from
            .clone()
            .unwrap_or_else(|| tr("the default account").to_owned());
        let picker = self.render_profile_picker(
            "task-switch-profile",
            dialog.pick.as_ref(),
            dialog.from.as_deref(),
            |this: &mut Self, pick, cx| {
                if let Some(dialog) = &mut this.tasks.switch {
                    dialog.pick = Some(pick);
                    dialog.problem = None;
                }
                cx.notify();
            },
            cx,
        );
        let outside = dialog
            .pick
            .as_ref()
            .is_some_and(|pick| profiles::outside(pick, self.tasks.limits_of(id)));
        let ready = dialog.pick.is_some() && !dialog.switching;
        let go = match (&dialog.pick, dialog.switching) {
            (_, true) => tr("Restarting\u{2026}").to_owned(),
            (None, false) => tr("Pick a profile").to_owned(),
            (Some(ProfilePick::Auto), false) => {
                tr("Restart under the least used profile").to_owned()
            }
            (Some(ProfilePick::Named(name)), false) => trf("Restart under {}", &[name]),
        };
        let go = if ready {
            danger(look, "task-switch-go", go)
                .on_click(cx.listener(|this, _, _, cx| this.submit_task_switch(cx)))
        } else {
            look.button("task-switch-go", go, false)
        };
        card(look)
            .id("task-switch")
            .debug_selector(|| "task-switch-card".into())
            .w_full()
            .max_w(px(480.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf("Change the Claude profile of task {}", &[&id])),
            )
            .child(look.muted(trf("Now: {}", &[&now])))
            .child(look.muted(tr(
                "Stops this agent's current step and starts Claude again in the same pane \
                 under the new profile, resuming the same conversation. Files in its worktree \
                 stay.",
            )))
            .child(picker)
            .when(outside, |el| {
                el.child(look.muted(tr(
                    "This tree's sub-agents may not use this profile; this agent may",
                )))
            })
            .children(dialog.problem.clone().map(|problem| {
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(RED)))
                    .child(problem)
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        look.button("task-switch-cancel", tr("Cancel"), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_task_dialogs(window, cx);
                            })),
                    )
                    .child(go.debug_selector(|| "task-switch-go".into())),
            )
            .into_any_element()
    }
}
