//! Removing what the user ticked: the confirmation, the run on a thread of
//! its own under the scan's slot, the workspace worktrees that go through
//! the daemon one at a time, and the result. The window only follows; every
//! check that decides whether something may go is in `cleanup`.
use super::{
    Canceller, CleanupDrawer, Failure, HerdrWindow, Scan, ScanOrigin,
    bars::Eased,
    phone::{Audit, Pending},
    reasons,
    report::RunReport,
    rows,
};
use crate::{
    background_run::{self, Job, Slot},
    cleanup::{
        self, Freed, FreedByGroup, Item, ItemKind, ItemRef, Outcome, PHONE_DELAY_SECS,
        PhoneRefusal, Probed, Reason, Refused, RemovalStage, RemoveProgress, Requested, Selection,
        Skipped, State, Target, WorkspaceJob, auto::AUTO_AFTER_SCAN_SECS,
    },
    housekeeping::{JobResult, Outcome as RunOutcome, Trigger, run::Phase},
    i18n::{tr, trf},
    merged_cleanup::Answer,
    pull_request::Origin,
};
use gpui::{prelude::*, *};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// How often a worktree's turn or answer is looked at.
const TICK: Duration = Duration::from_millis(250);
/// How many ticks one worktree may wait for its turn, and then for its
/// answer: 60 seconds.
const PATIENCE: usize = 240;

/// How a workspace worktree is checked and then asked of the daemon, as
/// functions so a test can stand in for the daemon.
#[derive(Clone, Copy)]
pub(super) struct Wire {
    /// Runs off the UI thread.
    pub(super) probe: fn(WorkspaceJob, &AtomicBool) -> Probed,
    pub(super) send: fn(&mut HerdrWindow, Probed) -> Result<Requested, Box<Refused>>,
}

impl Wire {
    pub(super) const LIVE: Self = Self {
        probe: cleanup::probe_workspace,
        send: HerdrWindow::request_cleanup_removal,
    };
}

/// Who asked for a removal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Requester {
    /// An automatic run, once its countdown ran out; nothing in it runs
    /// as the administrator.
    Auto(Trigger),
    /// The person at the computer, through the drawer's confirmation.
    Desktop,
    /// A paired phone, by its cleaned name, once its countdown ran out.
    Phone(String),
}

impl Requester {
    /// Who a waiting clean up is for, as the drawer and the phone show it.
    pub(super) fn label(&self) -> String {
        match self {
            Self::Auto(_) => tr("Auto clean up").to_owned(),
            Self::Desktop => tr("Clean up").to_owned(),
            Self::Phone(device) => device.clone(),
        }
    }

    /// What started it, which its run's record names; None for a person.
    pub(super) fn trigger(&self) -> Option<Trigger> {
        match self {
            Self::Auto(trigger) => Some(trigger.clone()),
            Self::Desktop | Self::Phone(_) => None,
        }
    }

    /// The seconds its countdown waits: a scheduled run, which nobody
    /// asked for just then, waits `auto_delay_secs`; a phone's run now
    /// waits as any phone request does.
    pub(super) fn delay(&self, auto_delay_secs: u64) -> u64 {
        match self {
            Self::Auto(Trigger::AfterScan) => AUTO_AFTER_SCAN_SECS,
            Self::Auto(Trigger::Schedule) => auto_delay_secs,
            Self::Auto(Trigger::PhoneRunNow { .. } | Trigger::RunNow)
            | Self::Desktop
            | Self::Phone(_) => PHONE_DELAY_SECS,
        }
    }
}

/// Where a removal is.
pub(super) enum Removal {
    /// A clean up a phone confirmed, counting down to its start.
    Pending(Pending),
    /// The removal of everything but workspace worktrees.
    Running {
        progress: Arc<Mutex<Option<RemoveProgress>>>,
        _cancel: Canceller,
    },
    /// Workspace worktrees, sent to the daemon one at a time.
    Worktrees(Stage),
}

