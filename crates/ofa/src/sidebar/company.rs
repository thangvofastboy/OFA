//! The company switcher in the spaces header, and the menu it opens. It
//! shows only once a company is configured, so the sidebar of a user
//! without companies is unchanged. A red count on it says how many of the
//! active company's members wait for the user.
use super::label_text;
use crate::{
    HerdrWindow,
    company::{self, Companies},
    i18n::tr,
    menu::Page,
};
use gpui::{prelude::*, *};

/// The amber of the soft-budget chip, before contrast adjustment.
const BUDGET_AMBER: u32 = 0xd9a441;
/// The red of the chip once the hard budget is reached.
const BUDGET_RED: u32 = 0xd9534f;

/// The switcher, or nothing while the implicit company is the only one.
pub(super) fn company_switcher(
    window: &HerdrWindow,
    cx: &mut Context<HerdrWindow>,
) -> Option<Stateful<Div>> {
    if company::all(cx).len() < 2 {
        return None;
    }
    let theme = &window.theme;
    let active = company::active(cx);
    let state = company::budget_state(&active.budgets, company::spend(&active, cx));
    let needing = company::needing(cx);
    let (chip, selector) = match state {
        company::BudgetState::OverHard => (BUDGET_RED, "company-budget-chip-hard"),
        _ => (BUDGET_AMBER, "company-budget-chip"),
    };
    Some(
        div()
            .id("company-switcher")
            .ml(px(6.))
            .debug_selector(|| "company-switcher".into())
            .flex()
            .items_center()
            .gap(px(4.))
            .flex_none()
            .min_w_0()
            .max_w(px(140.))
            .text_color(rgb(theme.muted))
            .cursor_pointer()
            .hover(|style| style.text_color(rgb(theme.foreground)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(label_text(active.display_name())),
            )
            .when(state.warns(), |switcher| {
                switcher.child(
                    div()
                        .debug_selector(move || selector.into())
                        .flex_none()
                        .size(px(7.))
                        .rounded_full()
                        .bg(rgb(theme.ink(chip))),
                )
            })
            // How many members wait for the user, as `company::alerts` says.
            .when(needing > 0, |switcher| {
                switcher.child(
                    div()
                        .debug_selector(|| "company-needs-you".into())
                        .flex_none()
                        .min_w(px(14.))
                        .h(px(14.))
                        .px(px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(theme.ink(BUDGET_RED)))
                        .text_color(rgb(theme.background))
                        .text_size(px(9.))
                        .font_weight(FontWeight::BOLD)
                        .child(needing.min(99).to_string()),
                )
            })
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if !this.open_menu(window, cx) {
                    return;
                }
                this.menu.anchor = event.position();
                this.menu.page = Some(Page::Company);
                cx.notify();
            })),
    )
}

impl HerdrWindow {
    /// The companies, the active one marked, then a row into Settings.
    pub(crate) fn render_company_menu(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let active = company::active(cx);
        let line = self.config.ui.line_height() + 12.;
        let row = |id: ElementId, selector: String| {
            div()
                .id(id)
                .debug_selector(move || selector.clone())
                .flex_none()
                .min_h(px(line))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .hover(|row| row.bg(rgb(theme.active)))
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .pb(px(2.))
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("Company")),
            )
            .children(
                company::all(cx)
                    .into_iter()
                    .enumerate()
                    .map(|(index, entry)| {
                        let chosen = entry.slug == active.slug;
                        let slug = entry.slug.clone();
                        row(
                            ("company-menu-row", index).into(),
                            format!("company-menu-{}", entry.slug),
                        )
                        .child(
                            div()
                                .w(px(12.))
                                .flex_none()
                                .text_color(rgb(theme.primary()))
                                .child(if chosen { "✓" } else { "" }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(entry.display_name().to_owned()),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                Companies::choose(&slug, cx);
                                this.dismiss_menu(window, cx);
                            },
                        ))
                    }),
            )
            .child(
                row("company-menu-manage".into(), "company-menu-manage".into())
                    .mt(px(4.))
                    .border_t_1()
                    .border_color(rgb(theme.active))
                    .child(div().w(px(12.)).flex_none())
                    .child(tr("Manage companies…"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.dismiss_menu(window, cx);
                        this.open_companies_tab(window, cx);
                    })),
            )
    }
}
