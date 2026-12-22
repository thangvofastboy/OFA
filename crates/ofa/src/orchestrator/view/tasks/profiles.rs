//! The claude-swap profile controls of the Tasks tab
//! (docs/plans/2026-12-22-task-profiles.md): the profile picker of the start
//! dialog, Approve as, Re-run as and Change profile; the chips of the
//! profiles a tree's sub-agents may use; and the detail's Profile fact.
//! Only names, the disabled flag and the usage cache's percentages reach the
//! view, never an email or a profile file. Without claude-swap profiles
//! every control here is hidden.

use super::super::OrchestratorView;
use super::{Act, Panel};
use crate::i18n::{tr, trf};
use crate::ledger::{Limits, Task, TaskState};
use crate::tasks::ProfilePick;
use crate::teleport::AgentKind;
use gpui::{prelude::*, *};
use std::path::Path;

/// One claude-swap profile as the Tasks tab shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ProfileRow {
    pub(crate) disabled: bool,
    /// Percent of the 5-hour window used, when the usage cache has it.
    pub(crate) five_hour: Option<f64>,
    pub(crate) name: String,
    /// Percent of the 7-day window used, when the usage cache has it.
    pub(crate) seven_day: Option<f64>,
}

impl From<crate::claude_swap::Profile> for ProfileRow {
    fn from(profile: crate::claude_swap::Profile) -> Self {
        Self {
            disabled: profile.disabled,
            five_hour: profile.five_hour,
            name: profile.name,
            seven_day: profile.seven_day,
        }
    }
}

impl ProfileRow {
    /// Its name and use, as "work · 5h 40% · 7d 12%".
    fn label(&self) -> String {
        let mut label = self.name.clone();
        for (window, used) in [("5h", self.five_hour), ("7d", self.seven_day)] {
            if let Some(used) = used {
                label.push_str(&format!(" \u{00b7} {window} {used:.0}%"));
            }
        }
        label
    }
}

/// claude-swap's profiles under `home`, without their emails or notes.
/// Blocks: reads claude-swap's state files.
pub(in super::super) fn read(home: Option<&Path>) -> Vec<ProfileRow> {
    home.map(crate::claude_swap::profiles)
        .unwrap_or_default()
        .into_iter()
        .map(ProfileRow::from)
        .collect()
}

/// Whether a profile applies to `task`'s agent: Claude on this computer.
/// Elsewhere the engine ignores a pick, so none is offered.
pub(in super::super) fn applies(task: &Task) -> bool {
    task.host.is_none() && AgentKind::parse(&task.kind) == Some(AgentKind::Claude)
}

/// The detail's Profile fact: the profile its agent runs under, and
/// whether it was asked for or picked; `None` when it has neither.
pub(in super::super) fn fact(task: &Task) -> Option<String> {
    match (&task.launch_profile, &task.profile) {
        (Some(launched), Some(_)) => Some(trf("{} (asked)", &[launched])),
        (Some(launched), None) => Some(trf("{} (picked)", &[launched])),
        (None, Some(asked)) => Some(trf("{} (asked; not started under it)", &[asked])),
        (None, None) => None,
    }
}

/// The supervisor's pick a start sends: only for a Claude supervisor on
/// this computer while claude-swap lists profiles; `None` picks for it.
pub(in super::super) fn start_pick(
    kind: AgentKind,
    local: bool,
    offered: bool,
    pick: &ProfilePick,
) -> Option<ProfilePick> {
    (kind == AgentKind::Claude && local && offered).then(|| pick.clone())
}

/// The Edit limits change line of the allowed profiles, when it changed.
/// Names compare exactly, as claude-swap's file names do; an empty list
/// reads "any".
pub(in super::super) fn change(was: &Limits, new: &Limits) -> Option<(&'static str, String)> {
    let names = |limits: &Limits| {
        let mut names = limits.allowed_profiles.clone();
        names.sort_unstable();
        names.dedup();
        names
    };
    let (old, now) = (names(was), names(new));
    if old == now {
        return None;
    }
    let list = |names: &[String]| {
        if names.is_empty() {
            tr("any").to_owned()
        } else {
            names.join(", ")
        }
    };
    Some((
        tr("Profiles sub-agents may use"),
        format!("{} \u{2192} {}", list(&old), list(&now)),
    ))
}

/// Whether `pick` names a profile `limits` keeps its sub-agents from.
pub(in super::super) fn outside(pick: &ProfilePick, limits: Option<&Limits>) -> bool {
    match (pick, limits) {
        (ProfilePick::Named(name), Some(limits)) => {
            !limits.allowed_profiles.is_empty() && !limits.allowed_profiles.contains(name)
        }
        _ => false,
    }
}

impl Panel {
    /// Whether profile choices are offered for `task`: claude-swap lists
    /// profiles and its agent is Claude on this computer. A task not yet
    /// launched has no host of its own, so its root's counts too.
    pub(in super::super) fn offers_profiles(&self, task: &Task) -> bool {
        !self.loaded.profiles.is_empty()
            && applies(task)
            && self
                .task(task.root_id)
                .is_none_or(|root| root.host.is_none())
    }
}

