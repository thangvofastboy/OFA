//! The "routine is due" card over the main window's terminal area, and
//! opening a routine: the orchestrator of the repository it names, with
//! the dispatch dialog filled in once the view is there. The user still
//! confirms the dialog; nothing here dispatches.
use super::{Error, Prefill, Result, Scheduler, Staged, prefill::workspace_for};
use crate::{HerdrWindow, config::corners, i18n::tr, i18n::trf, window::Flash};
use chrono::Local;
use gpui::{prelude::*, *};
use std::sync::Arc;

/// The most lines of a digest the card shows.
const MAX_REPORT_LINES: usize = 12;

impl HerdrWindow {
    /// The oldest routine waiting for the user, as a notice card.
    pub(crate) fn routine_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pending = Scheduler::pending(cx);
        let due = pending.first()?.clone();
        let more = pending.len() - 1;
        let company = crate::company::all(cx)
            .into_iter()
            .find(|company| company.slug == due.company)
            .map_or_else(
                || due.company.clone(),
                |company| company.display_name().to_owned(),
            );
        let time = due.at.with_timezone(&Local).format("%H:%M").to_string();
        let mut lines = match &due.report {
            Some(report) => std::iter::once(trf("Digest {} at {}", &[&due.routine, &time]))
                .chain(report.lines().take(MAX_REPORT_LINES).map(str::to_owned))
                .collect(),
            None => vec![
                trf("Routine {} is due", &[&due.routine]),
                if due.catch_up {
                    trf("Missed at {} while OFA was closed", &[&time])
                } else {
                    trf("Scheduled for {}", &[&time])
                },
            ],
        };
        if more > 0 {
            lines.push(trf("{} more routines are waiting", &[&more]));
        }
        let lines: Arc<[String]> = lines.into();
        let theme = &self.theme;
        let fill = theme.primary();
        let (open_company, open_routine) = (due.company.clone(), due.routine.clone());
        let button = div()
            .id("routine-due-open")
            .debug_selector(|| "routine-due-open".into())
            .px(px(10.))
            .py(px(4.))
            .rounded(px(corners::control()))
            .bg(rgb(fill))
            .text_color(rgb(theme.text_on(fill)))
            .cursor_pointer()
            .child(tr("Open dispatch"))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                Scheduler::dismiss(&open_company, &open_routine, cx);
                if let Err(error) =
                    this.open_routine(Some(&open_company), &open_routine, None, window, cx)
                {
                    this.show_flash(Flash::warning(error.to_string()), cx);
                }
                cx.notify();
            }));
        let footer = due
            .report
            .is_none()
            .then(|| div().pl(px(14.)).flex().child(button).into_any_element());
        let (company_slug, routine) = (due.company, due.routine);
        Some(
            self.render_diagnostic_card(
                "routine-due",
                company,
                &lines,
                footer,
                move |_, cx| {
                    Scheduler::dismiss(&company_slug, &routine, cx);
                    cx.notify();
                },
                cx,
            )
            .into_any_element(),
        )
    }

    /// Opens the orchestrator of the repository `name` (a routine of the
    /// company `company`, else of the active one) works in, and has its
    /// dispatch dialog start from the routine. Without a repository it
    /// opens in `workspace`, else the focused workspace. Returns the
    /// routine's company's slug.
    pub(crate) fn open_routine(
        &mut self,
        company: Option<&str>,
        name: &str,
        workspace: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let company = match company {
            None => crate::company::active(cx),
            Some(slug) => crate::company::all(cx)
                .into_iter()
                .find(|company| company.slug == slug)
                .ok_or_else(|| Error::UnknownCompany {
                    slug: slug.to_owned(),
                })?,
        };
        let routine = company.routine(name).ok_or_else(|| Error::UnknownRoutine {
            company: company.slug.clone(),
            name: name.to_owned(),
        })?;
        if routine.action == crate::company::RoutineAction::Digest {
            return Err(Error::NotADispatch {
                name: routine.name.clone(),
            });
        }
        if !self.orchestrator_host() {
            return Err(Error::Unsupported);
        }
        let (workspace, checkout) = match &routine.template.repo {
            Some(repo) => {
                let workspaces = self
                    .live
                    .snapshot
                    .as_deref()
                    .map(|snapshot| snapshot.workspaces.as_slice())
                    .unwrap_or_default();
                let home = crate::config::home().ok();
                let (found, root) = workspace_for(repo, workspaces, home.as_deref())
                    .ok_or_else(|| Error::WorkspaceNotFound { repo: repo.clone() })?;
                (found.workspace_id.clone(), root)
            }
            None => {
                let workspace = workspace
                    .or_else(|| self.browser_key().map(|(_, workspace)| workspace))
                    .ok_or(Error::NoWorkspace)?;
                let checkout = self
                    .workspace_folder(&workspace)
                    .ok_or(Error::NoWorkspace)?;
                (workspace, checkout)
            }
        };
        let target = self.endpoints[self.selected_endpoint]
            .connection
            .target
            .clone();
        Staged::stage(
            target,
            workspace.clone(),
            Prefill::new(&company, routine),
            cx,
        );
        self.open_orchestrator_in(workspace, Some(checkout), window, cx);
        Ok(company.slug.clone())
    }
}

/// Runs `company`'s `routine` now, as Settings' Run now does: the frontmost
/// main window opens its dispatch dialog, and the run is recorded.
pub(crate) fn run_now(company: &str, routine: &str, cx: &mut App) -> Result<()> {
    open_in_front(company, routine, cx)?;
    super::scheduler::record_manual(company, routine, cx);
    Ok(())
}

/// Opens the dispatch dialog of `company`'s due `routine` in the frontmost
/// main window, as its notice's button does, for an approved autopilot
/// proposal. The fire was recorded when it came due; the user confirms the
/// dialog.
pub(crate) fn open_due(company: &str, routine: &str, cx: &mut App) -> Result<()> {
    open_in_front(company, routine, cx)?;
    Scheduler::dismiss(company, routine, cx);
    Ok(())
}

fn open_in_front(company: &str, routine: &str, cx: &mut App) -> Result<()> {
    in_front(cx, |view, window, cx| {
        view.open_routine(Some(company), routine, None, window, cx)
            .map(drop)
    })
}

/// Runs `open` in the frontmost main window, then brings that window
/// forward, where the user confirms the dialog it opened.
pub(super) fn in_front(
    cx: &mut App,
    open: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> Result<()>,
) -> Result<()> {
    let handle = *crate::autopilot::windows(cx)
        .first()
        .ok_or(Error::NoWindow)?;
    handle.update(cx, open).map_err(|_| Error::NoWindow)??;
    // Forward, outside the update above, since activating a window updates
    // it.
    cx.activate(true);
    let _ = handle.update(cx, |_, window, _| window.activate_window());
    Ok(())
}