pub(super) struct Stage {
    _cancel: Canceller,
    /// What the first part freed per group; confirmed workspaces are added.
    by_group: FreedByGroup,
    /// What the first part did; workspaces are added as they are confirmed.
    freed: Freed,
    /// What the first part removed, by label, for an automatic run's record.
    removed: Vec<String>,
    skipped: Vec<Skipped>,
    /// The workspace the stage is on, and how many it handled.
    current: Option<String>,
    handled: usize,
    total: usize,
    requested: Vec<Requested>,
    /// Running containers the first part stopped.
    stopped: usize,
    /// The daemon's answer to each of `requested`, by position, copied as
    /// soon as it is seen: the window keeps only its latest few answers, and
    /// drops them all when its connection or cleanup resets.
    answers: Vec<Option<Answer>>,
}

/// What the finished removal tells.
pub(super) struct Summary {
    /// Who started it, when a phone did.
    pub(super) audit: Option<Audit>,
    /// What each group freed, for the phone and the command line.
    pub(super) by_group: FreedByGroup,
    pub(super) freed: Freed,
    /// Each group's bar and the disks' space.
    pub(super) report: RunReport,
    /// Worktrees asked of the daemon that it has not yet dropped.
    pub(super) requested: Vec<String>,
    /// Item and why it stayed.
    pub(super) skipped: Vec<(String, String)>,
    /// `skipped`, then `requested` as requested: what the report lists.
    pub(super) stayed: Vec<(String, String)>,
    /// Running containers stopped.
    pub(super) stopped: usize,
    /// Items an SSH device may or may not have removed, with why.
    pub(super) unconfirmed: Vec<(String, String)>,
}

/// Where a requested worktree stands in the daemon's answers.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Standing {
    Gone,
    Pending,
    Refused(String),
}

impl HerdrWindow {
    /// Opens the confirmation for what is ticked.
    pub(super) fn ask_cleanup_removal(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        let Scan::Done(listing) = &drawer.scan else {
            return;
        };
        if drawer.removal.is_none() && listing.any_chosen() {
            drawer.prompts = cleanup::prompts(&listing.chosen());
            drawer.confirming = true;
            drawer.notice = None;
            cx.notify();
        }
    }

    pub(super) fn cancel_cleanup_removal_ask(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = &mut self.cleanup_drawer
            && std::mem::take(&mut drawer.confirming)
        {
            cx.notify();
        }
    }

