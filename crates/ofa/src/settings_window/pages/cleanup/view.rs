//! The Clean up page's rows, drawn from the config and the state copy only.
use super::super::super::{SettingsWindow, inputs::DropdownField, ui};
use super::super::text_fields::TextKey;
use super::{Change, Problem, SCHEDULES};
use crate::{
    config::corners,
    housekeeping::{HostSkip, JobResult, Outcome, Record, Trigger},
    i18n::{tr, trf, trk},
};
use gpui::{prelude::*, *};

/// Runs listed before "Show all".
pub(in crate::settings_window) const HISTORY_SHOWN: usize = 5;

impl SettingsWindow {
    pub(in crate::settings_window) fn render_cleanup(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let cleanup = &self.config.cleanup;
        let hours = cleanup.auto_every_hours;
        let selected = SCHEDULES
            .iter()
            .position(|(value, _)| value.parse() == Ok(hours));
        let schedule = self.choice_dropdown(
            DropdownField::CleanupSchedule,
            &SCHEDULES,
            selected,
            trf("Every {} hours", &[&hours]),
            cx,
        );
        let schedule_row = ui::row(theme, "cleanup-schedule", tr("Schedule"))
            .description(tr(
                "Scans and cleans up on its own. A missed run happens once, soon after OFA starts.",
            ))
            .control(schedule);
        let schedule_row = match self.cleanup_blocked() {
            Some(reason) if hours == 0 => schedule_row.disabled(reason),
            _ => schedule_row,
        };
        div()
            .flex()
            .flex_col()
            .child(ui::section(
                theme,
                trk("Automatic clean up"),
                Some(ui::Source::Local),
            ))
            .children(self.cleanup_failure())
            .children(self.cleanup_notice(cx))
            .children(self.cleanup_confirm(cx))
            .child(self.scope_row(
                "cleanup-after-scan",
                tr("After a scan"),
                trf(
                    "Deletes what the AI picks as safe after a scan you start, following a {} s countdown you can stop.",
                    &[&crate::cleanup::auto::AUTO_AFTER_SCAN_SECS],
                ),
                cleanup.auto_after_scan,
                Change::AfterScan(!cleanup.auto_after_scan),
                cx,
            ))
            .child(schedule_row)
            .child(self.text_row(
                TextKey::CleanupEveryHours,
                "cleanup-every-hours",
                tr("Custom interval (hours)"),
                tr("Hours between scheduled clean ups, 6 to 2160. Empty turns the schedule off."),
                tr("Use a whole number from 6 to 2160."),
                cx,
            ))
            .child(self.text_row(
                TextKey::CleanupDelay,
                "cleanup-delay",
                tr("Countdown (seconds)"),
                tr("How long a scheduled clean up waits before it deletes, 10 to 600."),
                tr("Use a whole number from 10 to 600."),
                cx,
            ))
            .child(self.text_row(
                TextKey::CleanupMaxGib,
                "cleanup-max-gib",
                tr("Most per run (GiB)"),
                tr("The most one automatic clean up deletes, 1 to 4096."),
                tr("Use a whole number from 1 to 4096."),
                cx,
            ))
            .child(self.scope_row(
                "cleanup-ssh",
                tr("Connected SSH devices"),
                tr("The automatic clean ups also run on connected SSH devices, with the same limits.")
                    .to_owned(),
                cleanup.auto_ssh,
                Change::Ssh(!cleanup.auto_ssh),
                cx,
            ))
            .child(self.render_junk(cx))
            .child(ui::section(theme, trk("Recent automatic clean ups"), None))
            .children(self.cleanup_history(cx))
            .child(ui::section(theme, trk("Docker"), Some(ui::Source::Local)))
            .child(self.text_row(
                TextKey::DockerIdleHours,
                "cleanup-docker-idle",
                tr("Idle after (hours)"),
                tr("Awake hours a container must stay quiet before the drawer offers to stop it."),
                tr("Use a whole number above zero."),
                cx,
            ))
            .child(self.text_row(
                TextKey::DockerUptimeDays,
                "cleanup-docker-uptime",
                tr("Long running after (days)"),
                tr("Days a container must be up before the drawer offers it as long running."),
                tr("Use a whole number above zero."),
                cx,
            ))
            .child(self.text_row(
                TextKey::DockerKeep,
                "cleanup-docker-keep",
                tr("Never offer to stop"),
                tr("Container or compose project names, comma separated."),
                tr("Use Docker container or compose project names, at most 64."),
                cx,
            ))
    }

