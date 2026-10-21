//! The Companies page's repositories, roles, and members.
use super::{CompaniesPage, Field, picker::Target};
use crate::{
    company::{self, Company, Edit, PushScope, RoleFlag},
    i18n::{tr, trk},
    personas,
    settings_window::ui,
    teleport::AgentKind,
};
use gpui::{prelude::*, *};

const ROLE_FLAGS: [(RoleFlag, &str); 3] = [
    (RoleFlag::Dispatch, trk("Dispatch")),
    (RoleFlag::Review, trk("Review")),
    (RoleFlag::Merge, trk("Merge")),
];

impl CompaniesPage {
    /// A button that asks for a new entry's name, or its field when asked.
    pub(super) fn add_row(
        &self,
        id: &'static str,
        title: &'static str,
        field: Field,
        enabled: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let theme = &self.theme;
        let row = ui::row(theme, id, tr(title));
        if let Some(input) = self.input_for(&field, cx) {
            return row.control(input);
        }
        let row = match enabled {
            Some(reason) => row.disabled(tr(reason)),
            None => row,
        };
        row.control(
            ui::button(theme, format!("{id}-button"), tr("Add"), enabled.is_none()).when(
                enabled.is_none(),
                |button| {
                    button.on_click(cx.listener(move |this, _, window, cx| {
                        this.begin(field.clone(), "", window, cx)
                    }))
                },
            ),
        )
    }

    pub(super) fn remove_button(
        &self,
        id: String,
        edit: Edit,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let slug = self.current(cx).slug.clone();
        ui::button(&self.theme, id, tr("Remove"), true).on_click(cx.listener(
            move |this, _, _, cx| {
                this.submit(&slug, edit.clone(), cx);
                cx.notify();
            },
        ))
    }

