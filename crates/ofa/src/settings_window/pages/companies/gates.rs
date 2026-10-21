//! The Companies page's quality gates: which gates a run's work must pass,
//! how many fix rounds it gets, and how the e2e and review tools are
//! reached, for the whole company or one repository over it.
use super::{CompaniesPage, Field, picker::Target};
use crate::{
    company::{self, Company, Edit, GateField, Gates, ReviewMode, Severity},
    i18n::{tr, trk},
    settings_window::ui,
};
use gpui::{prelude::*, *};

impl CompaniesPage {
    pub(super) fn render_gates(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let rule = self.gate_scope.as_deref().and_then(|scope| {
            company
                .repos
                .iter()
                .find(|rule| rule.path_or_remote == scope)
        });
        let repo = rule.map(|rule| rule.path_or_remote.clone());
        let gates = company::gates(company, rule);
        let choices = std::iter::once((None, tr("Whole company").to_owned()))
            .chain(company.repos.iter().map(|rule| {
                (
                    Some(rule.path_or_remote.clone()),
                    rule.path_or_remote.clone(),
                )
            }))
            .collect();
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Quality gates"), None))
            .child(
                div()
                    .py(px(4.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr(
                        "When a run's agent finishes, its work must pass these gates. A failed gate sends the agent a fix task and runs again, up to the round limit. The checks are your own command; the other tools are external commands on this machine: npx e2e and ocr.",
                    )),
            )
            .child(
                ui::row(theme, "companies-gates-scope", tr("Applies to"))
                    .description(tr(
                        "A repository's settings override the company's for that repository.",
                    ))
                    .control(self.choice_button(
                        "companies-gates-scope-control".into(),
                        Target::GateScope,
                        repo.clone()
                            .unwrap_or_else(|| tr("Whole company").to_owned()),
                        choices,
                        cx,
                    )),
            )
            .child(self.gate_switch(
                company,
                &repo,
                GateField::Checks,
                gates.checks,
                tr("Repository checks"),
                cx,
            ))
            .child(
                self.gate_text(&repo, GateField::ChecksCommand, tr("Check command"), &gates, cx)
                    .description(tr(
                        "Run by the shell in the run's worktree, for example cargo fmt --check && cargo test. Exit 0 passes; any other code sends its output to the agent as a fix task.",
                    )),
            )
            .child(self.gate_switch(
                company,
                &repo,
                GateField::E2e,
                gates.e2e,
                tr("End-to-end tests"),
                cx,
            ))
            .child(self.gate_switch(
                company,
                &repo,
                GateField::CodeReview,
                gates.code_review,
                tr("Code review"),
                cx,
            ))
            .child(
                self.gate_text(&repo, GateField::MaxRounds, tr("Fix rounds"), &gates, cx)
                    .description(tr("At most this many runs of each gate, from 1 to 10.")),
            )
            .child(self.severity_row(company, &repo, gates.severity, cx))
            .child(
                self.gate_text(&repo, GateField::AppUrl, tr("Application URL"), &gates, cx)
                    .description(tr("The address the end-to-end tests open.")),
            )
            .child(
                self.gate_text(&repo, GateField::StartCommand, tr("Start command"), &gates, cx)
                    .description(tr(
                        "Starts the application in the run's worktree before the tests, and stops it after.",
                    )),
            )
            .child(
                self.gate_text(&repo, GateField::ReadyUrl, tr("Ready URL"), &gates, cx)
                    .description(tr("Answers once the started application is up.")),
            )
            .child(
                self.gate_text(&repo, GateField::E2eEnv, tr("Model provider keys"), &gates, cx)
                    .description(tr(
                        "Names of environment variables passed to e2e, such as OPENROUTER_API_KEY. Only names are saved; the values come from your environment.",
                    )),
            )
            .child(
                self.gate_text(&repo, GateField::PinnedVersion, tr("e2e version"), &gates, cx)
                    .description(tr("The version the setup instructions install.")),
            )
            .child(self.pre_push_switch(company, &repo, company::pre_push(company, rule), cx))
            .child(self.mode_row(company, &repo, gates.review_mode, cx))
            .child(
                self.gate_text(&repo, GateField::ReviewEnv, tr("Review keys"), &gates, cx)
                    .description(tr(
                        "Names of environment variables passed to ocr; the values come from your environment.",
                    )),
            )
    }

    /// The managed pre-push hook, `[guard] pre_push`, for the same scope.
    fn pre_push_switch(
        &self,
        company: &Company,
        repo: &Option<String>,
        on: bool,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let slug = company.slug.clone();
        let repo = repo.clone();
        let id = "companies-guard-pre-push";
        ui::row(&self.theme, id, tr("Pre-push guard"))
            .description(tr(
                "Installs a hook in each agent run's worktree on this machine that refuses pushes to protected branches unless the member's role may push any branch. An agent can skip a hook with --no-verify, so keep GitHub branch protection on.",
            ))
            .control(
                ui::toggle(&self.theme, format!("{id}-toggle"), on, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let edit = Edit::PrePush {
                            repo: repo.clone(),
                            on: Some(!on),
                        };
                        this.submit(&slug, edit, cx);
                    },
                )),
            )
    }

    fn gate_switch(
        &self,
        company: &Company,
        repo: &Option<String>,
        field: GateField,
        on: bool,
        title: &'static str,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let slug = company.slug.clone();
        let repo = repo.clone();
        let id = match field {
            GateField::Checks => "companies-gates-checks",
            GateField::E2e => "companies-gates-e2e",
            _ => "companies-gates-review",
        };
        ui::row(&self.theme, id, title).control(
            ui::toggle(&self.theme, format!("{id}-toggle"), on, true).on_click(cx.listener(
                move |this, _, _, cx| {
                    let edit = Edit::Gate {
                        repo: repo.clone(),
                        field,
                        value: Some((!on).to_string()),
                    };
                    this.submit(&slug, edit, cx);
                },
            )),
        )
    }

    fn gate_text(
        &self,
        repo: &Option<String>,
        field: GateField,
        title: &'static str,
        gates: &Gates,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let setup = &gates.e2e_setup;
        let value = match field {
            GateField::MaxRounds => Some(gates.max_rounds.to_string()),
            GateField::ChecksCommand => gates.checks_command.clone(),
            GateField::AppUrl => setup.app_url.clone(),
            GateField::StartCommand => setup.start_command.clone(),
            GateField::ReadyUrl => setup.ready_url.clone(),
            GateField::E2eEnv => Some(setup.env.join(", ")).filter(|text| !text.is_empty()),
            GateField::PinnedVersion => setup.pinned_version.clone(),
            GateField::ReviewEnv => Some(gates.review_env.join(", ")).filter(|t| !t.is_empty()),
            _ => None,
        };
        let id = format!("companies-gates-{}", key(field));
        ui::row(&self.theme, id.clone(), title).control(self.text_control(
            format!("{id}-edit"),
            Field::Gate(repo.clone(), field),
            value.as_deref(),
            true,
            cx,
        ))
    }

    fn severity_row(
        &self,
        company: &Company,
        repo: &Option<String>,
        severity: Severity,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let options: Vec<(Severity, &'static str)> = Severity::ALL
            .iter()
            .map(|severity| (*severity, tr(severity.label())))
            .collect();
        let (slug, repo) = (company.slug.clone(), repo.clone());
        let view = cx.entity().downgrade();
        ui::row(
            &self.theme,
            "companies-gates-severity",
            tr("Review threshold"),
        )
        .description(tr("Review comments at or above it fail the gate."))
        .control(ui::segmented(
            &self.theme,
            "companies-gates-severity-control",
            &options,
            Some(severity),
            true,
            move |severity, _, cx| {
                let edit = Edit::Gate {
                    repo: repo.clone(),
                    field: GateField::Severity,
                    value: Some(severity.key().to_owned()),
                };
                let _ = view.update(cx, |this, cx| this.submit(&slug, edit, cx));
            },
        ))
    }

    fn mode_row(
        &self,
        company: &Company,
        repo: &Option<String>,
        mode: ReviewMode,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let options: Vec<(ReviewMode, &'static str)> = ReviewMode::ALL
            .iter()
            .map(|mode| (*mode, tr(mode.label())))
            .collect();
        let (slug, repo) = (company.slug.clone(), repo.clone());
        let view = cx.entity().downgrade();
        ui::row(&self.theme, "companies-gates-mode", tr("Review mode"))
            .description(tr(
                "Delegating to a reviewer agent, for a subscription without an API key, is not supported yet.",
            ))
            .control(ui::segmented(
                &self.theme,
                "companies-gates-mode-control",
                &options,
                Some(mode),
                true,
                move |mode, _, cx| {
                    let edit = Edit::Gate {
                        repo: repo.clone(),
                        field: GateField::ReviewMode,
                        value: Some(mode.key().to_owned()),
                    };
                    let _ = view.update(cx, |this, cx| this.submit(&slug, edit, cx));
                },
            ))
    }
}

/// A gate setting's part of its element ids.
fn key(field: GateField) -> &'static str {
    match field {
        GateField::AppUrl => "app-url",
        GateField::Checks => "checks",
        GateField::ChecksCommand => "checks-command",
        GateField::CodeReview => "code-review",
        GateField::E2e => "e2e",
        GateField::E2eEnv => "e2e-env",
        GateField::MaxRounds => "rounds",
        GateField::PinnedVersion => "version",
        GateField::ReadyUrl => "ready-url",
        GateField::ReviewEnv => "review-env",
        GateField::ReviewMode => "mode",
        GateField::Severity => "severity",
        GateField::StartCommand => "start",
    }
}

