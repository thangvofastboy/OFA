//! The rows under the focused Claude Code agent's sidebar row: its
//! sub-agents, running and lately ended, each with how long it ran.
//! Clicking one shows the agent's pane, as clicking the agent does.

use crate::{
    HerdrWindow, NavigationTarget,
    claude_session::activity::elapsed,
    i18n::{tr, trf},
    sidebar::{cell::RowContext, label_text, line_height, sub_agents::shown},
    window::claude_drawer::job_mark,
};
use gpui::{prelude::*, *};
use herdr_client::protocol::ClientShellAgent;

impl HerdrWindow {
    /// `cell`, the row of endpoint `index`'s `agent`, with its sub-agents'
    /// rows under it when it is the agent they are shown for. Without rows
    /// the cell comes back as it was, so the list's children stay the same.
    pub(super) fn with_sub_agents(
        &self,
        cell: Stateful<Div>,
        index: usize,
        agent: &ClientShellAgent,
        row_cx: &RowContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = agent
            .focused
            .then(|| self.sub_agent_rows(index, &agent.pane_id, row_cx, cx))
            .flatten();
        match rows {
            Some(rows) => div()
                .flex()
                .flex_col()
                .child(cell)
                .child(rows)
                .into_any_element(),
            None => cell.into_any_element(),
        }
    }

    fn sub_agent_rows(
        &self,
        index: usize,
        pane_id: &str,
        row_cx: &RowContext,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if index != self.selected_endpoint {
            return None;
        }
        let jobs = self.sub_agents_held(pane_id)?;
        let now = chrono::Utc::now().timestamp();
        let (rows, hidden) = shown(jobs, now);
        if rows.is_empty() {
            return None;
        }
        let font = row_cx.font;
        let theme = row_cx.theme;
        let look = row_cx.look;
        let left = look.content_x() + row_cx.nest + look.nest_indent();
        let line = |selector: String| {
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .h(px(line_height(font)))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.))
                .w_full()
                .min_w_0()
                .pl(px(left))
                .pr(px(look.content_x()))
                .text_size(px((font.size * 0.85).round()))
                .cursor_pointer()
        };
        let endpoint = &self.endpoints.get(index)?.id;
        let mut list = div().flex().flex_col().w_full();
        for (i, job) in rows.into_iter().enumerate() {
            let (mark, color) = job_mark(job.state, theme);
            let label = if job.label.is_empty() {
                tr("(no description)")
            } else {
                job.label.as_str()
            };
            let when = job.elapsed(now).map(elapsed).unwrap_or_default();
            list = list.child(
                line(format!("sub-agent-{pane_id}-{i}"))
                    .child(div().flex_none().text_color(rgb(color)).child(mark))
                    .child(div().flex_1().min_w_0().truncate().child(label_text(label)))
                    .child(div().flex_none().text_color(rgb(theme.muted)).child(when))
                    .on_click(show_pane(endpoint, pane_id, cx)),
            );
        }
        if hidden > 0 {
            list = list.child(
                line(format!("sub-agents-more-{pane_id}"))
                    .text_color(rgb(theme.muted))
                    .child(trf("{} more", &[&hidden]))
                    .on_click(show_pane(endpoint, pane_id, cx)),
            );
        }
        Some(list)
    }
}

/// Shows `pane_id` of `endpoint`, as a click on its agent's row does.
fn show_pane(
    endpoint: &str,
    pane_id: &str,
    cx: &mut Context<HerdrWindow>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let endpoint = endpoint.to_owned();
    let pane = pane_id.to_owned();
    cx.listener(move |this, _: &ClickEvent, window, cx| {
        this.navigate_endpoint(&endpoint, NavigationTarget::Pane(&pane), cx);
        window.focus(&this.focus, cx);
    })
}
