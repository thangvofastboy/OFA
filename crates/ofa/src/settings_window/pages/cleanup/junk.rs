//! Clean up > Junk processes: the junk schedule, the SIGTERM wait, Docker
//! stopping and Run now. Turning a scope on asks first, as the automatic
//! clean ups do: the key is written, then the scope armed on the confirm;
//! any turn-off disarms. Run now needs the schedule armed, so a person who
//! never confirmed cannot stop anything with one click.
use super::super::super::{SettingsWindow, inputs::DropdownField, ui};
use super::super::text_fields::TextKey;
use super::{Files, Outcome, Problem, Written};
use crate::{
    config::{AutoScopes, JunkChange, JunkScopes, corners},
    housekeeping::state::{self, Granter, SkipReason, State, junk::JunkScope},
    i18n::{tr, trf, trk},
};
use gpui::{prelude::*, *};
use std::sync::Arc;

/// The junk schedule dropdown's choices, in minutes; another interval
/// shows as itself.
pub(in crate::settings_window) const JUNK_SCHEDULES: [(&str, &str); 5] = [
    ("0", trk("Off")),
    ("15", trk("Every 15 minutes")),
    ("60", trk("Hourly")),
    ("360", trk("Every 6 hours")),
    ("1440", trk("Daily")),
];

/// The minutes the junk schedule dropdown's pick `index` sets.
pub(in crate::settings_window) fn junk_schedule_minutes(index: usize) -> Option<u64> {
    JUNK_SCHEDULES.get(index)?.0.parse().ok()
}

/// A junk change the confirm panel asks about, or one saved at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) struct Pending {
    after: JunkScopes,
    before: JunkScopes,
    /// `None` confirms what the config already asks for.
    change: Option<JunkChange>,
    /// The scopes the panel lists, which its confirm arms.
    pub(in crate::settings_window) confirm: JunkScopes,
}

/// What the last Run now did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum RunNow {
    Starting,
    Started,
    Refused(SkipReason),
}

impl SettingsWindow {
    /// The junk scopes the config asks for that nothing armed.
    fn junk_unarmed(&self) -> JunkScopes {
        self.cleanup
            .read
            .as_ref()
            .map_or_else(JunkScopes::default, |read| {
                read.state
                    .junk_not_confirmed(self.config.cleanup.junk_scopes())
            })
    }

    /// The junk scopes that act now: on and armed.
    fn junk_active(&self) -> JunkScopes {
        self.cleanup
            .read
            .as_ref()
            .map_or_else(JunkScopes::default, |read| {
                read.state.junk_active(self.config.cleanup.junk_scopes())
            })
    }

    /// Applies `change`: after the confirm panel when it turns a junk scope
    /// on, otherwise at once.
    pub(in crate::settings_window) fn change_junk(
        &mut self,
        change: JunkChange,
        cx: &mut Context<Self>,
    ) {
        let before = self.config.cleanup.junk_scopes();
        let mut cleanup = self.config.cleanup.clone();
        change.apply(&mut cleanup);
        let after = cleanup.junk_scopes();
        let turns_on = after.turns_on_from(before);
        if turns_on && self.cleanup_blocked().is_some() {
            cx.notify();
            return;
        }
        let unread = State::default();
        let state = self
            .cleanup
            .read
            .as_ref()
            .map_or(&unread, |read| &read.state);
        let confirm = if turns_on {
            state.junk_to_confirm(before, after)
        } else {
            JunkScopes::default()
        };
        let pending = Pending {
            after,
            before,
            change: Some(change),
            confirm,
        };
        if confirm.any() {
            self.cleanup.junk_pending = Some(pending);
            cx.notify();
            return;
        }
        self.cleanup.junk_pending = None;
        self.write_junk(pending, cx);
    }

    fn confirm_unarmed_junk(&mut self, cx: &mut Context<Self>) {
        let scopes = self.config.cleanup.junk_scopes();
        let confirm = self.junk_unarmed();
        if !confirm.any() || self.cleanup_blocked().is_some() {
            return;
        }
        self.cleanup.junk_pending = Some(Pending {
            after: scopes,
            before: scopes,
            change: None,
            confirm,
        });
        cx.notify();
    }