    /// The user confirmed: remove what is ticked, on this machine's daemon only.
    pub(super) fn confirm_cleanup_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_cleanup_removal_with(&super::SCAN, run_removal, Wire::LIVE, window, cx);
    }

    /// [`Self::confirm_cleanup_removal`] with the removal that runs, so a
    /// test can watch what it is given instead of deleting.
    pub(super) fn confirm_cleanup_removal_with(
        &mut self,
        slot: &'static Slot,
        run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = {
            let Some(drawer) = &mut self.cleanup_drawer else {
                return;
            };
            let Scan::Done(listing) = &drawer.scan else {
                return;
            };
            if !std::mem::take(&mut drawer.confirming) {
                return;
            }
            listing.chosen()
        };
        let Err(refusal) =
            self.start_cleanup_from(items, Requester::Desktop, slot, run, wire, window, cx)
        else {
            return;
        };
        let failure = match refusal {
            PhoneRefusal::NotLocal => Some(Failure::NotLocal),
            // A phone's clean up counts down, a run goes on, or another
            // window runs one.
            PhoneRefusal::Busy => Some(self.busy_failure(window)),
            // `start_cleanup_removal` told why already.
            _ => None,
        };
        if let (Some(failure), Some(drawer)) = (failure, &mut self.cleanup_drawer) {
            drawer.notice = Some(failure.into());
        }
        cx.notify();
    }

    /// Starts removing `items`, which a finished scan in this drawer
    /// offered, behind every guard the desktop and the phone share: no
    /// removal waits or runs (the worktrees' stage included), the scan ran
    /// on this machine's own daemon, which is still connected and on the
    /// same boot to decide workspaces against, whatever the window shows
    /// now. A phone's start is kept for the report.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn start_cleanup_from(
        &mut self,
        items: Vec<Item>,
        requester: Requester,
        slot: &'static Slot,
        run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), PhoneRefusal> {
        let drawer = self.cleanup_drawer.as_ref().ok_or(PhoneRefusal::Changed)?;
        if !matches!(drawer.scan, Scan::Done(_)) {
            return Err(PhoneRefusal::Changed);
        }
        if drawer.removal.is_some() {
            return Err(PhoneRefusal::Busy);
        }
        // The device the scan ran on, still that device, whatever is shown;
        // on an SSH device only the person at the computer removes.
        self.run_snapshot()?;
        // An automatic run keeps out of that device's panes in every window.
        let also_open = match (&requester, self.cleanup_drawer.as_ref()) {
            (Requester::Auto(_), Some(drawer)) => drawer
                .device_label()
                .map(|target| {
                    super::scheduled_device::other_device_folders(
                        window.window_handle().window_id(),
                        target,
                        cx,
                    )
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let device = self.device_run(&requester, also_open)?;
        // A phone's countdown claimed already; the desktop claims now.
        let claim = match self.cleanup_drawer.as_mut().and_then(|d| d.claim.take()) {
            Some(claim) => claim,
            None => self
                .claim_cleanup_run(Phase::Removing, window)
                .ok_or(PhoneRefusal::Busy)?,
        };
        claim.set_phase(Phase::Removing);
        let (items, held_back) = super::pin::hold_back(items, self.worktree_block());
        let (Some(drawer), Ok(snapshot)) = (&self.cleanup_drawer, self.run_snapshot()) else {
            return Err(PhoneRefusal::Changed);
        };
        let (audit, remember_polkit) = match requester {
            Requester::Auto(trigger) => {
                let labels: Vec<String> = items
                    .iter()
                    .map(|item| rows::label(item.target()))
                    .collect();
                tracing::info!(?trigger, items = ?labels, "Auto clean up started");
                (None, false)
            }
            Requester::Desktop => (None, drawer.remember_polkit),
            Requester::Phone(device) => (Some(Audit::new(device, &items)), false),
        };
        // The pin decides the remover, never the device shown now.
        let origin = drawer
            .pin
            .as_ref()
            .map_or(Origin::Local, |pin| pin.origin.clone());
        let cache = &self.menu.pr_cache;
        let selection = Selection::new(items, snapshot, |input| cache.get(input))
            .with_remember_polkit(remember_polkit)
            .with_origin(origin);
        let selection = match device {
            Some(run) => selection.with_remote(run),
            None => selection,
        };
        self.start_cleanup_removal(slot, selection, run, wire, window, cx);
        let Some(drawer) = &mut self.cleanup_drawer else {
            return Err(PhoneRefusal::NotStarted);
        };
        if drawer.removal.is_none() {
            return Err(PhoneRefusal::NotStarted);
        }
        drawer.claim = Some(claim);
        drawer.held_back = held_back;
        if let Some(audit) = &audit {
            tracing::info!(
                device = %audit.device,
                items = ?audit.labels,
                "Clean up from a phone started"
            );
        }
        drawer.phone.audit = audit;
        Ok(())
    }

    /// Starts removing `selection` with `run` under `slot`, which is the
    /// scan's, so a scan and a removal never overlap. Workspace worktrees
    /// it leaves go through `wire`.
    pub(super) fn start_cleanup_removal(
        &mut self,
        slot: &'static Slot,
        selection: Selection,
        run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        drawer.confirming = false;
        match background_run::start(slot, "ofa-cleanup-remove", None, move |job| {
            run(selection, job)
        }) {
            Ok(run) => {
                let progress = run.progress();
                let cancel = Canceller(run.canceller());
                let task =
                    background_run::watch(run, window, cx, move |this, outcome, window, cx| {
                        this.finish_cleanup_run(outcome, wire, window, cx);
                    });
                drawer.replace_task(task);
                drawer.progress_shown.set(Eased::default());
                drawer.run_space = drawer.begin_space();
                drawer.removal = Some(Removal::Running {
                    progress,
                    _cancel: cancel,
                });
            }
            Err(error) => drawer.notice = Some(Failure::removal(error).into()),
        }
        cx.notify();
    }

    fn finish_cleanup_run(
        &mut self,
        outcome: Result<Outcome, background_run::Error>,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                drawer.removal = None;
                // The partial run's space still counts.
                let space = drawer.run_space.finish();
                drawer.notice = Some(Failure::removal(error).into());
                if let Some(space) = space {
                    self.notify_when_read(space, window, cx);
                }
                return self.rescan_after_removal(window, cx);
            }
        };
        let Outcome {
            by_group,
            done,
            free_kib,
            freed,
            skipped,
            workspaces,
        } = outcome;
        drawer.end_device_space(free_kib);
        let stopped = done
            .iter()
            .filter_map(|item| match item.target() {
                Target::Running { unit, .. } => Some(unit.unit.containers.len()),
                _ => None,
            })
            .sum();
        // The removal's own flag goes on to the worktrees, so a Stop after
        // its last check, before this callback, still stops them.
        let cancel = match drawer.removal.take() {
            Some(Removal::Running {
                _cancel: cancel, ..
            }) => cancel,
            _ => Canceller(Arc::new(AtomicBool::new(false))),
        };
        let flag = cancel.0.clone();
        let removed = done.iter().map(|item| rows::label(item.target())).collect();
        // Worktrees held back at the start are told with the rest.
        let mut skipped = skipped;
        skipped.splice(0..0, std::mem::take(&mut drawer.held_back));
        // The worktrees' bar starts over from empty, never back from where
        // the items' bar ended.
        drawer.progress_shown.set(Eased::default());
        drawer.removal = Some(Removal::Worktrees(Stage {
            _cancel: cancel,
            by_group,
            freed,
            removed,
            skipped,
            current: None,
            handled: 0,
            total: workspaces.len(),
            requested: Vec::new(),
            stopped,
            answers: Vec::new(),
        }));
        if let Some(claim) = &drawer.claim {
            claim.set_phase(Phase::Worktrees);
        }
        let task = self.follow_worktrees(workspaces, flag, wire, window, cx);
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.replace_task(task);
        }
        cx.notify();
    }

    /// Sends each of `jobs` once the daemon is free, then waits for the
    /// daemon to drop them, each wait bounded.
    fn follow_worktrees(
        &mut self,
        jobs: Vec<WorkspaceJob>,
        cancelled: Arc<AtomicBool>,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let executor = cx.background_executor().clone();
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                for job in jobs {
                    let label = rows::label(job.item().target());
                    if this
                        .update(cx, |this, cx| this.stage_on(Some(label), cx))
                        .is_err()
                    {
                        return;
                    }
                    let mut job = job;
                    let mut waited = 0;
                    let skipped = loop {
                        if cancelled.load(Ordering::Acquire) {
                            break Some(Skipped {
                                item: job.item().clone(),
                                reason: Reason::Cancelled,
                            });
                        }
                        let Ok(waiting) = this.update(cx, |this, _| {
                            this.keep_cleanup_answers();
                            this.cleanup_removal_waiting()
                        }) else {
                            return;
                        };
                        if !waiting {
                            let (flag, item) = (cancelled.clone(), job);
                            let probe = wire.probe;
                            let probed = executor.spawn(async move { probe(item, &flag) }).await;
                            let Ok(sent) =
                                this.update(cx, |this, _| this.send_worktree(probed, wire.send))
                            else {
                                return;
                            };
                            match sent {
                                Ok(requested) => {
                                    if this
                                        .update(cx, |this, cx| this.stage_requested(requested, cx))
                                        .is_err()
                                    {
                                        return;
                                    }
                                    break None;
                                }
                                Err(refused) => {
                                    let Refused { job: back, reason } = *refused;
                                    job = back;
                                    if !matches!(reason, Reason::Busy) || waited >= PATIENCE {
                                        break Some(Skipped {
                                            item: job.item().clone(),
                                            reason,
                                        });
                                    }
                                }
                            }
                        } else if waited >= PATIENCE {
                            break Some(Skipped {
                                item: job.item().clone(),
                                reason: Reason::Busy,
                            });
                        }
                        waited += 1;
                        executor.timer(TICK).await;
                    };
                    if let Some(skipped) = skipped
                        && this
                            .update(cx, |this, cx| this.stage_skipped(skipped, cx))
                            .is_err()
                    {
                        return;
                    }
                }
                let mut waited = 0;
                loop {
                    let Ok(settled) = this.update(cx, |this, _| {
                        this.keep_cleanup_answers();
                        this.worktrees_settled()
                    }) else {
                        return;
                    };
                    if settled || waited >= PATIENCE || cancelled.load(Ordering::Acquire) {
                        break;
                    }
                    waited += 1;
                    executor.timer(TICK).await;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    this.finish_cleanup_removal(window, cx);
                });
            },
        )
    }

    fn stage_mut(&mut self) -> Option<&mut Stage> {
        match &mut self.cleanup_drawer.as_mut()?.removal {
            Some(Removal::Worktrees(stage)) => Some(stage),
            _ => None,
        }
    }

    fn stage_on(&mut self, current: Option<String>, cx: &mut Context<Self>) {
        if let Some(stage) = self.stage_mut() {
            stage.current = current;
            cx.notify();
        }
    }

    fn stage_requested(&mut self, requested: Requested, cx: &mut Context<Self>) {
        if let Some(stage) = self.stage_mut() {
            stage.handled += 1;
            stage.requested.push(requested);
            stage.answers.push(None);
            cx.notify();
        }
    }

    fn stage_skipped(&mut self, skipped: Skipped, cx: &mut Context<Self>) {
        if let Some(stage) = self.stage_mut() {
            stage.handled += 1;
            stage.skipped.push(skipped);
            cx.notify();
        }
    }

    /// Copies the window's answers to the worktrees sent before newer
    /// answers or a reset drop them. Called as each answer comes and on
    /// every look at the stage.
    pub(crate) fn keep_cleanup_answers(&mut self) {
        let Some(Removal::Worktrees(stage)) = self
            .cleanup_drawer
            .as_ref()
            .and_then(|drawer| drawer.removal.as_ref())
        else {
            return;
        };
        let found: Vec<(usize, Answer)> = stage
            .sent()
            .enumerate()
            .filter(|(_, (_, kept))| kept.is_none())
            .filter_map(|(index, (requested, _))| {
                Some((index, self.cleanup_removal_answer(requested)?.clone()))
            })
            .collect();
        if let Some(stage) = self.stage_mut() {
            for (index, answer) in found {
                if let Some(kept) = stage.answers.get_mut(index) {
                    *kept = Some(answer);
                }
            }
        }
    }

    /// Sends a probed worktree's removal while the window shows the run's
    /// device, connected and on the scan's boot. Checked in the same update
    /// as the send, so a switch during the probe never sends it to the
    /// device shown now, whose pull request lookups did not decide it.
    pub(super) fn send_worktree(
        &mut self,
        probed: Probed,
        send: fn(&mut HerdrWindow, Probed) -> Result<Requested, Box<Refused>>,
    ) -> Result<Requested, Box<Refused>> {
        if let Some(block) = self.worktree_block() {
            return Err(Box::new(Refused {
                job: probed.job,
                reason: block.reason(),
            }));
        }
        send(self, probed)
    }

    /// Where `requested` stands: the daemon's refusal, the daemon's "removed"
    /// with the workspace gone from the snapshot, or neither yet. Queued is
    /// not removed. `kept` is its answer as the stage copied it.
    pub(super) fn standing(&self, requested: &Requested, kept: Option<&Answer>) -> Standing {
        let answer = kept.or_else(|| self.cleanup_removal_answer(requested));
        if let Some(Answer::Refused { message, .. }) = answer {
            return Standing::Refused(message.clone());
        }
        // A workspace that is merely missing may have been closed in Herdr,
        // leaving its worktree on disk: only the daemon's answer says it went.
        let removed = matches!(answer, Some(Answer::Removed));
        let gone = self
            .worktree_snapshot()
            .and_then(|snapshot| cleanup::confirmed(requested, snapshot));
        if removed && gone == Some(true) {
            Standing::Gone
        } else {
            Standing::Pending
        }
    }

    /// Every worktree sent has an outcome.
    fn worktrees_settled(&self) -> bool {
        let Some(Removal::Worktrees(stage)) = self
            .cleanup_drawer
            .as_ref()
            .and_then(|drawer| drawer.removal.as_ref())
        else {
            return true;
        };
        stage
            .sent()
            .all(|(requested, kept)| self.standing(requested, kept) != Standing::Pending)
    }

    /// The worktrees' turn is over: tell the result and scan again.
    fn finish_cleanup_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_cleanup_answers();
        let Some(Removal::Worktrees(mut stage)) = self
            .cleanup_drawer
            .as_mut()
            .and_then(|drawer| drawer.removal.take())
        else {
            return;
        };
        let mut freed = stage.freed;
        // What an SSH device may have removed is neither removed nor left.
        let (mut skipped, unconfirmed) = super::remote::split_unconfirmed(&stage.skipped);
        let mut requested = Vec::new();
        let mut by_group = std::mem::take(&mut stage.by_group);
        let mut removed = std::mem::take(&mut stage.removed);
        for (sent, kept) in stage.sent() {
            let label = rows::label(sent.item.target());
            match self.standing(sent, kept) {
                Standing::Gone => {
                    removed.push(label);
                    if let Target::Workspace(tree) = sent.item.target() {
                        // The scan's size: the daemon tells nothing of it.
                        let gone = Freed::of(ItemKind::Workspace, tree.size.map(Into::into));
                        freed.add(gone);
                        by_group.add(sent.item.target(), gone);
                    }
                }
                Standing::Refused(message) => skipped.push((label, reasons::refused(&message))),
                Standing::Pending => requested.push(label),
            }
        }
        let mut space = None;
        if let Some(drawer) = &mut self.cleanup_drawer {
            // An automatic run's record; a person's claim records nothing.
            if let Some(claim) = &mut drawer.claim {
                let outcome = if stage._cancel.0.load(Ordering::Acquire) {
                    RunOutcome::Cancelled
                } else {
                    RunOutcome::Done
                };
                let result = JobResult::Files {
                    freed: freed.bytes,
                    left: skipped.len() + requested.len(),
                    removed: removed.len(),
                };
                claim.settle(outcome, result, removed);
            }
            // The worktrees are gone or given up on: read the space on a worker.
            space = drawer.run_space.finish();
            let mut summary = Summary::new(freed, RunReport::new(&by_group), skipped, requested);
            summary.audit = drawer.phone.audit.take();
            summary.by_group = by_group;
            summary.stopped = stage.stopped;
            summary.unconfirmed = unconfirmed;
            drawer.summary = Some(summary);
        }
        // An SSH device's space came with its run: no read to wait for.
        self.settle_cleanup_space();
        if let Some(space) = space {
            self.notify_when_read(space, window, cx);
        }
        self.rescan_after_removal(window, cx);
    }

    /// A removal settled: scan from scratch, since the old report is never
    /// patched, with the run's claim. A hidden drawer scans nothing until
    /// it shows again, and lets the claim go.
    fn rescan_after_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drawer) = self.cleanup_drawer.as_mut().filter(|d| !d.visible) {
            drawer.stale = true;
            // The list is from before the removal: no phone may remove from it.
            drawer.scan_id = None;
            drawer.claim = None;
            self.tell_hidden_removal(window, cx);
            return cx.notify();
        }
        self.scan_cleanup(ScanOrigin::Rescan, window, cx);
    }
}

