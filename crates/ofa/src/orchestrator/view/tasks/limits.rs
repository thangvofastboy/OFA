//! The Edit limits dialog for an open root's tree: the start dialog's limit
//! rows over the limits the tree has. Saving is a compare-and-set against
//! the limits the dialog opened with, so a change made meanwhile, as from
//! the phone, is shown to the user instead of being overwritten.

use super::super::{OrchestratorView, dispatch::card, look::RED};
use super::start::{Limit, kinds};
use super::{ledger_path, with_env};
use crate::i18n::{tr, trf};
use crate::ledger::{Limits, Store};
use crate::teleport::AgentKind;
use gpui::{prelude::*, *};

/// The dialog's state.
pub(crate) struct Dialog {
    /// The limits as the user is changing them.
    pub(in super::super) new: Limits,
    pub(in super::super) problem: Option<String>,
    pub(in super::super) root: i64,
    /// Whether the save is under way.
    pub(in super::super) saving: bool,
    /// The limits the dialog opened with, which the save expects to find.
    pub(in super::super) was: Limits,
}

/// What `new` changes from `was`: each changed limit's label and "old →
/// new". Kinds and profiles compare as sets, so toggling one off and on is
/// no change.
pub(in super::super) fn changes(was: &Limits, new: &Limits) -> Vec<(&'static str, String)> {
    let mut changes: Vec<(&'static str, String)> = Limit::ALL
        .into_iter()
        .filter(|limit| limit.get(was) != limit.get(new))
        .map(|limit| {
            (
                limit.label(),
                format!("{} \u{2192} {}", limit.get(was), limit.get(new)),
            )
        })
        .collect();
    let kinds = |limits: &Limits| {
        let mut kinds: Vec<String> = limits
            .allowed_kinds
            .iter()
            .map(|kind| kind.to_ascii_lowercase())
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    };
    let (old, now) = (kinds(was), kinds(new));
    if old != now {
        let list = |kinds: &[String]| {
            if kinds.is_empty() {
                "\u{2013}".to_owned()
            } else {
                kinds.join(", ")
            }
        };
        changes.push((
            tr("Agent kinds that start without approval"),
            format!("{} \u{2192} {}", list(&old), list(&now)),
        ));
    }
    changes.extend(super::profiles::change(was, new));
    changes
}

impl OrchestratorView {
    /// Opens the Edit limits dialog on root `root`'s tree, over the limits
    /// the last read brought.
    pub(in super::super) fn open_task_limits(&mut self, root: i64, cx: &mut Context<Self>) {
        let Some(limits) = self.tasks.limits_of(root).cloned() else {
            self.tasks.outcome = Some(Err(tr("The limits are still being read").to_owned()));
            cx.notify();
            return;
        };
        self.tasks.confirm_cancel = None;
        self.tasks.start = None;
        self.tasks.switch = None;
        self.tasks.tidy = None;
        self.tasks.limits = Some(Dialog {
            new: limits.clone(),
            problem: None,
            root,
            saving: false,
            was: limits,
        });
        cx.notify();
    }

    /// Saves the dialog's limits on the background executor, as the user
    /// confirmed them. When they changed meanwhile the dialog stays open
    /// on the limits the tree has now, for the user to decide again.
    pub(in super::super) fn save_task_limits(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.tasks.limits else {
            return;
        };
        if dialog.saving || changes(&dialog.was, &dialog.new).is_empty() {
            return;
        }
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            dialog.problem = Some(tr("OFA's ledger is not running").to_owned());
            cx.notify();
            return;
        };
        dialog.saving = true;
        dialog.problem = None;
        let (root, was, new) = (dialog.root, dialog.was.clone(), dialog.new.clone());
        let raised = new.raises(&was);
        let config = self.tasks.config.clone();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            with_env(&ledger, config, |env| {
                crate::tasks::edit_limits(env, root, &was, &new)
            })
            .map_err(|error| {
                let fresh = match error {
                    crate::tasks::Error::LimitsChanged { .. } => Store::open(&ledger)
                        .ok()
                        .and_then(|store| store.limits(root).ok().flatten()),
                    _ => None,
                };
                (error, fresh)
            })
        });
        cx.spawn(async move |this, cx| {
            let saved = task.await;
            let _ = this.update(cx, |this, cx| {
                // A dialog closed meanwhile, or opened on another root, is
                // left alone; the outcome line tells what happened.
                let open = this
                    .tasks
                    .limits
                    .as_ref()
                    .is_some_and(|dialog| dialog.root == root);
                if open && saved.is_ok() {
                    this.tasks.limits = None;
                }
                let dialog = this.tasks.limits.as_mut().filter(|_| open);
                match (saved, dialog) {
                    (Ok(()), _) => {
                        this.tasks.outcome = Some(Ok(if raised {
                            trf("Raised the limits of task {}", &[&root])
                        } else {
                            trf("Saved the limits of task {}", &[&root])
                        }));
                    }
                    (Err((error, fresh)), Some(dialog)) => {
                        dialog.saving = false;
                        match fresh {
                            Some(fresh) => {
                                dialog.was = fresh.clone();
                                dialog.new = fresh;
                                dialog.problem = Some(
                                    tr("The limits changed meanwhile; check them and save again")
                                        .to_owned(),
                                );
                            }
                            None => dialog.problem = Some(error.to_string()),
                        }
                    }
                    (Err((error, _)), None) => this.tasks.outcome = Some(Err(error.to_string())),
                }
                this.read_tasks(cx);
            });
        })
        .detach();
    }

    pub(in super::super) fn render_task_limits(
        &self,
        dialog: &Dialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let supervisor = self
            .tasks
            .task(dialog.root)
            .and_then(|root| AgentKind::parse(&root.kind))
            .unwrap_or(AgentKind::Claude);
        let kinds = kinds(&self.tasks.loaded, supervisor, Some(&dialog.new));
        let changes = changes(&dialog.was, &dialog.new);
        let ready = !changes.is_empty() && !dialog.saving;
        let save = if dialog.saving {
            tr("Saving\u{2026}")
        } else if dialog.new.raises(&dialog.was) {
            tr("Raise limits")
        } else {
            tr("Save limits")
        };
        let changed = changes.into_iter().map(|(label, change)| {
            div()
                .flex()
                .gap_2()
                .text_size(look.small())
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(look.mono(change))
        });
        card(look)
            .id("task-limits")
            .debug_selector(|| "task-limits-card".into())
            .w_full()
            .max_w(px(480.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf("Edit the limits of task {}", &[&dialog.root])),
            )
            .child(look.muted(tr(
                "Sub-agents inside these limits start without asking you; beyond one, they wait \
                 for your approval. Raising a limit does not start the tasks already waiting.",
            )))
            .child(self.render_limits(&dialog.new, &kinds, cx))
            .children(changed)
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
                        look.button("task-limits-cancel", tr("Cancel"), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_task_dialogs(window, cx);
                            })),
                    )
                    .child(
                        look.button("task-limits-save", save, ready)
                            .debug_selector(|| "task-limits-save".into())
                            .when(ready, |el| {
                                el.on_click(cx.listener(|this, _, _, cx| this.save_task_limits(cx)))
                            }),
                    ),
            )
            .into_any_element()
    }
}