/// What a gate's text field asks for.
pub(super) fn placeholder(field: GateField) -> &'static str {
    match field {
        GateField::AppUrl | GateField::ReadyUrl => "http://localhost:3000",
        GateField::StartCommand => "npm run dev",
        GateField::ChecksCommand => "cargo fmt --check && cargo test",
        GateField::E2eEnv | GateField::ReviewEnv => "OPENROUTER_API_KEY, OPENAI_API_KEY",
        GateField::PinnedVersion => "0.4.2",
        GateField::MaxRounds => "3",
        _ => "",
    }
}

/// The edit saving `text` into gate setting `field` of the company, or of
/// `repo`, or `None` when the text is not acceptable there. Empty text
/// clears the setting so it falls through.
pub(super) fn edit_for(repo: &Option<String>, field: GateField, text: &str) -> Option<Edit> {
    let text = text.trim();
    let acceptable = text.is_empty()
        || match field {
            GateField::MaxRounds => text
                .parse::<u32>()
                .is_ok_and(|rounds| (1..=company::MAX_ROUNDS).contains(&rounds)),
            GateField::AppUrl | GateField::ReadyUrl => url::Url::parse(text)
                .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host()),
            GateField::E2eEnv | GateField::ReviewEnv => text
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .all(company::valid_env_name),
            GateField::PinnedVersion => company::valid_version(text),
            _ => true,
        };
    acceptable.then(|| Edit::Gate {
        repo: repo.clone(),
        field,
        value: (!text.is_empty()).then(|| text.to_owned()),
    })
}