/// Whether `step` is a system item's command running.
pub(super) fn root_command(step: Option<&RemoveProgress>) -> bool {
    step.is_some_and(|step| {
        step.command.is_some() && matches!(step.item.target(), Target::System(_))
    })
}

/// The removal itself, on its thread.
pub(super) fn run_removal(selection: Selection, job: &Job<'_, Option<RemoveProgress>>) -> Outcome {
    cleanup::remove(selection, job.cancel_flag(), |message| {
        RemoveProgress::follow(
            &mut job
                .progress()
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            message,
        );
    })
}

/// The line over the bar while the removal runs.
pub(super) fn removing(step: Option<&RemoveProgress>) -> (String, f32) {
    let Some(step) = step else {
        return (tr("Removing...").to_owned(), 0.);
    };
    let (current, total) = ((step.done + 1).min(step.total.max(1)), step.total.max(1));
    let label = trf(
        "Removing {} ({}/{})",
        &[&rows::label(step.item.target()), &current, &total],
    );
    (label, fraction(step.done, step.total))
}

fn fraction(done: usize, total: usize) -> f32 {
    done as f32 / total.max(1) as f32
}

impl Stage {
    /// How many worktrees it handled, of how many.
    pub(super) fn counts(&self) -> (usize, usize) {
        (self.handled, self.total)
    }