    /// A switch for one automatic clean up key. Turning off always works;
    /// turning on waits while the state file cannot be written.
    fn scope_row(
        &self,
        id: &'static str,
        title: &'static str,
        description: String,
        on: bool,
        change: Change,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let blocked = self.cleanup_blocked().filter(|_| !on);
        let enabled = blocked.is_none();
        let toggle_id = format!("{id}-toggle");
        let row = ui::row(&self.theme, id, title)
            .description(description)
            .control(
                ui::toggle(&self.theme, toggle_id, on, enabled).when(enabled, |toggle| {
                    toggle.on_click(cx.listener(move |this, _, _, cx| {
                        this.change_cleanup(change, cx);
                    }))
                }),
            );
        match blocked {
            Some(reason) => row.disabled(reason),
            None => row,
        }
    }

    /// What the last write could not do, until the page is left or a write
    /// succeeds.
    fn cleanup_failure(&self) -> Option<ui::Row> {
        let description = match self.cleanup.problem? {
            Problem::KeyNotSaved => tr("The setting could not be saved to the config file."),
            Problem::NotDisarmed => {
                tr("Turning it off could not be recorded, so nothing changed. It is still on.")
            }
            Problem::NotRecorded | Problem::OtherVersion => return None,
        };
        Some(ui::row(&self.theme, "cleanup-failed", tr("Not saved")).description(description))
    }

    /// Why the automatic clean ups are not as the config asks, if they are
    /// not: a state file it must not write, a confirm that was not saved, or
    /// a flag on that nothing confirmed.
    fn cleanup_notice(&self, cx: &mut Context<Self>) -> Option<ui::Row> {
        let theme = &self.theme;
        if let Some(reason) = self.cleanup_blocked() {
            return Some(
                ui::row(theme, "cleanup-blocked", tr("Cannot turn on")).description(reason),
            );
        }
        let unarmed = self.cleanup_unarmed().any();
        let description = match self.cleanup.problem {
            Some(Problem::NotRecorded) if unarmed => {
                tr("The confirm could not be saved, so nothing runs on its own yet.")
            }
            _ if unarmed => {
                tr("On in the config file but not confirmed: confirm in Settings > Clean up")
            }
            _ => return None,
        };
        Some(
            ui::row(theme, "cleanup-not-confirmed", tr("Not confirmed"))
                .description(description)
                .control(
                    ui::button(theme, "cleanup-not-confirmed-confirm", tr("Confirm"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_unarmed(cx))),
                ),
        )
    }

