//! The Agent tab's timeline: what OFA's ledger recorded for the open
//! item's newest run. Rendering only names the run it wants; the host's tick
//! reads the ledger on the background executor and the answer lands here.

use super::{OrchestratorView, look::age};
use crate::{
    assist,
    i18n::{tr, trf},
    ledger::{
        self, CostFilter, CostTotals, Entry, NewEntry, Query, ReviewState, Subject, TimelineKind,
        actor,
    },
};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// Entries the tab shows, newest first.
const SHOWN: usize = 50;
/// How often an open timeline is read again, for entries other threads add.
const REFRESH: Duration = Duration::from_secs(3);

/// The helper's summary of a run, while asked for or once answered.
#[derive(Clone, Debug)]
pub(super) enum Summary {
    Busy,
    Done(String),
    Failed(String),
}

#[derive(Default)]
pub(super) struct Timeline {
    /// The helper's summary, and the run it is of.
    pub(super) summary: Option<Summary>,
    pub(super) summary_run: Option<String>,
    /// The run the open Agent tab shows, set while rendering.
    pub(super) wanted: Option<String>,
    /// The run `entries` are of.
    pub(super) loaded: Option<String>,
    entries: Vec<Entry>,
    /// What the run's agents spent, as the cost scanner last recorded it.
    cost: Option<CostTotals>,
    /// The SSH host the run's agent works on, whose transcripts its cost
    /// was read from; `None` for this machine.
    host: Option<String>,
    /// The run's review state, for the review bar; `None` while unknown.
    pub(super) review: Option<ReviewState>,
    error: Option<String>,
    reading: Option<Task<()>>,
    read_at: Option<Instant>,
}

impl Timeline {
    /// Reads the run again at the next tick, after this view recorded in it.
    pub(super) fn stale(&mut self) {
        self.read_at = None;
    }

    /// The loaded entries, oldest first, while they are the wanted run's.
    pub(super) fn entries(&self) -> &[Entry] {
        match self.current_run() {
            Some(_) => &self.entries,
            None => &[],
        }
    }

    /// The run whose entries are loaded, while it is still the one wanted.
    pub(super) fn current_run(&self) -> Option<&str> {
        self.loaded
            .as_deref()
            .filter(|run| self.wanted.as_deref() == Some(*run))
    }
}

