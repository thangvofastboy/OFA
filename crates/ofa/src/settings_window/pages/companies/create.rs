//! Making a company in two steps, in a panel that takes the page's place
//! until it is done: first how it starts (a ready-made team, a description
//! the assistant drafts one from, or nothing), then its name or that
//! description. Creating writes the file off the UI thread, chooses the new
//! company, and opens it on the Basics tab.
use super::{CompaniesPage, Field, tabs::Tab, ui};
use crate::{
    company::{self, Companies},
    config::corners,
    i18n::tr,
};
use gpui::{prelude::*, *};

/// How a new company starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum Start {
    Blank,
    /// One of [`company::TEMPLATES`], by id.
    Template(&'static str),
    /// The assistant drafts it from a description.
    Describe,
}

impl Start {
    /// The text the second step asks for.
    fn field(self) -> Field {
        match self {
            Self::Describe => Field::GenerateCompany,
            Self::Blank | Self::Template(_) => Field::NewCompany,
        }
    }
}

impl CompaniesPage {
    pub(super) fn open_creation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = Start::Template(company::TEMPLATES.first().map_or("dev", |first| first.id));
        self.creating = Some(start);
        self.confirm_delete = None;
        self.begin(start.field(), "", window, cx);
    }

    /// Picks how the company starts, keeping what was typed while the
    /// second step still asks for the same kind of text.
    fn choose_start(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self
            .editing
            .as_ref()
            .filter(|editing| editing.field == start.field())
            .map(|editing| editing.input.read(cx).text().to_owned())
            .unwrap_or_default();
        self.creating = Some(start);
        self.begin(start.field(), &typed, window, cx);
    }

    pub(super) fn close_creation(&mut self, cx: &mut Context<Self>) {
        self.creating = None;
        self.editing = None;
        cx.notify();
    }

    /// Writes a new company named `name`, from the chosen start, then
    /// chooses it.
    pub(super) fn create(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(dir) = Companies::directory(cx) else {
            return;
        };
        let template = match self.creating.take() {
            Some(Start::Template(id)) => company::Template::parse(id).ok(),
            _ => None,
        };
        self.in_flight += 1;
        let task = cx.background_executor().spawn(async move {
            match template {
                Some(template) => company::create_from(&dir, &name, &template.text(&name)),
                None => company::create(&dir, &name),
            }
        });
        self.finish_creation(task, cx);
    }

    /// Has the assistant draft a company from `description` off the UI
    /// thread, then saves and chooses it. The text is the user's own, sent
    /// because they asked for this.
    pub(super) fn generate(&mut self, description: String, cx: &mut Context<Self>) {
        let Some(dir) = Companies::directory(cx) else {
            return;
        };
        self.creating = None;
        self.in_flight += 1;
        let task = cx.background_executor().spawn(async move {
            let (name, text) =
                company::generate(&description, None, crate::orchestrator::linear::ask)?;
            company::create_from(&dir, &name, &text)
        });
        self.finish_creation(task, cx);
    }

    fn finish_creation(
        &mut self,
        task: Task<company::Result<(String, std::path::PathBuf)>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                match result {
                    Ok((slug, _)) => {
                        this.error = None;
                        Companies::choose(&slug, cx);
                        this.selected = Some(slug);
                        this.scope = None;
                        this.tab = Tab::Basics;
                    }
                    Err(error) => this.error = Some(company::describe(&error)),
                }
                Companies::reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// One way to start, as a card that is picked with a click.
    fn start_card(
        &self,
        id: impl Into<SharedString>,
        start: Start,
        title: String,
        summary: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let chosen = self.creating == Some(start);
        let id = id.into();
        let selector = id.clone();
        div()
            .id(ElementId::Name(id))
            .debug_selector(move || selector.to_string())
            .w(px(196.))
            .min_h(px(64.))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(if chosen {
                theme.primary()
            } else {
                theme.active
            }))
            .bg(rgb(if chosen { theme.active } else { theme.surface }))
            .cursor_pointer()
            .hover(|card| card.bg(rgb(theme.active)))
            .on_click(cx.listener(move |this, _, window, cx| this.choose_start(start, window, cx)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(summary),
            )
    }

    pub(super) fn render_creation(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(start) = self.creating else {
            return div();
        };
        let step = |number: &str, text: &str| {
            div()
                .mt(px(12.))
                .mb(px(6.))
                .text_size(rems(12. / 16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme.subtext()))
                .child(format!("{number}. {text}"))
        };
        let cards = div()
            .id("companies-create-starts")
            .max_h(px(300.))
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(self.start_card(
                "companies-create-describe",
                Start::Describe,
                tr("Describe it").to_owned(),
                tr("Say what the business does; Claude drafts the roles and agents.").to_owned(),
                cx,
            ))
            .child(self.start_card(
                "companies-create-blank",
                Start::Blank,
                tr("Blank").to_owned(),
                tr("An empty company to fill in yourself.").to_owned(),
                cx,
            ))
            .children(company::TEMPLATES.iter().map(|template| {
                self.start_card(
                    format!("companies-create-template-{}", template.id),
                    Start::Template(template.id),
                    template.id.to_owned(),
                    tr(template.summary).to_owned(),
                    cx,
                )
            }));
        let field = start.field();
        let asked = match start {
            Start::Describe => tr("What the company does and how it works"),
            Start::Blank | Start::Template(_) => tr("Name"),
        };
        // An empty name or description is refused on submit, and marked.
        let ready = self.in_flight == 0;
        div()
            .debug_selector(|| "companies-create".into())
            .mt(px(16.))
            .p(px(14.))
            .flex()
            .flex_col()
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .child(
                div()
                    .text_size(rems(15. / 16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("New company")),
            )
            .child(step("1", tr("Start from")))
            .child(cards)
            .child(step("2", asked))
            .children(self.field_box(&field))
            .child(
                div()
                    .mt(px(14.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        ui::button(theme, "companies-create-cancel", tr("Cancel"), true)
                            .on_click(cx.listener(|this, _, _, cx| this.close_creation(cx))),
                    )
                    .child(
                        ui::button(
                            theme,
                            "companies-create-submit",
                            match start {
                                Start::Describe => tr("Generate"),
                                Start::Blank | Start::Template(_) => tr("Create"),
                            },
                            ready,
                        )
                        .when(ready, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.commit(cx)))
                        }),
                    ),
            )
    }
}
