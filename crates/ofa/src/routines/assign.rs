//! Work given to a company member by hand, from the activity chart's Give
//! work button: the orchestrator of a repository the company works in (or
//! of the focused workspace) opens with the dispatch dialog filled in from
//! the member once the user picks an item, and the run is recorded as
//! theirs. The user still confirms the dialog; nothing here dispatches.
use super::{Error, Prefill, Result, Staged, notice::in_front, prefill::workspace_for};
use crate::{
    HerdrWindow,
    company::{Company, Member},
};
use gpui::{App, Context, Window};

impl HerdrWindow {
    pub(super) fn open_member_dispatch(
        &mut self,
        company: &Company,
        member: &Member,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if !self.orchestrator_host() {
            return Err(Error::Unsupported);
        }
        let workspaces = self
            .live
            .snapshot
            .as_deref()
            .map(|snapshot| snapshot.workspaces.as_slice())
            .unwrap_or_default();
        let home = crate::config::home().ok();
        let found = company.repos.iter().find_map(|repo| {
            workspace_for(&repo.path_or_remote, workspaces, home.as_deref())
                .map(|(workspace, root)| (workspace.workspace_id.clone(), root))
        });
        let (workspace, checkout) = match found {
            Some(found) => found,
            None => {
                let workspace = self
                    .browser_key()
                    .map(|(_, workspace)| workspace)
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
            Prefill::for_member(company, member),
            cx,
        );
        self.open_orchestrator_in(workspace, Some(checkout), window, cx);
        Ok(())
    }
}

/// Opens the dispatch dialog for work by `member` of the active company
/// `company` in the frontmost main window. A run is recorded under the
/// active company, so another company's member is refused.
pub(crate) fn assign(company: &str, member: &str, cx: &mut App) -> Result<()> {
    let active = crate::company::active(cx);
    if active.slug != company {
        return Err(Error::InactiveCompany {
            slug: company.to_owned(),
        });
    }
    let found = active
        .member(member)
        .cloned()
        .ok_or_else(|| Error::UnknownMember {
            company: company.to_owned(),
            member: member.to_owned(),
        })?;
    in_front(cx, |view, window, cx| {
        view.open_member_dispatch(&active, &found, window, cx)
    })
}