impl OrchestratorView {
    /// Reads the wanted run's timeline when it changed or went stale; called
    /// from the host's tick, never while rendering.
    pub(super) fn refresh_timeline(&mut self, cx: &mut Context<Self>) {
        let Some(ledger) = ledger::global() else {
            return;
        };
        let Some(repo) = self.snapshot.repo.as_ref().map(|info| info.repository.id()) else {
            return;
        };
        let timeline = &mut self.timeline;
        let Some(run) = timeline.wanted.clone() else {
            return;
        };
        let fresh = timeline.loaded.as_ref() == Some(&run)
            && timeline
                .read_at
                .is_some_and(|at| at.elapsed() < crate::power::scale(REFRESH));
        if timeline.reading.is_some() || fresh {
            return;
        }
        let query = Query {
            repo: Some(repo),
            run: run.clone(),
            after: None,
            limit: SHOWN,
        };
        let reading = ledger.timeline(query, cx);
        let costing = ledger.cost(
            CostFilter {
                host: None,
                repo: Some(repo),
                run: Some(run.clone()),
                since: None,
            },
            cx,
        );
        let meta = ledger.meta(repo, run.clone(), cx);
        timeline.read_at = Some(Instant::now());
        timeline.reading = Some(cx.spawn(async move |this, cx| {
            let result = reading.await;
            let cost = costing.await;
            let meta = meta.await;
            this.update(cx, |this, cx| {
                let timeline = &mut this.timeline;
                timeline.reading = None;
                // A cost that cannot be read leaves the chip out; the
                // timeline's own error says what is wrong with the ledger.
                timeline.cost = cost.ok().filter(|cost| cost.samples > 0);
                let meta = meta.ok().flatten();
                timeline.host = meta.as_ref().and_then(|meta| meta.meta.host.clone());
                timeline.review = meta.map(|meta| meta.review);
                match result {
                    Ok(entries) => {
                        timeline.entries = entries;
                        timeline.error = None;
                    }
                    Err(error) => timeline.error = Some(error.to_string()),
                }
                timeline.loaded = Some(run);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Records a merge this view made in the timeline of the run working on
    /// the pull request's branch.
    pub(super) fn record_merge(&self, merged: &crate::pr_actions::Target) {
        let (Some(ledger), Some(info)) = (ledger::global(), self.snapshot.repo.as_ref()) else {
            return;
        };
        let Some(branch) = self
            .snapshot
            .items
            .iter()
            .filter_map(|item| item.pull_request.as_ref())
            .find(|pr| pr.number == merged.number)
            .map(|pr| pr.head_ref.clone())
        else {
            return;
        };
        let payload = serde_json::json!({ "number": merged.number, "url": merged.url });
        ledger.record(
            Subject::Branch {
                repo: info.repository.id(),
                branch,
            },
            NewEntry::now(TimelineKind::Merged, actor::USER, payload),
        );
    }

    /// The timeline with its summary: the helper's six-line account of the
    /// loaded run, asked for by the button under the entries.
    pub(super) fn render_timeline(&self, cx: &mut Context<Self>) -> Div {
        let mut column = self.timeline_entries();
        let timeline = &self.timeline;
        let current = timeline.current_run().is_some();
        if !current || timeline.entries.is_empty() {
            return column;
        }
        let look = &self.look;
        let shown = summary_of_current_run(timeline);
        let busy = matches!(shown, Some(Summary::Busy));
        let button = look
            .button(
                "orchestrator-timeline-summarize",
                tr("Summarize run"),
                false,
            )
            .debug_selector(|| "orchestrator-timeline-summarize".into());
        column = column.child(if busy {
            button.opacity(0.5)
        } else {
            button.on_click(cx.listener(|this, _, _, cx| this.summarize_run(cx)))
        });
        if let Some(summary) = shown {
            column = column.child(match summary {
                Summary::Busy => look.muted(tr("Summarizing\u{2026}")),
                Summary::Done(text) => div()
                    .text_size(look.small())
                    .text_color(rgb(look.theme.subtext()))
                    .child(text.clone()),
                Summary::Failed(error) => div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(super::look::RED)))
                    .child(error.clone()),
            });
        }
        column
    }

    /// Asks the active company's helper to summarize the loaded run's
    /// entries. The helper runs only when the company file turned it on, so
    /// the run's text leaves the machine only as that file allows.
    pub(super) fn summarize_run(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.timeline.current_run().map(str::to_owned) else {
            return;
        };
        let text = self
            .timeline
            .entries()
            .iter()
            .map(|entry| {
                format!(
                    "{}: {}",
                    label(entry.kind),
                    entry.summary().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let company = crate::company::active(cx);
        self.timeline.summary = Some(Summary::Busy);
        self.timeline.summary_run = Some(run.clone());
        let task = cx
            .background_executor()
            .spawn(async move { assist::ask(&company, assist::Task::Summarize, &text) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Only the run still shown may take the answer.
                if this.timeline.summary_run.as_deref() == Some(run.as_str()) {
                    this.timeline.summary = Some(match result {
                        Ok(answer) => Summary::Done(answer.text),
                        Err(error) => Summary::Failed(error.to_string()),
                    });
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn timeline_entries(&self) -> Div {
        let look = &self.look;
        let theme = &look.theme;
        let timeline = &self.timeline;
        let dropped = ledger::global().map_or(0, ledger::LedgerHandle::dropped);
        let current = timeline.loaded.is_some() && timeline.loaded == timeline.wanted;
        let mut column = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(look.label(tr("TIMELINE")))
                    .children(timeline.cost.filter(|_| current).map(|cost| {
                        div()
                            .id("run-cost")
                            .debug_selector(|| "run-cost".into())
                            .flex_none()
                            .px_2()
                            .rounded_md()
                            .bg(rgb(theme.active))
                            .text_size(look.small())
                            .text_color(rgb(theme.foreground))
                            .child(match &timeline.host {
                                None => trf(
                                    "{} est. · {} tokens",
                                    &[
                                        &crate::cost::usd(cost.cost_micro_usd),
                                        &crate::cost::tokens(cost.tokens.total()),
                                    ],
                                ),
                                Some(host) => trf(
                                    "{} est. · {} tokens · remote {}",
                                    &[
                                        &crate::cost::usd(cost.cost_micro_usd),
                                        &crate::cost::tokens(cost.tokens.total()),
                                        host,
                                    ],
                                ),
                            })
                    })),
            )
            .when(dropped > 0, |el| {
                el.child(look.muted(trf(
                    "{} timeline entries could not be recorded.",
                    &[&dropped],
                )))
            });
        if let Some(error) = timeline.error.as_ref().filter(|_| current) {
            return column.child(look.muted(trf("Cannot read the timeline: {}", &[error])));
        }
        if !current || timeline.entries.is_empty() {
            let text = if ledger::global().is_none() {
                tr("The timeline is not kept in this window.")
            } else if current {
                tr("Nothing recorded for this run yet.")
            } else {
                tr("Loading\u{2026}")
            };
            return column.child(look.muted(text));
        }
        let now = chrono::Utc::now();
        for entry in timeline.entries.iter().rev() {
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(look.small())
                    .child(
                        div()
                            .flex_none()
                            .w(px(140.))
                            .truncate()
                            .text_color(rgb(theme.foreground))
                            .child(label(entry.kind)),
                    )
                    .child(
                        look.mono(entry.summary().unwrap_or_default())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(theme.subtext())),
                    )
                    .child(look.muted(entry.actor.clone()).flex_none())
                    .child(look.muted(ago(entry.at, now)).flex_none()),
            );
        }
        column
    }
}

/// The summary, only while it is of the run the timeline shows: an answer
/// for an earlier run is never shown under this one.
pub(super) fn summary_of_current_run(timeline: &Timeline) -> Option<&Summary> {
    let current = timeline.current_run()?;
    (timeline.summary_run.as_deref() == Some(current))
        .then_some(timeline.summary.as_ref())
        .flatten()
}

fn label(kind: TimelineKind) -> &'static str {
    match kind {
        TimelineKind::Dispatched => tr("Dispatched"),
        TimelineKind::Prompted => tr("Prompted"),
        TimelineKind::Checkpoint => tr("Checkpoint taken"),
        TimelineKind::ReviewNote => tr("Review notes sent"),
        TimelineKind::ReviewVerdict => tr("Review verdict"),
        TimelineKind::Merged => tr("Merged"),
        TimelineKind::Denied => tr("Denied"),
        TimelineKind::BudgetWarn => tr("Budget warning"),
        TimelineKind::BudgetPause => tr("Paused for budget"),
        TimelineKind::AutopilotOn => tr("Autopilot on"),
        TimelineKind::AutopilotOff => tr("Autopilot off"),
        TimelineKind::Stopped => tr("Stopped"),
        TimelineKind::GateStarted => tr("Gate started"),
        TimelineKind::GatePassed => tr("Gate passed"),
        TimelineKind::GateFailed => tr("Gate failed"),
        TimelineKind::GateError => tr("Gate error"),
        TimelineKind::FixTaskCreated => tr("Fix task sent"),
        TimelineKind::AutopilotPlan => tr("Autopilot planned"),
        TimelineKind::AutopilotDecision => tr("Autopilot proposal decided"),
    }
}

/// "now", "5m ago": how long ago `at` was.
fn ago(at: chrono::DateTime<chrono::Utc>, now: chrono::DateTime<chrono::Utc>) -> String {
    match age(Some(at), now).as_str() {
        "now" => tr("now").into(),
        age => trf("{} ago", &[&age]),
    }
}
