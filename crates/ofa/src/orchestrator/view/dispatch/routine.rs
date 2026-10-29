//! A scheduled routine arriving at the view: it opens the dispatch dialog on
//! the item the routine names, filled in from the routine, or, without
//! one, waits under a banner for the user to pick the item. The user still
//! confirms the dialog.
use super::{Dialog, OrchestratorView};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::trf,
    orchestrator::SyncState,
    routines::{Prefill, Staged},
};
use gpui::{prelude::*, *};

/// A routine waiting for its dialog.
pub(crate) struct Waiting {
    prefill: Prefill,
    /// Looked for its item and found none; the user picks one.
    pub(super) missed: bool,
}

/// The routine a dialog was filled from, and the host it still wants.
#[derive(Clone, Debug)]
pub(crate) struct Applied {
    pub(super) prefill: Prefill,
    host_pending: bool,
}

impl Applied {
    pub(super) fn routine(&self) -> Option<&str> {
        self.prefill.routine.as_deref()
    }

    pub(super) fn member(&self) -> Option<&str> {
        self.prefill.member.as_deref()
    }
}

impl OrchestratorView {
    /// Takes `prefill` for the next dialog, opening it now when the
    /// routine's item is already listed.
    pub(crate) fn stage_routine(
        &mut self,
        prefill: Prefill,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.routine = Some(Waiting {
            prefill,
            missed: false,
        });
        self.poll_routine(window, cx);
        cx.notify();
    }

    /// Opens the waiting routine's dialog once its item is listed, and
    /// moves an open dialog to the routine's host once that host is known.
    pub(crate) fn poll_routine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_routine_host(cx);
        if self.dialog.is_some() || self.confirm.is_some() {
            return;
        }
        let Some(waiting) = &self.routine else {
            return;
        };
        let Some(query) = waiting.prefill.issue.as_ref().filter(|_| !waiting.missed) else {
            return;
        };
        let syncing = self
            .snapshot
            .sources
            .iter()
            .any(|source| matches!(source.state, SyncState::Syncing));
        let listed = !self.snapshot.items.is_empty() || !self.snapshot.sources.is_empty();
        if self.snapshot.error.is_none() && (syncing || !listed) {
            return;
        }
        match query.pick(&self.snapshot.items, &self.snapshot.runs) {
            Some(item) => {
                let key = item.key.canonical();
                self.open_dispatch(key, window, cx);
            }
            None => {
                if let Some(waiting) = &mut self.routine {
                    waiting.missed = true;
                }
                cx.notify();
            }
        }
    }

    /// Fills the dialog just opened from the waiting routine, if any.
    pub(super) fn apply_routine(&mut self, cx: &mut Context<Self>) {
        let (Some(waiting), Some(dialog)) = (self.routine.take(), &mut self.dialog) else {
            return;
        };
        let prefill = waiting.prefill;
        dialog.persona = prefill.persona.or(dialog.persona);
        if prefill.kind.is_some() {
            dialog.kind = prefill.kind;
        }
        if let Some(model) = &prefill.model {
            dialog
                .model
                .update(cx, |input, cx| input.set_text_selected(model, cx));
        }
        if !prefill.prompt.is_empty() {
            dialog
                .extra
                .update(cx, |input, cx| input.set_text_selected(&prefill.prompt, cx));
        }
        dialog.routine = Some(Applied {
            host_pending: prefill.host.is_some(),
            prefill,
        });
        self.apply_routine_host(cx);
    }

    /// Chooses the routine's host in the open dialog once the window has
    /// pushed a candidate by that ID or label.
    fn apply_routine_host(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let Some(applied) = dialog
            .routine
            .as_mut()
            .filter(|applied| applied.host_pending)
        else {
            return;
        };
        let Some(wanted) = applied.prefill.host.as_deref() else {
            return;
        };
        let Some(candidate) = self
            .hosts
            .iter()
            .find(|candidate| candidate.endpoint_id == wanted || candidate.label == wanted)
        else {
            return;
        };
        applied.host_pending = false;
        let kind = applied.prefill.kind;
        dialog.host = (!candidate.current).then(|| candidate.endpoint_id.clone());
        self.select_agent_host(cx);
        if let Some(dialog) = &mut self.dialog
            && kind.is_some()
        {
            dialog.kind = kind;
        }
        cx.notify();
    }

    /// What the waiting routine asks of the user, with a dismiss button.
    pub(crate) fn render_routine_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waiting = self.routine.as_ref().filter(|_| self.dialog.is_none())?;
        let look = &self.look;
        let text = match &waiting.prefill.routine {
            Some(name) => routine_text(name, waiting),
            None => trf(
                "Work for {}: pick an item and choose Dispatch; the dialog starts filled in.",
                &[&member_name(&waiting.prefill, cx)],
            ),
        };
        Some(
            div()
                .id("orchestrator-routine")
                .debug_selector(|| "orchestrator-routine".into())
                .flex_none()
                .mx_4()
                .mb_2()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(corners::control()))
                .bg(rgb(look.theme.primary_wash()))
                .child(look.dot(look.theme.primary(), 7.))
                .child(div().flex_1().min_w_0().text_size(look.small()).child(text))
                .child(
                    look.icon_button("orchestrator-routine-close", "icons/close.svg")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.routine = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}

impl HerdrWindow {
    /// Hands each staged routine to the view of its workspace, and lets
    /// views with one waiting look for its item. Runs on the window's tick.
    pub(crate) fn deliver_routines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, view) in self.orchestrator_views() {
            if Staged::any(cx) {
                let (target, workspace) = {
                    let view = view.read(cx);
                    (view.target().clone(), view.workspace_id().to_owned())
                };
                if let Some(prefill) = Staged::take(&target, &workspace, cx) {
                    view.update(cx, |view, cx| view.stage_routine(prefill, window, cx));
                    continue;
                }
            }
            if view.read(cx).routine.is_some()
                || view
                    .read(cx)
                    .dialog
                    .as_ref()
                    .is_some_and(|dialog: &Dialog| dialog.routine.is_some())
            {
                view.update(cx, |view, cx| view.poll_routine(window, cx));
            }
        }
    }
}

fn routine_text(name: &str, waiting: &Waiting) -> String {
    match (&waiting.prefill.issue, waiting.missed) {
        (Some(query), false) => trf("Routine {}: looking for {}\u{2026}", &[&name, query]),
        (Some(query), true) => trf(
            "Routine {}: nothing open matches {}. Pick an item and choose Dispatch; the dialog starts filled in.",
            &[&name, query],
        ),
        (None, _) => trf(
            "Routine {}: pick an item and choose Dispatch; the dialog starts filled in.",
            &[&name],
        ),
    }
}

/// The name of the member `prefill` gives work to, else their id.
fn member_name(prefill: &Prefill, cx: &App) -> String {
    let id = prefill.member.as_deref().unwrap_or_default();
    crate::company::all(cx)
        .into_iter()
        .find(|company| company.slug == prefill.company)
        .and_then(|company| company.member(id).map(|member| member.name.clone()))
        .unwrap_or_else(|| id.to_owned())
}
