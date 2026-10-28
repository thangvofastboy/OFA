//! The approval queue window: what the supervised autopilot proposes for
//! the active company, each with its reason, member and persona,
//! repository, and issue, to approve or reject one by one or together,
//! the outcomes of approved proposals, and the emergency stop. It draws the
//! autopilot global as last read; every decision goes through `decide`.
use super::{Autopilot, decide, mode, state::Row};
use crate::{
    company,
    config::{FontConfig, Theme, corners},
    fonts::StyledFont,
    i18n::{tr, trf},
    ledger::ProposalStatus,
};
use gpui::{prelude::*, *};
use std::collections::HashSet;

#[derive(Default)]
struct PanelHandle(Option<WindowHandle<Panel>>);
impl Global for PanelHandle {}

/// Opens the queue window, or brings back the one already open.
pub(crate) fn open(theme: Theme, font: FontConfig, cx: &mut App) {
    // A status bar click runs inside the main window's update.
    cx.defer(move |cx| {
        if let Some(handle) = cx.default_global::<PanelHandle>().0
            && handle
                .update(cx, |panel, window, cx| {
                    panel.theme = theme.clone();
                    panel.font = font.clone();
                    cx.notify();
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }
        let bounds = Bounds::centered(None, size(px(760.), px(620.)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(420.), px(320.))),
                titlebar: Some(crate::titlebar::options(tr("Autopilot"))),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| Panel::new(theme, font, cx)),
        ) {
            Ok(handle) => cx.set_global(PanelHandle(Some(handle))),
            Err(_) => tracing::error!("Unable to open the autopilot window"),
        }
    });
}

struct Panel {
    theme: Theme,
    font: FontConfig,
    /// Waiting proposals ticked for Approve selected, by id.
    selected: HashSet<i64>,
    scroll: ScrollHandle,
    _observe: Option<Subscription>,
}

impl Panel {
    fn new(theme: Theme, font: FontConfig, cx: &mut Context<Self>) -> Self {
        let observe = cx
            .has_global::<Autopilot>()
            .then(|| cx.observe_global::<Autopilot>(|_, cx| cx.notify()));
        Self {
            theme,
            font,
            selected: HashSet::new(),
            scroll: ScrollHandle::new(),
            _observe: observe,
        }
    }