    pub(in crate::settings_window) fn confirm_junk(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.cleanup.junk_pending else {
            return;
        };
        if self.busy() || self.quitting {
            return;
        }
        self.cleanup.junk_pending = None;
        self.write_junk(pending, cx);
    }

    pub(in crate::settings_window) fn cancel_junk(&mut self, cx: &mut Context<Self>) {
        self.cleanup.junk_pending = None;
        cx.notify();
    }

    fn write_junk(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let Some(files) = self.cleanup_files() else {
            return;
        };
        let auto = self.config.cleanup.auto_scopes();
        let written: Written = Arc::default();
        let slot = written.clone();
        let operation = move || -> crate::Result<()> {
            let (outcome, result) = write_junk_files(&files, auto, pending);
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(outcome);
            }
            result
        };
        let load = self.cleanup_loader(cx);
        self.save_with_completion(
            operation,
            load,
            false,
            move |this, _, cx| this.finish_cleanup_write(&written, cx),
            cx,
        );
    }

    /// Starts a junk clean up now, as the schedule would, under the shared
    /// run lock so no other OFA runs one meanwhile.
    #[cfg(target_os = "linux")]
    fn run_junk_now(&mut self, cx: &mut Context<Self>) {
        if self.cleanup.junk_run == Some(RunNow::Starting) || !self.junk_active().schedule {
            return;
        }
        self.cleanup.junk_run = Some(RunNow::Starting);
        let taken = cx.background_executor().spawn(async {
            state::path().and_then(|path| {
                crate::housekeeping::lock::try_run_lock(&path).map(|lock| (path, lock))
            })
        });
        cx.spawn(async move |this, cx| {
            let result = match taken.await {
                Err(error) => {
                    tracing::warn!(%error, "Junk clean up run lock not taken");
                    RunNow::Refused(SkipReason::Busy)
                }
                Ok((_, None)) => RunNow::Refused(SkipReason::OtherProcess),
                Ok((path, Some(lock))) => {
                    let started = cx.update(|cx| {
                        crate::window::start_junk_run(crate::housekeeping::Trigger::RunNow, cx)
                    });
                    match started {
                        Ok(()) => {
                            crate::housekeeping::schedule::hold_until_ended(lock, move || {
                                let stamped = crate::housekeeping::schedule::attempted_at(
                                    &path,
                                    crate::housekeeping::JobKind::Processes,
                                    chrono::Utc::now(),
                                );
                                if let Err(error) = stamped {
                                    tracing::warn!(%error, "Junk clean up attempt not stamped");
                                }
                                true
                            });
                            RunNow::Started
                        }
                        Err(reason) => RunNow::Refused(reason),
                    }
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.cleanup.junk_run = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The "Junk processes" section.
    pub(in crate::settings_window) fn render_junk(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let section = div().flex().flex_col().child(ui::section(
            theme,
            trk("Junk processes"),
            Some(ui::Source::Local),
        ));
        if !cfg!(target_os = "linux") {
            return section.child(
                ui::row(theme, "cleanup-junk-unsupported", tr("Not supported"))
                    .description(tr("Junk process clean up runs on Linux only.")),
            );
        }
        let cleanup = &self.config.cleanup;
        let minutes = cleanup.junk_every_minutes;
        let selected = JUNK_SCHEDULES
            .iter()
            .position(|(value, _)| value.parse() == Ok(minutes));
        let schedule = self.choice_dropdown(
            DropdownField::JunkSchedule,
            &JUNK_SCHEDULES,
            selected,
            trf("Every {} minutes", &[&minutes]),
            cx,
        );
        let schedule_row = ui::row(theme, "cleanup-junk-schedule", tr("Schedule"))
            .description(tr(
                "Stops dev servers, watchers and tools a closed pane or an earlier OFA left running, after seeing them twice a minute apart.",
            ))
            .control(schedule);
        let schedule_row = match self.cleanup_blocked() {
            Some(reason) if minutes == 0 => schedule_row.disabled(reason),
            _ => schedule_row,
        };
        let docker_on = cleanup.junk_docker;
        let docker_blocked = (!docker_on && minutes == 0)
            .then(|| tr("Turn the junk schedule on first"))
            .or_else(|| self.cleanup_blocked().filter(|_| !docker_on));
        let docker_toggle = ui::toggle(
            theme,
            "cleanup-junk-docker-toggle",
            docker_on,
            docker_blocked.is_none(),
        )
        .when(docker_blocked.is_none(), |toggle| {
            toggle.on_click(cx.listener(move |this, _, _, cx| {
                this.change_junk(JunkChange::Docker(!docker_on), cx);
            }))
        });
        let docker_row = ui::row(theme, "cleanup-junk-docker", tr("Docker containers"))
            .description(tr(
                "Also stop running containers no open project uses, after 30 minutes up. Never removes them.",
            ))
            .control(docker_toggle);
        let docker_row = match docker_blocked {
            Some(reason) => docker_row.disabled(reason),
            None => docker_row,
        };
        section
            .children(self.junk_notice(cx))
            .children(self.junk_confirm(cx))
            .child(schedule_row)
            .child(self.text_row(
                TextKey::JunkTermSecs,
                "cleanup-junk-term",
                tr("Wait after SIGTERM (seconds)"),
                tr("How long a junk process gets to exit before SIGKILL, 2 to 60."),
                tr("Use a whole number from 2 to 60."),
                cx,
            ))
            .child(docker_row)
            .child(self.junk_run_row(cx))
    }

    fn junk_run_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let theme = &self.theme;
        let armed = self.junk_active().schedule;
        let description = match self.cleanup.junk_run {
            Some(RunNow::Starting) => tr("Starting…").to_owned(),
            Some(RunNow::Started) => {
                tr("Looking for junk. What it stops shows in a toast and in the recent clean ups.")
                    .to_owned()
            }
            Some(RunNow::Refused(reason)) => refused_text(reason).to_owned(),
            None if armed => {
                tr("Looks now, then again a minute later, and stops what both looks found.")
                    .to_owned()
            }
            None => tr("Turn the junk schedule on and confirm it first.").to_owned(),
        };
        let enabled = armed && self.cleanup.junk_run != Some(RunNow::Starting);
        let button = ui::button(theme, "cleanup-junk-run-now", tr("Run now"), enabled);
        #[cfg(target_os = "linux")]
        let button = button.when(enabled, |button| {
            button.on_click(cx.listener(|this, _, _, cx| this.run_junk_now(cx)))
        });
        #[cfg(not(target_os = "linux"))]
        let _ = cx;
        ui::row(theme, "cleanup-junk-run", tr("Run now"))
            .description(description)
            .control(button)
    }

    /// Why the junk scopes are not as the config asks, with a Confirm.
    fn junk_notice(&self, cx: &mut Context<Self>) -> Option<ui::Row> {
        if self.cleanup_blocked().is_some() || !self.junk_unarmed().any() {
            return None;
        }
        Some(
            ui::row(
                &self.theme,
                "cleanup-junk-not-confirmed",
                tr("Not confirmed"),
            )
            .description(tr(
                "On in the config file but not confirmed: confirm in Settings > Clean up",
            ))
            .control(
                ui::button(
                    &self.theme,
                    "cleanup-junk-not-confirmed-confirm",
                    tr("Confirm"),
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| this.confirm_unarmed_junk(cx))),
            ),
        )
    }

    /// The panel that asks before junk clean up turns on: what it stops and
    /// what it never does.
    fn junk_confirm(&self, cx: &mut Context<Self>) -> Option<Div> {
        let pending = self.cleanup.junk_pending?;
        let theme = &self.theme;
        let mut cleanup = self.config.cleanup.clone();
        if let Some(change) = pending.change {
            change.apply(&mut cleanup);
        }
        let mut lines = Vec::new();
        if pending.confirm.schedule {
            lines.push(trf(
                "Every {} minutes, it stops processes a closed pane or an earlier OFA left running: dev servers, watchers, language servers and MCP servers. Each gets SIGTERM, then SIGKILL after {} s.",
                &[&cleanup.junk_every_minutes, &cleanup.junk_term_secs],
            ));
        }
        if pending.confirm.docker {
            lines.push(
                tr("It also stops running Docker containers no open project uses, once they have been up 30 minutes. It never removes a container or a volume.")
                    .to_owned(),
            );
        }
        lines.push(
            tr("It never stops a process in an open pane, anything a person runs as root, a GUI app, an editor, a supervisor or what it is not sure about, and it checks each one again right before each signal.")
                .to_owned(),
        );
        let text = |text: String| {
            div()
                .text_size(rems(11. / 16.))
                .line_height(px(15.))
                .text_color(rgb(theme.subtext()))
                .child(text)
        };
        Some(
            div()
                .debug_selector(|| "cleanup-junk-confirm".into())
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
                        .child(tr("Turn on junk process clean up?")),
                )
                .children(lines.into_iter().map(text))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .justify_end()
                        .child(
                            ui::button(theme, "cleanup-junk-cancel", tr("Cancel"), true)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_junk(cx))),
                        )
                        .child(
                            ui::button(theme, "cleanup-junk-turn-on", tr("Turn on"), !self.busy())
                                .on_click(cx.listener(|this, _, _, cx| this.confirm_junk(cx))),
                        ),
                ),
        )
    }
}

