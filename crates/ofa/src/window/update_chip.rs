//! Update runs sent to the background: the status bar chips that show their
//! progress while their dialog is closed and reopen it on a click, and the
//! toast that says how a backgrounded run ended. A chip never cancels: the
//! dialog does that, and Homebrew or a restart cannot be interrupted at all.
use super::HerdrWindow;
use crate::{
    dependencies::{Round, Steps},
    i18n::{tr, trf},
    menu::Page,
    progress::{self, Progress},
    updater::{State, UpdateNotice},
};
use gpui::{prelude::*, *};
use std::sync::PoisonError;

/// The width of a chip's progress bar.
const BAR_WIDTH: f32 = 32.;
/// The bar, the gap and the padding: a chip never shrinks below its bar.
const CHIP_MIN_WIDTH: f32 = BAR_WIDTH + 6. + 16.;

/// The OFA chip's label and bar for `state`. A plain check shows only when
/// the user sent it away, so hourly checks do not blink in the bar.
pub(super) fn app_chip(state: &State, background: bool) -> Option<(String, Progress)> {
    let label = match state {
        // Floored, so the chip never reads 100% before the download is done.
        State::Downloading { received, total } if *total > 0 && received < total => trf(
            "Updating OFA {}%",
            &[&(u128::from(*received) * 100 / u128::from(*total))],
        ),
        State::Downloading { .. } => tr("Updating OFA...").to_owned(),
        State::Installing | State::Upgrading { .. } => tr("Installing OFA...").to_owned(),
        State::Checking if background => tr("Checking for updates...").to_owned(),
        State::Checking
        | State::Disabled(_)
        | State::Idle
        | State::Current
        | State::Available { .. }
        | State::Ready { .. }
        | State::Homebrew { .. }
        | State::Restart { .. }
        | State::Restarting
        | State::Cancelling
        | State::Error(_) => return None,
    };
    let progress = crate::update_panel::update_progress_of(state).unwrap_or(Progress::Busy);
    Some((label, progress))
}

/// The Herdr chip's label and bar: a counted round shows its step.
pub(super) fn herdr_chip(round: Round, steps: &Steps) -> (String, Progress) {
    let step = (steps.done + 1).min(steps.total);
    match (round, steps.total) {
        (Round::Herdr, 0) => (tr("Updating Herdr...").to_owned(), Progress::Busy),
        (Round::Plugins, 0) => (tr("Updating plugins...").to_owned(), Progress::Busy),
        (Round::Herdr, total) => (
            trf("Updating Herdr {}/{}", &[&step, &total]),
            Progress::Working(steps.done as f32 / total as f32),
        ),
        (Round::Plugins, total) => (
            trf("Updating plugins {}/{}", &[&step, &total]),
            Progress::Working(steps.done as f32 / total as f32),
        ),
    }
}

/// The toast text for how a backgrounded app update ended.
pub(super) fn notice_text(notice: &UpdateNotice) -> String {
    match notice {
        UpdateNotice::Available(version) => trf("Update available: {}", &[version]),
        UpdateNotice::Failed(reason) => trf("Update failed: {}", &[reason]),
        UpdateNotice::Homebrew => tr("Update ready to install with Homebrew").to_owned(),
        UpdateNotice::Ready => tr("Ready to install").to_owned(),
        UpdateNotice::Restart => tr("OFA updated; restart to finish").to_owned(),
        UpdateNotice::UpToDate => tr("OFA is up to date").to_owned(),
    }
}

impl HerdrWindow {
    /// The chips in a row that shrinks to nothing and clips them, so a
    /// narrow bar hides a chip rather than pushing the version pill out.
    pub(super) fn render_update_chips(&self, cx: &mut Context<Self>) -> Option<Div> {
        let mut chips = Vec::new();
        if self.menu.page != Some(Page::AppUpdate)
            && let Some((label, progress)) = app_chip(self.updater.state(), self.update_background)
        {
            chips.push(
                self.update_chip(
                    "status-update-app",
                    "status-update-app-progress",
                    label,
                    progress,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_app_update(false, window, cx);
                })),
            );
        }
        if self.dependencies.busy && self.menu.page != Some(Page::Dependencies) {
            let steps = self
                .dependencies
                .steps
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let (label, progress) = herdr_chip(self.dependencies.round, &steps);
            chips.push(
                self.update_chip(
                    "status-update-herdr",
                    "status-update-herdr-progress",
                    label,
                    progress,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_dependencies(window, cx);
                })),
            );
        }
        chips.extend(self.render_cleanup_chip(cx));
        if chips.is_empty() {
            return None;
        }
        Some(
            div()
                .debug_selector(|| "status-update-chips".into())
                .flex()
                .items_center()
                // The status bar's own gap only spaces this row from its
                // neighbours; two chips side by side need theirs.
                .gap(px(6.))
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .children(chips),
        )
    }

    /// A chip selectable as `name`, with its bar selectable as `bar`. It
    /// shrinks and truncates its label before the version pill gives way.
    pub(super) fn update_chip(
        &self,
        name: &'static str,
        bar: &'static str,
        label: String,
        progress: Progress,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let hover = theme.active;
        self.status_pill(div())
            .id(name)
            .debug_selector(move || name.into())
            .flex()
            .items_center()
            .gap(px(6.))
            .flex_shrink_1()
            .min_w(px(CHIP_MIN_WIDTH))
            .overflow_hidden()
            .px_2()
            .whitespace_nowrap()
            .cursor_pointer()
            .text_color(rgb(theme.muted))
            .hover(move |style| style.bg(rgb(hover)))
            .child(div().flex_none().w(px(BAR_WIDTH)).child(progress::bar(
                bar,
                progress,
                crate::menu::accent(theme).into(),
                rgb(theme.active).into(),
            )))
            .child(div().min_w_0().truncate().child(label))
    }

    /// After the updater's poll: a backgrounded run that has come to rest
    /// says how it ended, once. The flag clears even when there is nothing
    /// to say, so a later hourly check stays quiet.
    pub(super) fn finish_background_update(&mut self, previous: &State, cx: &mut Context<Self>) {
        if !self.update_background || !self.updater.settled() {
            return;
        }
        let background = std::mem::take(&mut self.update_background);
        if let Some(notice) = self.updater.notice(previous, background) {
            self.background_toast(tr("App Updates"), notice_text(&notice), cx);
        }
    }

    /// A toast for a backgrounded run's end, queued behind an open menu.
    pub(crate) fn background_toast(&mut self, title: &str, body: String, cx: &mut Context<Self>) {
        // `selected_endpoint` is kept in range; checked so a stale index
        // drops the toast instead of panicking.
        if self.endpoints.get(self.selected_endpoint).is_none() {
            return;
        }
        self.local_transfer_notice(title, body, cx);
    }
}

#[cfg(test)]
mod tests;