    fn button(&self, id: impl Into<ElementId>, label: &str, enabled: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let active = theme.active;
        div()
            .id(id)
            .flex_none()
            .px_2()
            .py_1()
            .rounded(px(corners::CONTROL))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(theme.active))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(active)))
            })
            .when(!enabled, |button| button.text_color(rgb(theme.muted)))
            .child(label.to_owned())
    }

    /// A rounded label in `colour`, for a mode or a decision.
    fn badge(&self, id: &'static str, text: &str, colour: u32) -> Div {
        div()
            .debug_selector(move || id.into())
            .flex_none()
            .px(px(8.))
            .py(px(1.))
            .rounded_full()
            .bg(rgb(colour).opacity(0.16))
            .text_color(rgb(self.theme.ink(colour)))
            .text_size(px(self.font.size - 1.))
            .child(text.to_owned())
    }

    /// A list section's heading, with how many it holds.
    fn heading(&self, text: &str, count: usize) -> Div {
        div()
            .mt_2()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(self.font.size - 1.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.theme.subtext()))
            .child(text.to_owned())
            .child(self.badge(
                "autopilot-section-count",
                &count.to_string(),
                self.theme.muted,
            ))
    }

    fn muted(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(self.font.size - 1.))
            .text_color(rgb(self.theme.subtext()))
            .child(text.into())
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let company = company::active(cx);
        let mode = mode(&company, cx);
        let autopilot = cx.try_global::<Autopilot>();
        let waiting: Vec<i64> = autopilot
            .map(|autopilot| {
                autopilot
                    .queue()
                    .waiting()
                    .map(|row| row.stored.id)
                    .collect()
            })
            .unwrap_or_default();
        let selected: Vec<i64> = waiting
            .iter()
            .copied()
            .filter(|id| self.selected.contains(id))
            .collect();
        let synced = autopilot.map_or(0, Autopilot::synced);
        let status = match mode.proposes() {
            true => trf(
                "{} waiting · {} repositories synced",
                &[&waiting.len(), &synced],
            ),
            false => tr("Nothing is planned while the autopilot is off.").to_owned(),
        };
        let tone = match (mode.acts(), mode.proposes()) {
            (true, _) => self.theme.palette[2],
            (false, true) => self.theme.palette[4],
            _ => self.theme.muted,
        };
        let summary = autopilot.and_then(|autopilot| autopilot.summary(&company.slug));
        let red = self.theme.ink(0xd96b6b);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(self.font.size + 4.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(company.display_name().to_owned()),
                    )
                    .child(self.badge("autopilot-mode", tr(mode.label()), tone)),
            )
            .child(div().debug_selector(|| "autopilot-status".into()).child(status))
            .children(summary.map(|summary| self.muted(summary.to_owned())))
            .child(self.muted(tr(
                "The autopilot only proposes. Nothing runs until you approve it here; each approval acts as you, through the company's permissions.",
            )))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        self.button(
                            "autopilot-approve-selected",
                            &trf("Approve selected ({})", &[&selected.len()]),
                            !selected.is_empty(),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected.clear();
                            decide::approve(selected.clone(), cx);
                        })),
                    )
                    .child(
                        self.button("autopilot-reject-all", tr("Reject all"), !waiting.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.selected.clear();
                                decide::reject_all(cx);
                            })),
                    )
                    .child(
                        self.button("autopilot-stop", tr("Emergency stop"), true)
                            .text_color(rgb(red))
                            .border_color(rgb(red))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.selected.clear();
                                if let Err(error) = super::emergency_stop(cx) {
                                    decide::notice(error.to_string(), true, cx);
                                }
                            })),
                    ),
            )
    }

    fn row(&self, row: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let id = row.stored.id;
        let index = usize::try_from(id).unwrap_or_default();
        let waiting = row.stored.status == ProposalStatus::Pending;
        let ticked = self.selected.contains(&id);
        let (title, reason, meta) = match &row.proposal {
            Some(proposal) => {
                let mut meta = Vec::new();
                if let Some(member) = proposal.member() {
                    meta.push(trf("Member: {}", &[&member]));
                }
                if let Some(persona) = proposal.persona() {
                    let name =
                        crate::personas::find(persona).map_or(persona, |found| tr(found.name));
                    meta.push(trf("Persona: {}", &[&name]));
                }
                if let Some(repo) = proposal.repo() {
                    meta.push(trf("Repository: {}", &[&repo]));
                }
                let title = match &proposal.issue {
                    Some(issue) => format!("{} · {issue}", tr(proposal.label())),
                    None => tr(proposal.label()).to_owned(),
                };
                (title, proposal.reason.clone(), meta.join(" · "))
            }
            None => (
                tr("Unreadable proposal").to_owned(),
                row.stored.key.clone(),
                String::new(),
            ),
        };
        let mut line = div()
            .id(("autopilot-row", index))
            .flex()
            .items_start()
            .gap_2()
            .p_3()
            .rounded(px(corners::CONTROL))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface));
        if waiting {
            line = line.child(
                div()
                    .id(("autopilot-tick", index))
                    .flex_none()
                    .w(px(16.))
                    .h(px(16.))
                    .mt(px(2.))
                    .rounded(px(corners::SMALL))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .when(ticked, |tick| tick.bg(rgb(theme.primary())))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.selected.remove(&id) {
                            this.selected.insert(id);
                        }
                        cx.notify();
                    })),
            );
        }
        let mut body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_size(px(self.font.size - 1.)).child(reason))
            .when(!meta.is_empty(), |body| body.child(self.muted(meta)));
        if !waiting {
            let (status, colour) = match row.stored.status {
                ProposalStatus::Approved => (tr("Approved"), theme.palette[2]),
                ProposalStatus::Rejected => (tr("Rejected"), theme.palette[1]),
                ProposalStatus::Expired => (tr("Expired"), theme.muted),
                ProposalStatus::Failed => (tr("Failed"), theme.palette[1]),
                ProposalStatus::Pending => (tr("Waiting"), theme.palette[4]),
            };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.badge("autopilot-decision", status, colour))
                    .children(
                        row.stored
                            .outcome
                            .clone()
                            .map(|outcome| self.muted(outcome)),
                    ),
            );
        }
        line = line.child(body);
        if waiting {
            line = line
                .child(
                    self.button(("autopilot-approve", index), tr("Approve"), true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected.remove(&id);
                            decide::approve(vec![id], cx);
                        })),
                )
                .child(
                    self.button(("autopilot-reject", index), tr("Reject"), true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected.remove(&id);
                            decide::reject(vec![id], cx);
                        })),
                );
        }
        line
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = crate::titlebar::header(&self.theme, window, |window, _| {
            window.remove_window();
        });
        let slug = company::active(cx).slug.clone();
        let (rows, notices): (Vec<Row>, Vec<super::state::Notice>) = cx
            .try_global::<Autopilot>()
            .filter(|autopilot| autopilot.queue().company == slug)
            .map(|autopilot| {
                (
                    autopilot.queue().rows.clone(),
                    autopilot.notices().rev().cloned().collect(),
                )
            })
            .unwrap_or_default();
        let waiting: Vec<&Row> = rows
            .iter()
            .filter(|row| row.stored.status == ProposalStatus::Pending)
            .collect();
        let decided: Vec<&Row> = rows
            .iter()
            .filter(|row| row.stored.status != ProposalStatus::Pending)
            .collect();
        let mut list = div()
            .id("autopilot-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .pb_3()
            .child(self.heading(tr("Waiting for approval"), waiting.len()));
        if waiting.is_empty() {
            list = list.child(self.muted(if cx.has_global::<Autopilot>() {
                tr("Nothing waits for your approval.")
            } else {
                tr("The autopilot needs OFA's ledger, which this window does not keep.")
            }));
        }
        for row in waiting {
            list = list.child(self.row(row, cx));
        }
        if !notices.is_empty() {
            list = list.child(self.heading(tr("Outcomes"), notices.len()));
            for notice in notices {
                let color = if notice.failed {
                    self.theme.ink(0xd96b6b)
                } else {
                    self.theme.foreground
                };
                let at = notice.at.with_timezone(&chrono::Local).format("%H:%M");
                list = list.child(
                    div()
                        .flex()
                        .gap_3()
                        .text_size(px(self.font.size - 1.))
                        .child(
                            div()
                                .flex_none()
                                .text_color(rgb(self.theme.muted))
                                .child(at.to_string()),
                        )
                        .child(div().min_w_0().text_color(rgb(color)).child(notice.text)),
                );
            }
        }
        if !decided.is_empty() {
            list = list.child(self.heading(tr("Recent decisions"), decided.len()));
            for row in decided {
                list = list.child(self.row(row, cx));
            }
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(self.theme.background))
            .text_color(rgb(self.theme.foreground))
            .text_font(&self.font)
            .text_size(px(self.font.size))
            .children(header)
            .child(self.header(cx))
            .child(list)
    }
}

#[cfg(test)]
mod tests;
