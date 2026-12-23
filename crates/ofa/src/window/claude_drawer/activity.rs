// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/chat/view/rail.rs and chat/view/rail/activity.rs. Changes: sections
// of the Claude session drawer, no folds, spinner or stop buttons; Plan, Work, then Changed.
//! The drawer's activity sections: the plan, sub-agents, background shells
//! and changed files `apply` took from the session's read, each shown only
//! when it has rows. Draws only; the times are measured against the clock.
use crate::{
    HerdrWindow,
    claude_session::activity::{Activity, Job, State, StepStatus, elapsed, running},
    fonts::StyledFont,
    i18n::{tr, trf, trk},
};
use gpui::{prelude::*, *};

/// Rows a section lists; the rest are counted.
const ROWS: usize = 24;

/// A job's state as a word.
fn state_label(state: State) -> &'static str {
    match state {
        State::Done => tr("done"),
        State::Failed => tr("failed"),
        State::Running => tr("running"),
        State::Stopped => tr("stopped"),
    }
}

/// A sub-agent's or shell's state as a mark and its colour, for the drawer
/// and the sidebar's sub-agent rows.
pub(crate) fn job_mark(state: State, theme: &crate::config::Theme) -> (&'static str, u32) {
    match state {
        State::Running => ("\u{25cf}", theme.ink(theme.palette[3])),
        State::Done => ("\u{2713}", theme.ink(theme.palette[2])),
        State::Failed => ("\u{2717}", theme.ink(theme.palette[1])),
        State::Stopped => ("\u{25a0}", theme.muted),
    }
}

/// `path` as its folder, with the separator, and its file name, so a row
/// can cut the folder and keep the name in view.
pub(super) fn split_path(path: &str) -> (&str, &str) {
    path.rfind(['/', '\\'])
        .map_or(("", path), |at| path.split_at(at + 1))
}

impl HerdrWindow {
    fn claude_activity_section(&self, selector: &'static str, title: String) -> Div {
        div()
            .debug_selector(move || selector.into())
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.claude_title(title))
    }

    /// "N more" under a section that lists [`ROWS`] of `count`.
    fn claude_activity_more(&self, count: usize) -> Option<Div> {
        (count > ROWS).then(|| self.claude_note(trf("{} more", &[&(count - ROWS)])))
    }

    fn claude_activity_row(&self, mark: &'static str, color: u32, text: String) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .w(px(12.))
                    .text_color(rgb(color))
                    .child(mark),
            )
            .child(div().flex_1().min_w_0().truncate().child(text))
    }

    fn claude_job_row(&self, job: &Job, now: i64) -> Div {
        let theme = &self.theme;
        let (mark, color) = job_mark(job.state, theme);
        let label = if job.label.is_empty() {
            tr("(no description)").to_owned()
        } else {
            job.label.clone()
        };
        let when = job
            .elapsed(now)
            .map(|seconds| format!("{} · ", elapsed(seconds)))
            .unwrap_or_default();
        self.claude_activity_row(mark, color, label)
            .debug_selector(|| "claude-drawer-job".into())
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(format!("{when}{}", state_label(job.state))),
            )
    }

    fn claude_jobs(
        &self,
        selector: &'static str,
        title: &'static str,
        jobs: &[Job],
        now: i64,
    ) -> Option<Div> {
        if jobs.is_empty() {
            return None;
        }
        let title = match running(jobs) {
            0 => tr(title).to_owned(),
            count => trf("{} · {} running", &[&tr(title), &count]),
        };
        Some(
            self.claude_activity_section(selector, title)
                .children(
                    jobs.iter()
                        .take(ROWS)
                        .map(|job| self.claude_job_row(job, now)),
                )
                .children(self.claude_activity_more(jobs.len())),
        )
    }

    /// The sections with rows, in the drawer's order.
    pub(super) fn render_claude_activity(&self, activity: &Activity) -> Vec<Div> {
        let theme = &self.theme;
        let now = chrono::Utc::now().timestamp();
        let mut sections = Vec::new();
        if !activity.plan.is_empty() {
            let title = trf("Plan {}/{}", &[&activity.plan_done(), &activity.plan.len()]);
            sections.push(
                self.claude_activity_section("claude-drawer-plan", title)
                    .children(activity.plan.iter().take(ROWS).map(|step| {
                        let (mark, color) = match step.status {
                            StepStatus::Completed => ("\u{2713}", theme.ink(theme.palette[2])),
                            StepStatus::InProgress => ("\u{25b8}", theme.ink(theme.palette[3])),
                            StepStatus::Pending => ("\u{25cb}", theme.muted),
                        };
                        self.claude_activity_row(mark, color, step.text.clone())
                            .when(step.status == StepStatus::Completed, |row| {
                                row.text_color(rgb(theme.muted))
                            })
                    }))
                    .children(self.claude_activity_more(activity.plan.len())),
            );
        }
        sections.extend(self.claude_jobs(
            "claude-drawer-sub-agents",
            trk("Sub-agents"),
            &activity.sub_agents,
            now,
        ));
        sections.extend(self.claude_jobs(
            "claude-drawer-shells",
            trk("Shells"),
            &activity.shells,
            now,
        ));
        if !activity.changed_files.is_empty() {
            let title = trf("Changed files · {}", &[&activity.changed_files.len()]);
            sections.push(
                self.claude_activity_section("claude-drawer-changed-files", title)
                    .children(activity.changed_files.iter().take(ROWS).map(|path| {
                        let (folder, name) = split_path(path);
                        // The folder gives way first, so the file name stays.
                        div()
                            .debug_selector(|| "claude-drawer-changed-file".into())
                            .flex()
                            .min_w_0()
                            .overflow_hidden()
                            .text_font(&self.config.terminal)
                            .text_xs()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(rgb(theme.muted))
                                    .child(folder.to_owned()),
                            )
                            .child(
                                div()
                                    .debug_selector(|| "claude-drawer-changed-name".into())
                                    .flex_none()
                                    .child(name.to_owned()),
                            )
                    }))
                    .children(self.claude_activity_more(activity.changed_files.len())),
            );
        }
        sections
    }
}
