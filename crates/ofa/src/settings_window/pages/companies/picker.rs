//! A button that opens a short list of choices beneath itself, for the
//! page's closed sets that are too long for a segmented control: a member's
//! role, manager, persona, and agent, and the matrix's scope.
use super::CompaniesPage;
use crate::{
    company::{Edit, MemberField, RoutineField},
    config::corners,
};
use gpui::{prelude::*, *};

/// What a choice list sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// Which table the gate settings edit: the company's, or a repository's.
    GateScope,
    /// The member an edge starts from or goes to, before it is added.
    HandoffFrom,
    HandoffTo,
    MemberEffort(String),
    MemberKind(String),
    MemberMode(String),
    MemberManager(String),
    MemberPersona(String),
    MemberRole(String),
    /// The template a new company starts from; `None` is a blank company.
    NewTemplate,
    /// A routine's member, persona, or agent, by the routine's name.
    Routine(String, RoutineField),
    /// Which table the matrix edits: the company's, or a repository's.
    Scope,
}

/// The open list: which target, so only its button shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pick {
    target: Target,
}

/// One entry: the value it sets (`None` clears) and its label.
pub(super) type Choice = (Option<String>, String);

impl CompaniesPage {
    pub(super) fn choice_button(
        &self,
        id: SharedString,
        target: Target,
        label: String,
        choices: Vec<Choice>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let open = self.pick.as_ref().is_some_and(|pick| pick.target == target);
        let opener = target.clone();
        let selector = id.clone();
        div()
            .id(ElementId::Name(id.clone()))
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .flex_none()
            .min_w(px(130.))
            .max_w(px(220.))
            .px(px(8.))
            .py(px(3.))
            .rounded(px(corners::CONTROL))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .cursor_pointer()
            .child(div().min_w_0().truncate().child(label))
            .child(div().text_color(rgb(theme.subtext())).child("⌄"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.pick = if this.pick.as_ref().is_some_and(|pick| pick.target == opener) {
                    None
                } else {
                    Some(Pick {
                        target: opener.clone(),
                    })
                };
                cx.notify();
            }))
            .when(open, |button| {
                button.child(
                    deferred(
                        anchored()
                            .snap_to_window_with_margin(px(8.))
                            .child(self.choice_list(id, target, choices, cx)),
                    )
                    .with_priority(1),
                )
            })
    }

    fn choice_list(
        &self,
        id: SharedString,
        target: Target,
        choices: Vec<Choice>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(SharedString::from(format!("{id}-list")))
            .absolute()
            .top_full()
            .left_0()
            .mt(px(4.))
            .min_w(px(180.))
            .max_h(px(260.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(corners::CONTROL))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .shadow_md()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.pick = None;
                cx.notify();
            }))
            .children(
                choices
                    .into_iter()
                    .enumerate()
                    .map(|(index, (value, label))| {
                        let target = target.clone();
                        let option = format!("{id}-option-{index}");
                        div()
                            .id(("companies-choice", index))
                            .debug_selector(move || option.clone())
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(corners::SMALL))
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(|item| item.bg(rgb(theme.active)))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.picked(&target, value.clone(), cx);
                            }))
                    }),
            )
    }

    fn picked(&mut self, target: &Target, value: Option<String>, cx: &mut Context<Self>) {
        self.pick = None;
        let member = |id: &str, field| Edit::Member {
            id: id.to_owned(),
            field,
            value: value.clone(),
        };
        let edit = match target {
            Target::Scope => {
                self.scope = value;
                cx.notify();
                return;
            }
            Target::GateScope => {
                self.gate_scope = value;
                cx.notify();
                return;
            }
            Target::HandoffFrom => {
                self.handoff_from = value;
                cx.notify();
                return;
            }
            Target::HandoffTo => {
                self.handoff_to = value;
                cx.notify();
                return;
            }
            Target::NewTemplate => {
                self.new_template = value;
                cx.notify();
                return;
            }
            Target::MemberEffort(id) => member(id, MemberField::Effort),
            Target::MemberKind(id) => member(id, MemberField::Kind),
            Target::MemberMode(id) => member(id, MemberField::Mode),
            Target::MemberManager(id) => member(id, MemberField::ReportsTo),
            Target::MemberPersona(id) => member(id, MemberField::Persona),
            Target::MemberRole(id) => member(id, MemberField::Role),
            Target::Routine(name, field) => Edit::Routine {
                name: name.clone(),
                field: *field,
                value: value.clone(),
            },
        };
        let slug = self.current(cx).slug.clone();
        self.submit(&slug, edit, cx);
        cx.notify();
    }
}