impl OrchestratorView {
    /// Auto and every profile, each a button that calls `on_pick`; the one
    /// `chosen` is filled, `skip` is not offered, and disabled ones are
    /// shown greyed without a click. Element ids start with `id`.
    pub(in super::super) fn render_profile_picker(
        &self,
        id: &'static str,
        chosen: Option<&ProfilePick>,
        skip: Option<&str>,
        on_pick: impl Fn(&mut Self, ProfilePick, &mut Context<Self>) + Clone + 'static,
        cx: &Context<Self>,
    ) -> Div {
        let look = &self.look;
        let choice = |pick: ProfilePick, label: String, selector: String| {
            let on_pick = on_pick.clone();
            look.button(
                SharedString::from(selector.clone()),
                label,
                chosen == Some(&pick),
            )
            .debug_selector(move || selector.clone())
            .on_click(cx.listener(move |this, _, _, cx| on_pick(this, pick.clone(), cx)))
            .into_any_element()
        };
        let auto = choice(
            ProfilePick::Auto,
            tr("Auto (least used)").to_owned(),
            format!("{id}-auto"),
        );
        let named = self
            .tasks
            .loaded
            .profiles
            .iter()
            .filter(|profile| Some(profile.name.as_str()) != skip)
            .map(|profile| {
                if profile.disabled {
                    return look
                        .muted(trf("{} (disabled)", &[&profile.name]))
                        .px_2()
                        .into_any_element();
                }
                choice(
                    ProfilePick::Named(profile.name.clone()),
                    profile.label(),
                    format!("{id}-{}", profile.name),
                )
            });
        div().flex().flex_wrap().gap_1().child(auto).children(named)
    }

    /// The chips of the profiles sub-agents may use, under the limits the
    /// open dialog edits: one per enabled profile and per listed name
    /// claude-swap no longer offers, so it can still be taken off.
    pub(in super::super) fn render_profile_chips(
        &self,
        limits: &Limits,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let profiles = &self.tasks.loaded.profiles;
        if profiles.is_empty() {
            return None;
        }
        let look = &self.look;
        let mut names: Vec<String> = profiles
            .iter()
            .filter(|profile| !profile.disabled)
            .map(|profile| profile.name.clone())
            .collect();
        for listed in &limits.allowed_profiles {
            if !names.contains(listed) {
                names.push(listed.clone());
            }
        }
        let chips = names.into_iter().map(|name| {
            let on = limits.allowed_profiles.contains(&name);
            let selector = format!("task-allow-profile-{name}");
            look.toggle(SharedString::from(selector.clone()), name.clone(), on)
                .debug_selector(move || selector.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(limits) = this.tasks.editing_limits() {
                        let list = &mut limits.allowed_profiles;
                        match list.iter().position(|listed| *listed == name) {
                            Some(at) => {
                                list.remove(at);
                            }
                            None => list.push(name.clone()),
                        }
                    }
                    cx.notify();
                }))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(look.muted(tr("Profiles sub-agents may use")))
                .child(div().flex().flex_wrap().gap_1().children(chips))
                .child(look.muted(tr("None picked: any enabled profile")))
                .into_any_element(),
        )
    }

    /// Approve as on an approval card: a button that shows the profile
    /// choices, each of which approves `task` under it.
    pub(in super::super) fn render_approve_as(
        &self,
        task: &Task,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if task.state != TaskState::AwaitingApproval || !self.tasks.offers_profiles(task) {
            return None;
        }
        Some(self.render_profile_menu(task, Act::Approve, tr("Approve as\u{2026}"), cx))
    }

    /// Re-run as and Change profile under a task's actions: a sub-task
    /// that can be re-run picks the profile of its re-run (the start
    /// dialog does it for a root); a running agent of its own changes
    /// profile through a confirm.
    pub(in super::super) fn render_profile_actions(
        &self,
        task: &Task,
        retriable: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if !self.tasks.offers_profiles(task) || self.tasks.busy.contains(&task.id) {
            return None;
        }
        if retriable && task.parent_id.is_some() {
            return Some(self.render_profile_menu(task, Act::Retry, tr("Re-run as\u{2026}"), cx));
        }
        if task.state != TaskState::Running || task.pane.is_none() {
            return None;
        }
        let id = task.id;
        Some(
            self.look
                .button(
                    SharedString::from(format!("task-profile-{id}")),
                    tr("Change profile"),
                    false,
                )
                .debug_selector(move || format!("task-profile-{id}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(error) = this.open_task_switch(id, cx) {
                        this.tasks.outcome = Some(Err(error.to_string()));
                        cx.notify();
                    }
                }))
                .into_any_element(),
        )
    }

    /// A button named `label` that opens or closes the profile choices of
    /// `task`; each choice carries out `act` under that profile.
    fn render_profile_menu(
        &self,
        task: &Task,
        act: Act,
        label: &'static str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let id = task.id;
        let open = self.tasks.profile_menu == Some(id);
        let busy = self.tasks.busy.contains(&id);
        let name = match act {
            Act::Retry => "rerun",
            _ => "approve",
        };
        let toggle = self
            .look
            .button(
                SharedString::from(format!("task-{name}-as-{id}")),
                label,
                false,
            )
            .debug_selector(move || format!("task-{name}-as-{id}"))
            .when(!busy, |el| {
                el.on_click(cx.listener(move |this, _, _, cx| {
                    this.tasks.profile_menu = (this.tasks.profile_menu != Some(id)).then_some(id);
                    cx.notify();
                }))
            });
        let choices = (open && !busy).then(|| {
            let prefix: &'static str = match act {
                Act::Retry => "task-rerun-profile",
                _ => "task-approve-profile",
            };
            self.render_profile_picker(
                prefix,
                None,
                None,
                move |this: &mut Self, pick, cx| this.act_with_profile(id, act, Some(pick), cx),
                cx,
            )
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().child(toggle))
            .children(choices)
            .into_any_element()
    }
}