    /// Stop: the worktrees not yet sent are skipped.
    pub(super) fn cancel(&self) {
        self._cancel.cancel();
    }

    /// The line over the bar while worktrees are sent and awaited.
    pub(super) fn line(&self) -> (String, f32) {
        let total = self.total.max(1);
        let shown = (self.handled + 1).min(total);
        let label = match (&self.current, self.handled < self.total) {
            (Some(name), true) => trf("Asking Herdr to remove {} ({}/{})", &[name, &shown, &total]),
            _ => tr("Waiting for Herdr to remove the worktrees").to_owned(),
        };
        (label, fraction(self.handled, self.total))
    }

    /// Each worktree sent, with its answer once the stage copied it.
    pub(super) fn sent(&self) -> impl Iterator<Item = (&Requested, Option<&Answer>)> {
        self.requested
            .iter()
            .zip(self.answers.iter().map(Option::as_ref))
    }

    /// Where the worktrees' turn is, for the command line.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(super) fn state(&self) -> State {
        State::Removing {
            command: None,
            current: self.current.as_ref().map(|name| ItemRef {
                kind: ItemKind::Workspace,
                name: cleanup::clip(name),
            }),
            done: self.handled,
            stage: RemovalStage::Worktrees,
            total: self.total,
        }
    }
}

