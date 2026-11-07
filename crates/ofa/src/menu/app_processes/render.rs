//! The process drawer as drawn: a header with the totals, sortable column
//! headers, the tree of rows, and the question before ending one. Grey for
//! everything but the data: the sorted column's header, a busy process's
//! CPU and the end button's hover are the only colour. Each row's CPU has a
//! small graph of its recent samples, drawn as bars on one canvas.
use super::{AppProcesses, Column, order::Shown};
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow,
    config::corners,
    processes::{Row, cpu_text, memory_text},
};
use gpui::{prelude::*, *};

/// Column widths, shared by the headers and the rows.
const PID: f32 = 64.;
const CPU: f32 = 64.;
const MEMORY: f32 = 80.;
const GRAPH: f32 = 56.;
const END: f32 = 28.;
/// How far each level of the tree is indented.
const INDENT: f32 = 14.;
/// The width the drawer opens to, before the window caps it.
pub(crate) const DRAWER_WIDTH: f32 = 680.;

impl HerdrWindow {
    pub(in crate::menu) fn render_app_processes(&self, cx: &mut Context<Self>) -> Div {
        let Some(processes) = &self.menu.app_processes else {
            return div();
        };
        let theme = &self.theme;
        let muted = rgb(theme.subtext());
        let small = px(self.config.ui.size * 0.9);
        let header = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .pt(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(self.config.ui.size * 1.15))
                            .child(tr("App Processes")),
                    )
                    .child(div().text_size(small).text_color(muted).truncate().child(tr(
                        "This app and the processes it started, such as language servers and debug adapters. Terminals belong to Herdr: a pane's processes are in its menu.",
                    ))),
            )
            .when_some(processes.listing.as_ref(), |header, listing| {
                header.child(
                    div()
                        .debug_selector(|| "app-processes-total".into())
                        .flex_none()
                        .flex()
                        .gap(px(6.))
                        .child(self.process_chip(trf("CPU {}", &[&cpu_text(Some(listing.cpu))])))
                        .child(self.process_chip(trf("RAM {}", &[&memory_text(listing.memory)])))
                        .children({
                            let hogs = listing
                                .rows
                                .iter()
                                .filter(|row| processes.history.hog(row.entry.identity))
                                .count();
                            (hogs > 0).then(|| {
                                self.process_chip(trf("{} holding the CPU", &[&hogs]))
                                    .debug_selector(|| "app-processes-hogs".into())
                                    .text_color(rgb(self.theme.danger()))
                            })
                        }),
                )
            })
            .child(
                div()
                    .id("app-processes-close")
                    .debug_selector(|| "app-processes-close".into())
                    .flex_none()
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(corners::control()))
                    .cursor_pointer()
                    .hover(|button| button.bg(rgb(theme.hover())))
                    .tooltip(self.hint(tr("Close")))
                    .child(svg().path("icons/x.svg").size(px(14.)).text_color(muted))
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_menu(window, cx))),
            );
        let filter = div()
            .debug_selector(|| "app-processes-filter".into())
            .mx(px(12.))
            .px(px(10.))
            .py(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(corners::control()))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(if processes.filter.is_empty() {
                theme.active
            } else {
                theme.primary()
            }))
            .text_size(small)
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(px(12.))
                    .flex_none()
                    .text_color(crate::icons::tint_rgba("icons/search.svg", muted)),
            )
            .child(if processes.filter.is_empty() {
                div()
                    .text_color(muted)
                    .child(tr("Type to filter by name, command or PID"))
            } else {
                div().child(processes.filter.clone())
            });
        let mut list = div()
            .id("app-processes-list")
            .debug_selector(|| "app-processes-list".into())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(6.))
            .overflow_y_scroll()
            .track_scroll(&processes.scroll);
        match &processes.listing {
            None if processes.error.is_none() => {
                list = list.child(
                    div()
                        .p(px(8.))
                        .text_color(muted)
                        .child(tr("Listing processes…")),
                );
            }
            None => {}
            Some(listing) => {
                let root = listing.root();
                let shown = super::order::shown(
                    &listing.rows,
                    processes.view.sort,
                    &processes.view.collapsed,
                    &processes.filter,
                );
                if shown.is_empty() {
                    list = list.child(
                        div()
                            .debug_selector(|| "app-processes-no-match".into())
                            .p(px(8.))
                            .text_color(muted)
                            .child(tr("No process matches the filter.")),
                    );
                }
                for shown in shown {
                    let row = &listing.rows[shown.index];
                    let endable = Some(row.entry.identity) != root;
                    list = list.child(self.app_process_row(shown, row, endable, processes, cx));
                }
                if listing.hidden > 0 {
                    list = list.child(
                        div()
                            .p(px(8.))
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
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(header)
            .child(filter)
            .child(self.process_headers(processes, cx))
            .child(list)
            .children(processes.confirming.and_then(|identity| {
                let row = processes.row(identity)?;
                let children = processes.descendants(identity).len();
                Some(self.app_process_confirmation(row, children, processes.ending, cx))
            }))
            .when_some(status, |body, status| {
                body.child(
                    div()
                        .debug_selector(|| "app-processes-status".into())
                        .px(px(12.))
                        .pb(px(10.))
                        .text_size(small)
                        .text_color(muted)
                        .child(status),
                )
            })
    }

    fn process_chip(&self, text: String) -> Div {
        div()
            .px(px(8.))
            .py(px(2.))
            .rounded_full()
            .bg(rgb(self.theme.active))
            .text_size(px(self.config.ui.size * 0.85))
            .child(text)
    }

    /// The column headers; a click sorts by that column.
    fn process_headers(&self, processes: &AppProcesses, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let sort = processes.view.sort;
        let header = |column: Column, label: &'static str, selector: &'static str| {
            let active = sort.column == column;
            let arrow = if sort.descending {
                "icons/chevron-down.svg"
            } else {
                "icons/chevron-up.svg"
            };
            let tone = if active {
                theme.foreground
            } else {
                theme.subtext()
            };
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .flex()
                .items_center()
                .gap(px(3.))
                .px(px(4.))
                .py(px(2.))
                .rounded(px(corners::small()))
                .cursor_pointer()
                .hover(|header| header.bg(rgb(theme.hover())))
                .text_color(rgb(tone))
                .child(label)
                .when(active, |header| {
                    header.child(svg().path(arrow).size(px(10.)).text_color(rgb(tone)))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.sort_app_processes(column, cx)))
        };
        div()
            .debug_selector(|| "app-processes-headers".into())
            .flex()
            .items_center()
            .mx(px(6.))
            .px(px(6.))
            .pb(px(4.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .text_size(px(self.config.ui.size * 0.85))
            .child(div().flex_1().min_w_0().child(header(
                Column::Name,
                tr("Name"),
                "app-processes-sort-name",
            )))
            .child(div().w(px(PID)).flex().justify_end().child(header(
                Column::Pid,
                tr("PID"),
                "app-processes-sort-pid",
            )))
            .child(div().w(px(GRAPH)))
            .child(div().w(px(CPU)).flex().justify_end().child(header(
                Column::Cpu,
                tr("CPU"),
                "app-processes-sort-cpu",
            )))
            .child(div().w(px(MEMORY)).flex().justify_end().child(header(
                Column::Memory,
                tr("Memory"),
                "app-processes-sort-memory",
            )))
            .child(div().w(px(END)))
    }

    fn app_process_row(
        &self,
        shown: Shown,
        row: &Row,
        endable: bool,
        processes: &AppProcesses,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let muted = rgb(theme.subtext());
        let index = shown.index;
        let identity = row.entry.identity;
        let waiting = processes.confirming == Some(identity);
        // A process using a core's worth or more stands out, and one that
        // has held a core for half a minute is named as such.
        let busy = row.entry.cpu.is_some_and(|cpu| cpu >= 50.);
        let hog = processes.history.hog(identity);
        let fold = shown.parent.then(|| {
            div()
                .id(("app-process-fold", index))
                .debug_selector(move || format!("app-process-fold-{index}"))
                .flex_none()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(corners::small()))
                .cursor_pointer()
                .hover(|button| button.bg(rgb(theme.active)))
                .child(
                    svg()
                        .path(if shown.collapsed {
                            "icons/chevron-right.svg"
                        } else {
                            "icons/chevron-down.svg"
                        })
                        .size(px(10.))
                        .text_color(muted),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.fold_app_process(identity, cx);
                }))
        });
        div()
            .id(("app-process", index))
            .debug_selector(move || format!("app-process-{index}"))
            .min_h(px(self.config.ui.line_height() + 10.))
            .px(px(6.))
            .flex()
            .items_center()
            .rounded(px(corners::control()))
            .when(waiting, |line| line.bg(rgb(theme.active)))
            .hover(|line| line.bg(rgb(theme.hover())))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(INDENT * row.depth.min(8) as f32))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .overflow_hidden()
                    .child(match fold {
                        Some(fold) => fold.into_any_element(),
                        None => div().flex_none().w(px(16.)).into_any_element(),
                    })
                    .child(div().flex_none().child(row.entry.name.clone()))
                    .when(!endable, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .px(px(6.))
                                .rounded_full()
                                .bg(rgb(theme.active))
                                .text_size(px(self.config.ui.size * 0.8))
                                .child(tr("this app")),
                        )
                    })
                    .when(hog, |line| {
                        let danger = self.theme.danger();
                        line.child(
                            div()
                                .debug_selector(move || format!("app-process-hog-{index}"))
                                .flex_none()
                                .px(px(6.))
                                .rounded_full()
                                .bg(rgb(danger).opacity(0.16))
                                .text_color(rgb(danger))
                                .text_size(px(self.config.ui.size * 0.8))
                                .child(tr("busy 30s+")),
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
                    .w(px(PID))
                    .flex_none()
                    .text_right()
                    .text_color(muted)
                    .child(identity.pid.to_string()),
            )
            .child(self.cpu_graph(processes, identity, index))
            .child(
                div()
                    .w(px(CPU))
                    .flex_none()
                    .text_right()
                    .when(busy, |cell| cell.text_color(rgb(theme.warning())))
                    .child(cpu_text(row.entry.cpu)),
            )
            .child(
                div()
                    .w(px(MEMORY))
                    .flex_none()
                    .text_right()
                    .child(memory_text(row.entry.memory)),
            )
            .child(
                div()
                    .id(("app-process-end", index))
                    .debug_selector(move || format!("app-process-end-{index}"))
                    .w(px(END))
                    .h(px(22.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(corners::small()))
                    .when(endable, |button| {
                        let danger = theme.danger();
                        button
                            .cursor_pointer()
                            .hover(|button| button.bg(rgb(danger).opacity(0.16)))
                            .tooltip(self.hint(tr("End process")))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(12.))
                                    .text_color(rgb(danger)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ask_end_app_process(identity, cx)
                            }))
                    }),
            )
    }

    /// The recent CPU of `identity` as bars, scaled to the largest sample
    /// or a whole core, whichever is more.
    fn cpu_graph(
        &self,
        processes: &AppProcesses,
        identity: crate::processes::Identity,
        index: usize,
    ) -> Div {
        let samples: Vec<f32> = processes.history.cpu(identity).collect();
        let color = rgb(self.theme.primary()).opacity(0.7);
        div()
            .debug_selector(move || format!("app-process-graph-{index}"))
            .w(px(GRAPH))
            .h(px(14.))
            .flex_none()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let peak = samples.iter().copied().fold(100_f32, f32::max);
                        let slot = bounds.size.width / super::history::SAMPLES as f32;
                        // The newest sample sits at the right edge.
                        let start = super::history::SAMPLES - samples.len();
                        for (offset, sample) in samples.iter().enumerate() {
                            let height = (bounds.size.height * (sample / peak)).max(px(1.));
                            let x = bounds.origin.x + slot * (start + offset) as f32;
                            let y = bounds.origin.y + bounds.size.height - height;
                            let bar =
                                Bounds::new(point(x, y), size((slot - px(1.)).max(px(1.)), height));
                            window.paint_quad(fill(bar, color));
                        }
                    },
                )
                .size_full(),
            )
    }

    fn app_process_confirmation(
        &self,
        row: &Row,
        children: usize,
        ending: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let button = |selector: &'static str| {
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .px(px(12.))
                .py(px(6.))
                .rounded(px(corners::control()))
                .cursor_pointer()
        };
        let danger = theme.danger();
        div()
            .debug_selector(|| "app-processes-confirm".into())
            .mx(px(12.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(corners::panel()))
            .border_1()
            .border_color(rgb(danger))
            .bg(rgb(danger).opacity(0.06))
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
                            .hover(|s| s.bg(rgb(theme.hover())))
                            .child(tr("Cancel"))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.cancel_end_app_process(cx)),
                            ),
                    )
                    .when(children > 0, |row| {
                        row.child(
                            button("app-processes-end-branch")
                                .border_1()
                                .border_color(rgb(danger))
                                .text_color(rgb(danger))
                                .hover(|s| s.bg(rgb(danger).opacity(0.12)))
                                .when(ending, |button| button.opacity(0.5))
                                .child(trf("End with {} below it", &[&children]))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.end_app_process(true, cx)),
                                ),
                        )
                    })
                    .child(
                        button("app-processes-end")
                            .bg(rgb(danger))
                            .text_color(rgb(theme.text_on(danger)))
                            .when(ending, |button| button.opacity(0.5))
                            .child(tr("End Process"))
                            .on_click(cx.listener(|this, _, _, cx| this.end_app_process(false, cx))),
                    ),
            )
    }
}
