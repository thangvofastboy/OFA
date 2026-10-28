//! The page's list of companies: one row each, picked with a click to edit
//! it, with Use on any company the app is not working for. Only the picked
//! row carries Rename, Open TOML and Delete, so the list stays a list; New
//! company opens the creation panel.
use super::{CompaniesPage, Field, ui};
use crate::{
    company::{self, Companies, Company},
    config::corners,
    i18n::{tr, trf, trk},
};
use gpui::{prelude::*, *};
use std::sync::Arc;

impl CompaniesPage {
    pub(super) fn render_list(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let writable = Companies::directory(cx).is_some();
        let active = company::active(cx);
        let current = self.current(cx);
        let creating = self.creating.is_some();
        let new_button = ui::button(
            theme,
            "companies-new-button",
            tr("+ New company"),
            writable && !creating,
        )
        .when(writable && !creating, |button| {
            button.on_click(cx.listener(|this, _, window, cx| this.open_creation(window, cx)))
        });
        let mut list = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Companies"), None))
            .child(
                ui::row(theme, "companies-list", tr("Companies"))
                    .description(match Companies::directory(cx) {
                        Some(dir) => dir.display().to_string(),
                        None => tr("Companies are unavailable in this window.").to_owned(),
                    })
                    .control(
                        div()
                            .debug_selector(|| "companies-new".into())
                            .child(new_button),
                    ),
            );
        for (index, entry) in company::all(cx).into_iter().enumerate() {
            list = list.child(self.company_row(index, &entry, &active, &current, writable, cx));
        }
        list.children(company::skipped(cx).into_iter().map(|problem| {
            div()
                .text_size(rems(11. / 16.))
                .text_color(rgb(theme.ink(0xd96b6b)))
                .child(problem)
        }))
    }

    fn company_row(
        &self,
        index: usize,
        entry: &Arc<Company>,
        active: &Company,
        current: &Company,
        writable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let slug = entry.slug.clone();
        let picked = entry.slug == current.slug;
        let mut row = ui::row(
            theme,
            format!("companies-company-{}", entry.slug),
            entry.display_name().to_owned(),
        )
        .description(if entry.implicit {
            tr("Used while no company is chosen; changes nothing.").to_owned()
        } else {
            trf(
                "{} member(s) \u{b7} {} repo(s)",
                &[&entry.agents.len(), &entry.repos.len()],
            )
        });
        if picked && !entry.implicit && writable {
            row = self.picked_controls(index, entry, row, cx);
        }
        row = row.control(if entry.slug == active.slug {
            div()
                .px(px(8.))
                .py(px(2.))
                .rounded_full()
                .bg(rgb(theme.active))
                .text_size(rems(11. / 16.))
                .text_color(rgb(theme.primary()))
                .child(tr("Active"))
                .into_any_element()
        } else {
            let use_slug = slug.clone();
            ui::button(theme, format!("companies-use-{index}"), tr("Use"), true)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    Companies::choose(&use_slug, cx);
                }))
                .into_any_element()
        });
        div()
            .id(("companies-row", index))
            .debug_selector(move || format!("companies-select-{index}"))
            .px(px(6.))
            .rounded(px(corners::CONTROL))
            .border_l_2()
            .border_color(if picked {
                rgb(theme.primary())
            } else {
                rgba(0)
            })
            .when(picked, |line| line.bg(rgb(theme.surface)))
            .when(!picked, |line| {
                line.cursor_pointer()
                    .hover(|line| line.bg(rgb(theme.surface)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = Some(slug.clone());
                        this.scope = None;
                        this.gate_scope = None;
                        this.editing = None;
                        this.confirm_delete = None;
                        cx.notify();
                    }))
            })
            .child(row)
    }

    /// Rename, Open TOML and Delete, on the picked company only.
    fn picked_controls(
        &self,
        index: usize,
        entry: &Company,
        mut row: ui::Row,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let theme = &self.theme;
        let slug = entry.slug.clone();
        // The file's `name` changes, never its slug: the slug names the
        // company's files and history, which a rename must not orphan.
        let current_name = entry.name.clone();
        row = row.control(
            ui::button(
                theme,
                format!("companies-rename-{index}"),
                tr("Rename"),
                true,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                // The name is edited where it shows, on the Basics tab.
                this.tab = super::tabs::Tab::Basics;
                this.begin(Field::Name, &current_name, window, cx)
            })),
        );
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(path) = self.file_of(&slug, cx) {
            row = row.control(
                ui::button(
                    theme,
                    format!("companies-open-{index}"),
                    tr("Open TOML"),
                    true,
                )
                .on_click(move |_, _, cx| super::super::open_path(false, path.clone(), cx)),
            );
        }
        let confirming = self.confirm_delete.as_deref() == Some(slug.as_str());
        row.control(
            ui::button(
                theme,
                format!("companies-delete-{index}"),
                if confirming {
                    tr("Confirm delete")
                } else {
                    tr("Delete")
                },
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.confirm_delete.as_deref() == Some(slug.as_str()) {
                    this.delete(slug.clone(), cx);
                } else {
                    this.confirm_delete = Some(slug.clone());
                }
                cx.notify();
            })),
        )
    }
}
