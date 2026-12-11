//! Claude session drawer rail sections rendered purely from `ClaudeDrawer.activity`:
//! Plan progress, running/finished sub-agents, background shells, and changed files.

use crate::{
    HerdrWindow,
    claude_session::activity::{Activity, PlanStatus, WorkStatus},
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

impl HerdrWindow {
    pub(super) fn render_claude_activity(&self, activity: &Activity) -> Option<Div> {
        if activity.is_empty() {
            return None;
        }
        let mut root = div()
            .debug_selector(|| "claude-drawer-activity".into())
            .flex()
            .flex_col()
            .gap(px(4.));

        if !activity.plan.is_empty() {
            let (done, total) = activity.plan_progress();
            let mut section = div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(self.claude_heading_owned(trf("Plan {}/{}", &[&done, &total])));
            for item in &activity.plan {
                let (mark, color) = match item.status {
                    PlanStatus::Completed => ("\u{2713}", self.theme.ink(self.theme.palette[2])),
                    PlanStatus::InProgress => ("\u{25CF}", self.theme.ink(self.theme.palette[3])),
                    PlanStatus::Pending => ("\u{25CB}", self.theme.muted),
                };
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .child(div().flex_none().text_color(rgb(color)).child(mark))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(item.content.clone()),
                        ),
                );
            }
            root = root.child(section);
        }

        if !activity.sub_agents.is_empty() {
            let mut section = div().flex().flex_col().gap(px(2.)).child(
                self.claude_heading_owned(trf("Sub-agents ({})", &[&activity.sub_agents.len()])),
            );
            for agent in &activity.sub_agents {
                let (status, color) = work_status_label(agent.status, &self.theme);
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(agent.description.clone()),
                        )
                        .child(div().flex_none().text_color(rgb(color)).child(status)),
                );
            }
            root = root.child(section);
        }

        if !activity.shells.is_empty() {
            let mut section =
                div().flex().flex_col().gap(px(2.)).child(
                    self.claude_heading_owned(trf("Shells ({})", &[&activity.shells.len()])),
                );
            for shell in &activity.shells {
                let (status, color) = work_status_label(shell.status, &self.theme);
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(shell.command.clone()),
                        )
                        .child(div().flex_none().text_color(rgb(color)).child(status)),
                );
            }
            root = root.child(section);
        }

        if !activity.changed_files.is_empty() {
            let mut section =
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(self.claude_heading_owned(trf(
                        "Changed files ({})",
                        &[&activity.changed_files.len()],
                    )));
            for file in &activity.changed_files {
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .child(div().flex_1().min_w_0().truncate().child(file.path.clone()))
                        .child(
                            div()
                                .flex_none()
                                .text_color(rgb(self.theme.muted))
                                .child(file.tool.clone()),
                        ),
                );
            }
            root = root.child(section);
        }

        Some(root)
    }

    fn claude_heading_owned(&self, text: String) -> Div {
        div()
            .pt(px(10.))
            .pb(px(4.))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.theme.subtext()))
            .child(text)
    }
}

fn work_status_label(status: WorkStatus, theme: &crate::config::Theme) -> (&'static str, u32) {
    match status {
        WorkStatus::Running => (tr("running"), theme.ink(theme.palette[3])),
        WorkStatus::Done => (tr("done"), theme.ink(theme.palette[2])),
        WorkStatus::Failed => (tr("failed"), theme.ink(theme.palette[1])),
    }
}
