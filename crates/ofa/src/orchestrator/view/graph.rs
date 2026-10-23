//! The Graph tab: the checkout's recent commits, each in the lane of its
//! branch line. Read on a worker when the tab is shown. It only reads the
//! history; rewriting it stays with Git.

use super::{
    OrchestratorView,
    look::{BLUE, CYAN, GREEN, MAGENTA, YELLOW},
};
use crate::git_canvas::{self, GitGraphLayout};
use crate::i18n::{tr, trf};
use gpui::{prelude::*, *};

/// The accent each lane takes, in turn.
const LANE_HUES: [usize; 5] = [GREEN, BLUE, MAGENTA, YELLOW, CYAN];
/// Width of one lane column, in logical pixels.
const LANE: f32 = 14.;
const DOT: f32 = 8.;

impl OrchestratorView {
    /// Reads the checkout's commit graph again, off the UI thread.
    pub(super) fn reload_graph(&mut self, cx: &mut Context<Self>) {
        if self.graph_loading {
            return;
        }
        // Git runs on this machine, so a checkout on another host cannot be read.
        if !matches!(
            self.request.target,
            herdr_client::ConnectTarget::Local | herdr_client::ConnectTarget::Session { .. }
        ) {
            self.graph = None;
            self.graph_error =
                Some(tr("The Graph tab reads checkouts on this machine only.").to_owned());
            cx.notify();
            return;
        }
        self.graph_loading = true;
        let checkout = self.request.checkout.clone();
        let task = cx
            .background_executor()
            .spawn(async move { git_canvas::read(&checkout, &|| false) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.graph_loading = false;
                match result {
                    Ok(layout) => {
                        this.graph = Some(layout);
                        this.graph_error = None;
                    }
                    Err(error) => this.graph_error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The Graph tab's page, scrolled inside the tab.
    pub(super) fn render_graph(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let refresh = div()
            .id("orchestrator-graph-refresh")
            .px_2()
            .py(px(3.))
            .rounded_md()
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.active)))
            .child(if self.graph_loading {
                tr("Reading\u{2026}")
            } else {
                tr("Refresh")
            })
            .on_click(cx.listener(|this, _, _, cx| this.reload_graph(cx)));
        let page = div()
            .id("orchestrator-graph")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .gap_1()
            .child(div().flex().justify_end().child(refresh));
        if let Some(error) = &self.graph_error {
            return page
                .child(
                    div()
                        .text_color(rgb(theme.ink(0xd96b6b)))
                        .child(error.clone()),
                )
                .into_any_element();
        }
        let Some(layout) = &self.graph else {
            return page
                .child(
                    div()
                        .text_color(rgb(theme.muted))
                        .child(tr("Reading the commit graph\u{2026}")),
                )
                .into_any_element();
        };
        let page = page.child(
            div()
                .text_size(look.small())
                .text_color(rgb(theme.muted))
                .child(trf(
                    "{} commits \u{b7} {} lanes",
                    &[&layout.nodes.len(), &layout.max_lanes],
                )),
        );
        let page = layout
            .nodes
            .iter()
            .fold(page, |page, node| page.child(self.graph_row(node, layout)));
        let page = if layout.nodes.len() >= git_canvas::LIMIT {
            page.child(
                div()
                    .text_color(rgb(theme.muted))
                    .child(trf("Showing the newest {} commits.", &[&git_canvas::LIMIT])),
            )
        } else {
            page
        };
        page.into_any_element()
    }

    fn graph_row(&self, node: &git_canvas::GitCommitNode, layout: &GitGraphLayout) -> Div {
        let look = &self.look;
        let theme = &look.theme;
        let gutter = (0..layout.max_lanes).map(|lane| {
            let cell = div()
                .w(px(LANE))
                .h(px(DOT + 8.))
                .flex()
                .items_center()
                .justify_center();
            if lane == node.lane {
                cell.child(
                    div()
                        .size(px(DOT))
                        .rounded_full()
                        .bg(rgb(look.hue(LANE_HUES[lane % LANE_HUES.len()]))),
                )
            } else {
                cell
            }
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_1()
            .child(div().flex().flex_none().children(gutter))
            .child(
                div()
                    .flex_none()
                    .font_family("monospace")
                    .text_color(rgb(theme.muted))
                    .child(node.hash.chars().take(7).collect::<String>()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(theme.foreground))
                    .child(node.summary.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(look.small())
                    .text_color(rgb(theme.muted))
                    .child(node.author.clone()),
            )
    }
}
