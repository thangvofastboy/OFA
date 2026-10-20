//! Buttons for a Linear issue in the detail panel. Each one asks first: it
//! opens the confirmation, and only the confirmed action reaches Linear, on
//! the service's worker (never on this thread).

use super::{OrchestratorView, dispatch::Confirm};
use crate::{
    i18n::tr,
    orchestrator::{Item, Provider, actions::LinearKind},
};
use gpui::{prelude::*, *};

impl OrchestratorView {
    /// "In progress", "Done" and "Canceled" for a Linear issue; nothing for
    /// any other item.
    pub(super) fn linear_controls(&self, item: &Item, cx: &mut Context<Self>) -> Option<Div> {
        if item.key.source.provider != Provider::Linear {
            return None;
        }
        let look = &self.look;
        let button = |id: &'static str, label: &'static str, kind: LinearKind| {
            let (source, issue, identifier) = (
                item.key.source.clone(),
                item.key.native_id.clone(),
                item.identifier.clone(),
            );
            look.button(id, tr(label), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ask(
                        Confirm::LinearState {
                            source: source.clone(),
                            id: issue.clone(),
                            identifier: identifier.clone(),
                            kind,
                        },
                        cx,
                    );
                }))
        };
        Some(
            div()
                .flex()
                .gap_2()
                .pt_4()
                .child(button(
                    "orchestrator-linear-started",
                    "In progress",
                    LinearKind::Started,
                ))
                .child(button(
                    "orchestrator-linear-done",
                    "Done",
                    LinearKind::Completed,
                ))
                .child(button(
                    "orchestrator-linear-canceled",
                    "Canceled",
                    LinearKind::Canceled,
                )),
        )
    }
}