    /// The panel that asks before an automatic clean up turns on: what it
    /// may delete and what it never does.
    fn cleanup_confirm(&self, cx: &mut Context<Self>) -> Option<Div> {
        let pending = self.cleanup.pending?;
        let theme = &self.theme;
        let mut cleanup = self.config.cleanup.clone();
        if let Some(change) = pending.change {
            change.apply(&mut cleanup);
        }
        let mut scopes = Vec::new();
        if pending.confirm.after_scan {
            scopes.push(tr("After each scan you start").to_owned());
        }
        if pending.confirm.schedule {
            scopes.push(trf(
                "Every {} hours, on its own",
                &[&cleanup.auto_every_hours],
            ));
        }
        if pending.confirm.ssh {
            scopes.push(tr("On connected SSH devices too").to_owned());
        }
        let text = |text: String| {
            div()
                .text_size(rems(11. / 16.))
                .line_height(px(15.))
                .text_color(rgb(theme.subtext()))
                .child(text)
        };
        Some(
            div()
                .debug_selector(|| "cleanup-confirm".into())
                .flex()
                .flex_col()
                .gap(px(6.))
                .mt(px(10.))
                .p(px(12.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.danger()))
                .child(
                    div()
                        .text_size(rems(12. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .child(tr("Turn on automatic clean up?")),
                )
                .children(
                    scopes
                        .into_iter()
                        .map(|scope| div().text_size(rems(12. / 16.)).child(format!("\u{2022} {scope}"))),
                )
                .child(text(trf(
                    "It may delete what the AI picks as safe: build caches and artifacts, dev tool caches, logs, merged worktrees, and unused Docker images and build cache. Up to {} GiB per run, after a countdown you can stop.",
                    &[&cleanup.auto_max_gib],
                )))
                .child(text(
                    tr("It never deletes anything in a project or folder a terminal pane is in, system files that need root, the Trash, temp folders, snap data, or Docker containers and volumes, and it never stops a container.")
                        .to_owned(),
                ))
                .children(pending.confirm.schedule.then(|| {
                    text(
                        tr("Before a scheduled clean up deletes anything, OFA warns on the desktop, even with notifications off.")
                            .to_owned(),
                    )
                    .debug_selector(|| "cleanup-confirm-warning".into())
                }))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            ui::danger_button(theme, "cleanup-confirm-yes", tr("Turn on"), true)
                                .on_click(cx.listener(|this, _, _, cx| this.confirm_cleanup(cx))),
                        )
                        .child(
                            ui::button(theme, "cleanup-confirm-no", tr("Cancel"), true)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_cleanup(cx))),
                        ),
                ),
        )
    }

    /// The last runs, newest first, and a way to see them all.
    fn cleanup_history(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(read) = &self.cleanup.read else {
            return Vec::new();
        };
        let history = &read.state.history;
        if history.is_empty() {
            return vec![
                ui::row(
                    theme,
                    "cleanup-history-empty",
                    tr("No automatic clean up has run yet"),
                )
                .into_any_element(),
            ];
        }
        let shown = if self.cleanup.show_all {
            history.len()
        } else {
            HISTORY_SHOWN
        };
        let mut rows: Vec<AnyElement> = history
            .iter()
            .take(shown)
            .enumerate()
            .map(|(index, record)| {
                ui::row(
                    theme,
                    format!("cleanup-history-{index}"),
                    record_title(record),
                )
                .description(record_text(record))
                .into_any_element()
            })
            .collect();
        if history.len() > HISTORY_SHOWN {
            let label = if self.cleanup.show_all {
                tr("Show fewer")
            } else {
                tr("Show all")
            };
            rows.push(
                div()
                    .flex()
                    .py(px(6.))
                    .child(
                        ui::button(theme, "cleanup-history-all", label, true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.cleanup.show_all = !this.cleanup.show_all;
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element(),
            );
        }
        rows
    }
}

/// When a run started, what started it, and where.
fn record_title(record: &Record) -> String {
    let when = record
        .at
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M");
    let by = match &record.trigger {
        Trigger::AfterScan => tr("After a scan"),
        Trigger::PhoneRunNow { .. } => tr("Run now from a phone"),
        Trigger::RunNow => tr("Run now in Settings"),
        Trigger::Schedule => tr("Scheduled"),
    };
    match &record.host {
        Some(host) => format!("{when} \u{b7} {}", trf("{} on {}", &[&by, host])),
        None => format!("{when} \u{b7} {by}"),
    }
}

/// What a run did.
fn record_text(record: &Record) -> String {
    if let Some(reason) = record.skipped {
        let why = match reason {
            HostSkip::Busy => tr("another clean up ran, or its window's drawer was in use"),
            HostSkip::Cancelled => tr("the run before it was cancelled"),
            HostSkip::Disconnected => tr("no window was connected to it"),
            HostSkip::InUse => tr("a running program used everything it offered"),
            HostSkip::TurnedOff => tr("SSH devices were turned off"),
            HostSkip::Unidentified => tr("the device could not say which it is"),
            HostSkip::Unreachable => tr("its scan failed: not reached or not supported"),
        };
        return trf("Skipped: {}", &[&why]);
    }
    match (record.outcome, record.result) {
        (Outcome::Cancelled, _) => tr("Cancelled").to_owned(),
        (
            Outcome::Done,
            JobResult::Files {
                freed,
                left,
                removed,
            },
        ) => trf(
            "Freed {}: {} removed, {} left alone",
            &[&crate::window::bytes_text(freed), &removed, &left],
        ),
        (Outcome::Done, JobResult::Processes { left, stopped, .. }) => {
            trf("{} stopped, {} left alone", &[&stopped, &left])
        }
    }
}