#[cfg(test)]
impl Stage {
    /// The flag Stop raises.
    pub(super) fn flag(&self) -> Arc<AtomicBool> {
        self._cancel.0.clone()
    }

    /// A worktrees' stage that has sent nothing yet.
    pub(super) fn waiting() -> Self {
        Self {
            _cancel: Canceller(Arc::default()),
            by_group: FreedByGroup::default(),
            freed: Freed::default(),
            removed: Vec::new(),
            skipped: Vec::new(),
            current: None,
            handled: 0,
            total: 1,
            requested: Vec::new(),
            stopped: 0,
            answers: Vec::new(),
        }
    }
}

impl CleanupDrawer {
    /// Whether a command runs as the administrator right now. It is never
    /// stopped, so Stop is refused until it ends.
    pub(super) fn root_running(&self) -> bool {
        let Some(Removal::Running { progress, .. }) = &self.removal else {
            return false;
        };
        root_command(
            progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref(),
        )
    }

    /// Asks the removal to stop, unless a command runs as the administrator,
    /// and says whether it was asked. The check and the request are
    /// one step under the progress lock, where the removal names a command
    /// before it checks the flag: either the command is seen here, or the
    /// flag is seen there and the command never starts.
    pub(super) fn let_go(&self) -> bool {
        let Some(Removal::Running { progress, _cancel }) = &self.removal else {
            return true;
        };
        let step = progress.lock().unwrap_or_else(PoisonError::into_inner);
        if root_command(step.as_ref()) {
            return false;
        }
        _cancel.0.store(true, Ordering::Release);
        true
    }

    /// Follows what runs now. The task being replaced may be the one
    /// calling, so it is let go to finish, not cancelled mid-poll.
    fn replace_task(&mut self, task: Task<()>) {
        if let Some(old) = self._task.replace(task) {
            old.detach();
        }
    }
}