    pub(super) fn render_repos(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut section =
            div()
                .flex()
                .flex_col()
                .child(ui::section(theme, trk("Repositories"), None));
        for (index, rule) in company.repos.iter().enumerate() {
            let repo = rule.path_or_remote.clone();
            let protected: Vec<&str> = rule.protected.iter().map(|glob| glob.0.as_str()).collect();
            let protected = (!protected.is_empty()).then(|| protected.join(", "));
            section = section.child(
                div()
                    .id(("companies-repo", index))
                    .child(
                        ui::row(theme, format!("companies-repo-{index}"), repo.clone())
                            .description(tr(
                                "Checkout path or remote; dispatches there use this goal.",
                            ))
                            .control(self.remove_button(
                                format!("companies-repo-remove-{index}"),
                                Edit::RemoveRepo(repo.clone()),
                                cx,
                            )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-repo-protected-{index}"),
                            tr("Protected branches"),
                        )
                        .control(self.text_control(
                            format!("companies-repo-protected-edit-{index}"),
                            Field::RepoProtected(repo.clone()),
                            protected.as_deref(),
                            true,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-repo-jira-{index}"),
                            tr("Jira project"),
                        )
                        .description(tr(
                            "A Jira project key such as ENG, whose open issues are listed here too. Read with JIRA_URL, JIRA_EMAIL and JIRA_API_TOKEN.",
                        ))
                        .control(self.text_control(
                            format!("companies-repo-jira-edit-{index}"),
                            Field::RepoJira(repo.clone()),
                            rule.jira_project.as_deref(),
                            true,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-repo-linear-{index}"),
                            tr("Linear team"),
                        )
                        .description(tr(
                            "A Linear team key such as ENG, whose open issues are listed here too. Read with LINEAR_API_KEY.",
                        ))
                        .control(self.text_control(
                            format!("companies-repo-linear-edit-{index}"),
                            Field::RepoLinear(repo.clone()),
                            rule.linear_team.as_deref(),
                            true,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-repo-goal-{index}"),
                            tr("Repository goal"),
                        )
                        .control(self.text_control(
                            format!("companies-repo-goal-edit-{index}"),
                            Field::RepoGoal(repo),
                            rule.goal.as_deref(),
                            true,
                            cx,
                        )),
                    ),
            );
        }
        section.child(self.add_row(
            "companies-repo-add",
            trk("Add repository"),
            Field::NewRepo,
            None,
            cx,
        ))
    }

    pub(super) fn render_roles(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let slug = company.slug.clone();
        let mut section = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Roles"), None));
        for (index, role) in company.roles.iter().enumerate() {
            let id = role.id.clone();
            let mut flags = ui::row(theme, format!("companies-role-flags-{index}"), tr("May"));
            for (flag, label) in ROLE_FLAGS {
                let on = match flag {
                    RoleFlag::Dispatch => role.permissions.dispatch,
                    RoleFlag::Review => role.permissions.review,
                    RoleFlag::Merge => role.permissions.merge,
                };
                let (slug, id) = (slug.clone(), id.clone());
                flags = flags.control(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(tr(label))
                        .child(
                            ui::toggle(
                                theme,
                                format!("companies-role-{}-{index}", flag.key()),
                                on,
                                true,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let edit = Edit::RoleFlag {
                                        id: id.clone(),
                                        flag,
                                        value: !on,
                                    };
                                    this.submit(&slug, edit, cx);
                                },
                            )),
                        ),
                );
            }
            let push_options: Vec<(PushScope, &'static str)> = PushScope::ALL
                .iter()
                .map(|scope| (*scope, scope.label()))
                .collect();
            let push = {
                let view = cx.entity().downgrade();
                let (slug, id) = (slug.clone(), id.clone());
                ui::segmented(
                    theme,
                    "companies-role-push",
                    &push_options,
                    Some(role.permissions.push),
                    true,
                    move |scope, _, cx| {
                        let edit = Edit::RolePush {
                            id: id.clone(),
                            scope,
                        };
                        let _ = view.update(cx, |this, cx| this.submit(&slug, edit, cx));
                    },
                )
            };
            let cap = role
                .permissions
                .spend_cap_usd
                .map(|cap| format!("${cap:.2}"));
            section = section.child(
                div()
                    .id(("companies-role", index))
                    .child(
                        ui::row(theme, format!("companies-role-{index}"), role.name.clone())
                            .description(role.id.clone())
                            .control(self.text_control(
                                format!("companies-role-name-{index}"),
                                Field::RoleName(id.clone()),
                                Some(&role.name),
                                true,
                                cx,
                            ))
                            .control(self.remove_button(
                                format!("companies-role-remove-{index}"),
                                Edit::RemoveRole(id.clone()),
                                cx,
                            )),
                    )
                    .child(flags)
                    .child(
                        ui::row(theme, format!("companies-role-push-{index}"), tr("Push"))
                            .control(push),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-role-cap-{index}"),
                            tr("Spend cap"),
                        )
                        .control(self.text_control(
                            format!("companies-role-cap-edit-{index}"),
                            Field::RoleSpendCap(id),
                            cap.as_deref(),
                            true,
                            cx,
                        )),
                    ),
            );
        }
        section.child(self.add_row(
            "companies-role-add",
            trk("Add role"),
            Field::NewRole,
            None,
            cx,
        ))
    }

    pub(super) fn render_members(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut section = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Members"), None));
        let roles: Vec<(Option<String>, String)> = company
            .roles
            .iter()
            .map(|role| (Some(role.id.clone()), role.name.clone()))
            .collect();
        let personas: Vec<(Option<String>, String)> =
            std::iter::once((None, tr("No persona").to_owned()))
                .chain(
                    personas::all()
                        .iter()
                        .map(|persona| (Some(persona.id.to_owned()), tr(persona.name).to_owned())),
                )
                .collect();
        let kinds: Vec<(Option<String>, String)> =
            std::iter::once((None, tr("Any agent").to_owned()))
                .chain(std::iter::once((
                    Some(company::AUTO.to_owned()),
                    tr("Auto (by role and task)").to_owned(),
                )))
                .chain(
                    AgentKind::ALL
                        .iter()
                        .map(|kind| (Some(kind.name().to_owned()), kind.name().to_owned())),
                )
                .collect();
        for (index, member) in company.agents.iter().enumerate() {
            let id = member.id.clone();
            let managers: Vec<(Option<String>, String)> =
                std::iter::once((None, tr("Nobody").to_owned()))
                    .chain(
                        company
                            .agents
                            .iter()
                            .filter(|other| other.id != member.id)
                            .map(|other| (Some(other.id.clone()), other.name.clone())),
                    )
                    .collect();
            let role_label = company
                .role(&member.role)
                .map_or_else(|| member.role.clone(), |role| role.name.clone());
            let manager_label = member
                .reports_to
                .as_deref()
                .and_then(|manager| company.member(manager))
                .map_or_else(|| tr("Nobody").to_owned(), |manager| manager.name.clone());
            let persona_label = member.persona.and_then(personas::find).map_or_else(
                || tr("No persona").to_owned(),
                |persona| tr(persona.name).to_owned(),
            );
            let kind_label = match (member.kind, &member.tuning.ai) {
                (Some(kind), _) => kind.name().to_owned(),
                (None, company::Setting::Auto) => tr("Auto (by role and task)").to_owned(),
                (None, _) => tr("Any agent").to_owned(),
            };
            let modes: Vec<(Option<String>, String)> = vec![
                (None, tr("Manual: only what is set here").to_owned()),
                (
                    Some(company::AUTO.to_owned()),
                    tr("Auto: unset settings fit the role and task").to_owned(),
                ),
            ];
            let mode_label = match member.tuning.mode {
                company::Mode::Manual => tr("Manual: only what is set here"),
                company::Mode::Auto => tr("Auto: unset settings fit the role and task"),
            }
            .to_owned();
            let efforts: Vec<(Option<String>, String)> = [
                (None, tr("Agent default").to_owned()),
                (Some(company::AUTO.to_owned()), tr("Auto").to_owned()),
            ]
            .into_iter()
            .chain(
                company::Effort::ALL
                    .iter()
                    .map(|effort| (Some(effort.key().to_owned()), effort.key().to_owned())),
            )
            .collect();
            let effort_label = match &member.tuning.effort {
                company::Setting::Unset => tr("Agent default").to_owned(),
                company::Setting::Auto => tr("Auto").to_owned(),
                company::Setting::Fixed(effort) => effort.key().to_owned(),
            };
            let profile_text = match &member.tuning.profile {
                company::Setting::Unset => None,
                company::Setting::Auto => Some(company::AUTO.to_owned()),
                company::Setting::Fixed(name) => Some(name.clone()),
            };
            let skills_text = match &member.tuning.skills {
                company::Setting::Unset => None,
                company::Setting::Auto => Some(company::AUTO.to_owned()),
                company::Setting::Fixed(names) => Some(names.join(", ")),
            };
            section = section.child(
                div()
                    .id(("companies-member", index))
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-{index}"),
                            member.name.clone(),
                        )
                        .description(member.id.clone())
                        .control(self.text_control(
                            format!("companies-member-name-{index}"),
                            Field::MemberName(id.clone()),
                            Some(&member.name),
                            true,
                            cx,
                        ))
                        .control(self.remove_button(
                            format!("companies-member-remove-{index}"),
                            Edit::RemoveMember(id.clone()),
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-org-{index}"),
                            tr("Role and manager"),
                        )
                        .control(self.choice_button(
                            format!("companies-member-role-{index}").into(),
                            Target::MemberRole(id.clone()),
                            role_label,
                            roles.clone(),
                            cx,
                        ))
                        .control(self.choice_button(
                            format!("companies-member-manager-{index}").into(),
                            Target::MemberManager(id.clone()),
                            manager_label,
                            managers,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-agent-{index}"),
                            tr("Persona and agent"),
                        )
                        .control(self.choice_button(
                            format!("companies-member-persona-{index}").into(),
                            Target::MemberPersona(id.clone()),
                            persona_label,
                            personas.clone(),
                            cx,
                        ))
                        .control(self.choice_button(
                            format!("companies-member-kind-{index}").into(),
                            Target::MemberKind(id.clone()),
                            kind_label,
                            kinds.clone(),
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-model-{index}"),
                            tr("Model"),
                        )
                        .control(self.text_control(
                            format!("companies-member-model-edit-{index}"),
                            Field::MemberModel(id.clone()),
                            member.model.as_deref(),
                            true,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-tuning-{index}"),
                            tr("Mode and effort"),
                        )
                        .description(tr(
                            "Auto picks the model, effort, skills, and Claude profile for the member's role and task; a value set here always wins.",
                        ))
                        .control(self.choice_button(
                            format!("companies-member-mode-{index}").into(),
                            Target::MemberMode(id.clone()),
                            mode_label,
                            modes,
                            cx,
                        ))
                        .control(self.choice_button(
                            format!("companies-member-effort-{index}").into(),
                            Target::MemberEffort(id.clone()),
                            effort_label,
                            efforts,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-profile-{index}"),
                            tr("Claude profile"),
                        )
                        .description(tr(
                            "A claude-swap profile name, or auto for the one with the most quota left.",
                        ))
                        .control(self.text_control(
                            format!("companies-member-profile-edit-{index}"),
                            Field::MemberProfile(id.clone()),
                            profile_text.as_deref(),
                            true,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(
                            theme,
                            format!("companies-member-skills-{index}"),
                            tr("Skills"),
                        )
                        .description(tr("auto, or skill names separated by commas."))
                        .control(self.text_control(
                            format!("companies-member-skills-edit-{index}"),
                            Field::MemberSkills(id.clone()),
                            skills_text.as_deref(),
                            true,
                            cx,
                        )),
                    )
                    .child(
                        ui::row(theme, format!("companies-member-host-{index}"), tr("Host"))
                            .control(self.text_control(
                                format!("companies-member-host-edit-{index}"),
                                Field::MemberHost(id),
                                member.host.as_deref(),
                                true,
                                cx,
                            )),
                    ),
            );
        }
        let needs_role = company
            .roles
            .is_empty()
            .then_some(trk("Add a role first; a member's role is required."));
        section.child(self.add_row(
            "companies-member-add",
            trk("Add member"),
            Field::NewMember,
            needs_role,
            cx,
        ))
    }
}
