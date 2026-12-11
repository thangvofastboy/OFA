//! The Lessons tab: view, edit, pin, and delete repository memory entries.
//! Every disk read and write runs off the UI thread, and mutations re-read
//! the file right before writing so an agent's CLI `add` between load and save
//! is never overwritten.

use super::{
    OrchestratorView,
    look::{BLUE, CYAN, GREEN, MAGENTA, RED, YELLOW},
};
use crate::{
    config::corners,
    i18n::{tr, trf},
    lessons::{self, Kind, Lessons},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct LessonsTab {
    pub(super) repo: Option<Uuid>,
    pub(super) data: Lessons,
    pub(super) loading: bool,
    pub(super) error: Option<String>,
    pub(super) editing: Option<String>,
    pub(super) edit_kind: Kind,
    pub(super) edit_input: Option<Entity<SearchInput>>,
    pub(super) confirm_delete: Option<String>,
    asked: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Delta {
    Edit {
        original: String,
        text: String,
        kind: Kind,
    },
    SetPin {
        original: String,
        pinned: bool,
    },
    Delete {
        original: String,
    },
}

/// Applies one single change to freshly loaded `Lessons`.
pub(super) fn apply_delta(lessons: &mut Lessons, delta: Delta) -> Result<(), lessons::Error> {
    match delta {
        Delta::Edit {
            original,
            text,
            kind,
        } => lessons.edit_by_text(&original, &text, Some(kind)),
        Delta::SetPin { original, pinned } => {
            if lessons.set_pin_by_text(&original, pinned) {
                Ok(())
            } else {
                Err(lessons::Error::StaleEntry)
            }
        }
        Delta::Delete { original } => {
            if lessons.forget_by_text(&original) {
                Ok(())
            } else {
                Err(lessons::Error::StaleEntry)
            }
        }
    }
}

/// Read-modify-write helper that re-reads right before applying `delta` and
/// saving, preventing lost concurrent CLI writes.
pub(super) fn mutate_with<FRead, FWrite>(
    read: FRead,
    write: FWrite,
    delta: Delta,
) -> crate::Result<Lessons>
where
    FRead: FnOnce() -> Lessons,
    FWrite: FnOnce(&Lessons) -> crate::Result<()>,
{
    let mut latest = read();
    apply_delta(&mut latest, delta)?;
    write(&latest)?;
    Ok(latest)
}

fn kind_hue(kind: Kind) -> usize {
    match kind {
        Kind::Fact => BLUE,
        Kind::Gotcha => RED,
        Kind::Command => CYAN,
        Kind::Decision => MAGENTA,
        Kind::Preference => YELLOW,
        Kind::Handoff => GREEN,
    }
}

impl OrchestratorView {
    pub(super) fn ensure_lessons(&mut self, cx: &mut Context<Self>) {
        if self.lessons_tab.edit_input.is_none() {
            let (font, theme) = (self.look.ui.clone(), self.look.theme.clone());
            let input = cx.new(|cx| {
                let mut field = SearchInput::new(cx);
                field.set_placeholder(tr("Lesson text\u{2026}"), cx);
                field.set_appearance(font, theme, cx);
                field
            });
            self.lessons_tab.edit_input = Some(input);
        }
        self.reload_lessons_tab(cx);
    }

    pub(super) fn reload_lessons_tab(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.snapshot.repo.as_ref().map(|info| info.repository.id()) else {
            self.lessons_tab.repo = None;
            self.lessons_tab.data = Lessons::default();
            self.lessons_tab.loading = false;
            return;
        };
        if self.lessons_tab.repo != Some(repo) {
            self.lessons_tab.repo = Some(repo);
            self.lessons_tab.editing = None;
            self.lessons_tab.confirm_delete = None;
            self.lessons_tab.error = None;
        }
        self.lessons_tab.asked = self.lessons_tab.asked.wrapping_add(1);
        let asked = self.lessons_tab.asked;
        self.lessons_tab.loading = true;
        let load = cx
            .background_executor()
            .spawn(async move { lessons::load(repo) });
        cx.spawn(async move |this, cx| {
            let loaded = load.await;
            let _ = this.update(cx, |this, cx| {
                if this.lessons_tab.asked == asked && this.lessons_tab.repo == Some(repo) {
                    this.lessons_tab.loading = false;
                    this.lessons_tab.data = loaded;
                    this.lessons = this.lessons_tab.data.to_send();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_lesson_delta(&mut self, delta: Delta, cx: &mut Context<Self>) {
        let Some(repo) = self.lessons_tab.repo else {
            return;
        };
        self.lessons_tab.error = None;
        self.lessons_tab.asked = self.lessons_tab.asked.wrapping_add(1);
        let asked = self.lessons_tab.asked;
        let task = cx.background_executor().spawn(async move {
            mutate_with(
                || lessons::load(repo),
                |next| lessons::save(repo, next),
                delta,
            )
        });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.lessons_tab.repo != Some(repo) {
                    return;
                }
                match outcome {
                    Ok(updated) => {
                        if this.lessons_tab.asked >= asked {
                            this.lessons_tab.data = updated;
                            this.lessons = this.lessons_tab.data.to_send();
                            this.lessons_tab.editing = None;
                            this.lessons_tab.confirm_delete = None;
                            this.lessons_tab.error = None;
                        }
                    }
                    Err(error) => {
                        this.lessons_tab.error = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_lesson_edit(&mut self, original: String, kind: Kind, cx: &mut Context<Self>) {
        self.lessons_tab.editing = Some(original.clone());
        self.lessons_tab.edit_kind = kind;
        self.lessons_tab.confirm_delete = None;
        self.lessons_tab.error = None;
        if let Some(input) = &self.lessons_tab.edit_input {
            input.update(cx, |field, cx| {
                field.set_text_selected(&original, cx);
            });
        }
        cx.notify();
    }

    fn save_lesson_edit(&mut self, original: String, cx: &mut Context<Self>) {
        let Some(text) = self
            .lessons_tab
            .edit_input
            .as_ref()
            .map(|input| input.read(cx).text().to_owned())
        else {
            return;
        };
        let kind = self.lessons_tab.edit_kind;
        self.apply_lesson_delta(
            Delta::Edit {
                original,
                text,
                kind,
            },
            cx,
        );
    }

    pub(super) fn render_lessons(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let tab = &self.lessons_tab;
        let items = tab.data.items();

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(look.muted(trf("{} lessons", &[&items.len()])))
            .child(
                look.icon_button("lessons-refresh", "icons/refresh.svg")
                    .on_click(cx.listener(|this, _, _, cx| this.reload_lessons_tab(cx))),
            );

        let error_banner = tab.error.as_ref().map(|err| {
            div()
                .px_2()
                .py_1()
                .rounded(px(corners::small()))
                .bg(rgb(look.wash(RED)))
                .text_color(rgb(look.hue(RED)))
                .text_size(look.small())
                .child(err.clone())
        });

        let body: AnyElement = if tab.repo.is_none() {
            look.muted(tr("Open a repository workspace to manage lessons"))
                .into_any_element()
        } else if tab.loading && items.is_empty() {
            look.muted(tr("Loading\u{2026}")).into_any_element()
        } else if items.is_empty() {
            look.muted(tr("No lessons recorded for this repository"))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(items.iter().enumerate().map(|(index, lesson)| {
                    let is_editing = tab.editing.as_deref() == Some(lesson.text.as_str());
                    let is_confirming = tab.confirm_delete.as_deref() == Some(lesson.text.as_str());
                    let original = lesson.text.clone();
                    let next_pin = !lesson.pinned;
                    let kind = lesson.kind;

                    if is_editing {
                        let save_original = original.clone();
                        div()
                            .id(("lesson-edit", index))
                            .p_2()
                            .rounded(px(corners::control()))
                            .border_1()
                            .border_color(rgb(theme.active))
                            .bg(rgb(theme.surface))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .children(tab.edit_input.clone().map(|field| {
                                div()
                                    .border_1()
                                    .rounded(px(corners::control()))
                                    .border_color(rgb(theme.active))
                                    .child(field)
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        look.button(
                                            ("lesson-kind-cycle", index),
                                            tr(tab.edit_kind.label()),
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.lessons_tab.edit_kind =
                                                    this.lessons_tab.edit_kind.next();
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        look.button(
                                            ("lesson-edit-cancel", index),
                                            tr("Cancel"),
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.lessons_tab.editing = None;
                                                this.lessons_tab.error = None;
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        look.button(("lesson-edit-save", index), tr("Save"), true)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.save_lesson_edit(save_original.clone(), cx);
                                            })),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        let pin_original = original.clone();
                        let edit_original = original.clone();
                        let del_original = original.clone();
                        let confirm_original = original.clone();
                        div()
                            .id(("lesson-row", index))
                            .py_2()
                            .px_2()
                            .rounded(px(corners::small()))
                            .border_b_1()
                            .border_color(rgb(theme.active))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(look.badge(tr(kind.label()), kind_hue(kind)))
                            .when(lesson.pinned, |el| {
                                el.child(look.badge(tr("Pinned"), YELLOW))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(SharedString::from(lesson.text.clone())),
                            )
                            .child(look.muted(format!("{}%", lesson.confidence)).flex_none())
                            .child(
                                look.button(
                                    ("lesson-pin", index),
                                    if lesson.pinned {
                                        tr("Unpin")
                                    } else {
                                        tr("Pin")
                                    },
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.apply_lesson_delta(
                                            Delta::SetPin {
                                                original: pin_original.clone(),
                                                pinned: next_pin,
                                            },
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .child(
                                look.button(("lesson-edit", index), tr("Edit"), false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_lesson_edit(edit_original.clone(), kind, cx);
                                    })),
                            )
                            .when(!is_confirming, |el| {
                                el.child(
                                    look.button(("lesson-delete", index), tr("Delete"), false)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.lessons_tab.confirm_delete =
                                                Some(del_original.clone());
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(is_confirming, |el| {
                                el.child(
                                    look.button(
                                        ("lesson-delete-confirm", index),
                                        tr("Confirm"),
                                        true,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.apply_lesson_delta(
                                                Delta::Delete {
                                                    original: confirm_original.clone(),
                                                },
                                                cx,
                                            );
                                        },
                                    )),
                                )
                                .child(
                                    look.button(
                                        ("lesson-delete-cancel", index),
                                        tr("Cancel"),
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.lessons_tab.confirm_delete = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .into_any_element()
                    }
                }))
                .into_any_element()
        };

        div()
            .id("orchestrator-lessons")
            .debug_selector(|| "orchestrator-lessons".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(look.small())
            .child(header)
            .children(error_banner)
            .child(body)
            .into_any_element()
    }
}
