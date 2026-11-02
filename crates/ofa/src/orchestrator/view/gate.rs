//! Where the view meets the policy: every action it hands the worker first
//! gets a grant for the user, and the Agent tab's review bar moves the open
//! run through review, recording each verdict in the ledger.

use super::OrchestratorView;
use crate::{
    i18n::{tr, trk},
    ledger::{self, NewEntry, ReviewState, Subject, TimelineKind, transition},
    orchestrator::{Action, Error, Notice},
    policy::{self, Actor, Intent, Verdict},
};
use gpui::{prelude::*, *};
use std::sync::Arc;

/// The review bar's buttons: each verdict, its label, and its element id.
const BUTTONS: [(Verdict, &str, &str); 3] = [
    (Verdict::Ready, trk("Mark ready for review"), "review-ready"),
    (Verdict::Approve, trk("Approve"), "review-approve"),
    (Verdict::Changes, trk("Request changes"), "review-changes"),
];

impl OrchestratorView {
    /// What the policy knows of the open repository: the active company,
    /// the checkout and remote, the company's spend, and the run a denial
    /// is recorded for.
    pub(super) fn policy_context(&self, subject: Option<Subject>, cx: &App) -> policy::Context {
        let company = crate::company::active(cx);
        let repo = self.snapshot.repo.as_ref();
        let run_spend = match &subject {
            Some(Subject::Run { repo, run }) => crate::company::run_spend(*repo, run, cx),
            _ => None,
        };
        policy::Context {
            home: crate::config::home().ok(),
            repo_path: repo.map(|info| info.main_root.clone().into()),
            repo_remote: repo
                .and_then(|info| info.remote.as_ref())
                .map(|remote| remote.url.clone()),
            run_spend,
            spend: crate::company::spend(&company, cx),
            company,
            subject,
            ..policy::Context::default()
        }
    }

    /// The run `run` of the open repository, as the ledger keys it.
    pub(super) fn run_subject(&self, run: &str) -> Option<Subject> {
        let repo = self.snapshot.repo.as_ref()?.repository.id();
        Some(Subject::Run {
            repo,
            run: run.to_owned(),
        })
    }

    /// Asks the policy for `action` on the user's behalf, then hands it to
    /// the worker, or says why it could not go.
    pub(super) fn act(&mut self, action: Action, cx: &App) {
        if let Err(error) = self.act_as(action, &Actor::User, cx) {
            self.notice = Some(Notice {
                outcome: Err(Arc::new(error)),
            });
        }
    }

    /// Asks the policy for `action` by `actor`, then hands it to the
    /// worker; why it could not go otherwise.
    pub(super) fn act_as(&mut self, action: Action, actor: &Actor, cx: &App) -> Result<(), Error> {
        // A dispatch has no run yet; a denial joins its item's timeline.
        let subject = match (&action, action.run()) {
            (_, Some(run)) => self.run_subject(run),
            (Action::Dispatch(request), None) => self.run_subject(&request.item_key),
            _ => None,
        };
        let context = self.policy_context(subject, cx);
        let grant = policy::check(&context, actor, action.intent())?;
        let taken = self
            .service
            .as_ref()
            .is_some_and(|service| service.act(grant, action));
        if taken { Ok(()) } else { Err(Error::Busy) }
    }

    /// Records the user's `verdict` on `run` once the policy allows it; the
    /// ledger moves the run's review state as the entry says.
    fn give_verdict(&mut self, run: String, verdict: Verdict, cx: &mut Context<Self>) {
        let Some(ledger) = ledger::global() else {
            return;
        };
        let Some(subject) = self.run_subject(&run) else {
            return;
        };
        let mut context = self.policy_context(Some(subject.clone()), cx);
        context.review = self.timeline.review;
        match policy::check(&context, &Actor::User, Intent::Review(verdict)) {
            Ok(grant) => {
                let payload = serde_json::json!({ "verdict": verdict.stored() });
                let entry =
                    NewEntry::now(TimelineKind::ReviewVerdict, &grant.actor().name(), payload);
                ledger.record(subject, entry);
                // Shown at once; the next read confirms what was stored.
                if let Some(state) = self.timeline.review {
                    self.timeline.review = transition(state, verdict.event()).ok();
                }
                self.timeline.stale();
            }
            Err(denied) => {
                self.notice = Some(Notice {
                    outcome: Err(Arc::new(Error::Policy(denied))),
                });
            }
        }
        cx.notify();
    }

    /// The open run's review state and the verdicts it can take now, or
    /// nothing until the ledger has answered for this run.
    pub(super) fn render_review_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let look = &self.look;
        let theme = &look.theme;
        let run = self.timeline.current_run()?.to_owned();
        let state = self.timeline.review?;
        let mut bar = div()
            .id("review-bar")
            .debug_selector(|| "review-bar".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(look.label(tr("REVIEW")))
            .child(
                div()
                    .debug_selector(|| "review-state".into())
                    .px_2()
                    .rounded(px(crate::config::corners::small()))
                    .bg(rgb(theme.active))
                    .text_size(look.small())
                    .text_color(rgb(theme.foreground))
                    .child(tr(state_label(state))),
            );
        for (verdict, label, id) in BUTTONS {
            if transition(state, verdict.event()).is_err() {
                continue;
            }
            let run = run.clone();
            bar = bar.child(
                look.button(id, tr(label), verdict == Verdict::Approve)
                    .debug_selector(move || id.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.give_verdict(run.clone(), verdict, cx);
                    })),
            );
        }
        Some(div().child(bar))
    }
}

fn state_label(state: ReviewState) -> &'static str {
    match state {
        ReviewState::Running => trk("Running"),
        ReviewState::NeedsReview => trk("Needs review"),
        ReviewState::ChangesRequested => trk("Changes requested"),
        ReviewState::Approved => trk("Approved"),
        ReviewState::Merged => trk("Merged"),
    }
}