fn refused_text(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::Busy => tr("Another clean up runs; try again when it ends."),
        SkipReason::OtherProcess => tr("Another OFA runs a clean up."),
        SkipReason::NoLocalPeer => tr("No window is connected to this computer's Herdr."),
        SkipReason::NotConfirmed => tr("Turn the junk schedule on and confirm it first."),
        SkipReason::RunsAsRoot => tr("Junk process clean up never runs as the administrator."),
        SkipReason::Unsupported => tr("This system cannot stop processes safely."),
        _ => tr("It did not start."),
    }
}

/// Writes one junk change: a turn-off disarms before its key goes, a
/// turn-on writes its key before it arms. An error only when the config
/// was left as it was.
fn write_junk_files(
    files: &Files,
    auto: AutoScopes,
    pending: Pending,
) -> (Outcome, crate::Result<()>) {
    let Pending {
        after,
        before,
        change,
        confirm,
    } = pending;
    let disarm = before.newly_on(after).any();
    let mut written = None;
    if disarm && !confirm.any() {
        match files.update(|state| {
            state.follow_cleanup(auto, after);
            state.clone()
        }) {
            Ok(state) => written = Some(state),
            Err(crate::Error::Housekeeping(crate::housekeeping::Error::OtherVersion)) => {}
            Err(error) => return (Outcome::Failed(Problem::NotDisarmed), Err(error)),
        }
    }
    if let Some(change) = change
        && let Err(error) = files.write_junk_key(change)
    {
        return (Outcome::Failed(Problem::KeyNotSaved), Err(error));
    }
    if !confirm.any() {
        return (Outcome::Saved(written.map(Box::new)), Ok(()));
    }
    let now = chrono::Utc::now();
    let armed = files.update(|state| {
        state.follow_cleanup(auto, after);
        let scopes = [
            (confirm.schedule, JunkScope::Schedule),
            (confirm.docker, JunkScope::Docker),
        ];
        for (_, scope) in scopes.into_iter().filter(|(on, _)| *on) {
            // Settings may confirm every scope; only a phone is refused.
            let _ = state.grant_junk(scope, &Granter::Settings, now);
        }
        state.clone()
    });
    let outcome = match armed {
        Ok(state) => Outcome::Saved(Some(Box::new(state))),
        Err(crate::Error::Housekeeping(crate::housekeeping::Error::OtherVersion)) => {
            Outcome::Failed(Problem::OtherVersion)
        }
        Err(_) => Outcome::Failed(Problem::NotRecorded),
    };
    (outcome, Ok(()))
}
