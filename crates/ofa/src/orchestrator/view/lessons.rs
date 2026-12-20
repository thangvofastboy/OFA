//! The Lessons tab: what agents recorded about the open repository, each
//! with its kind, confidence, and pin, to rewrite, forget, or pin. Only the
//! user pins. A change is checked here, then applied off the UI thread to
//! the file as it is by then, so a lesson an agent recorded meanwhile stays.

use super::{
    OrchestratorView,
    look::{BLUE, CYAN, GREEN, MAGENTA, RED, YELLOW},
};
use crate::{
    config::corners,
    i18n::tr,
    lessons::{Change, Kind, Lesson, Lessons},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};

#[derive(Default)]
pub(super) struct Panel {
    /// The open repository's lessons, as last read or saved.
    pub(super) found: Lessons,
    /// The lesson being rewritten, by its text when opened, and its field.
    editing: Option<(String, Entity<SearchInput>)>,
    /// The lesson whose Delete was pressed once, by text.
    forgetting: Option<String>,
    /// A save is on its way; changes wait for it, so two never race on the file.
    pub(super) saving: bool,
    pub(super) error: Option<String>,
}

fn hue(kind: Kind) -> usize {
    match kind {
        Kind::Command => CYAN,
        Kind::Decision => MAGENTA,
        Kind::Fact => BLUE,
        Kind::Gotcha => RED,
        Kind::Handoff => GREEN,
        Kind::Preference => YELLOW,
    }
}

impl OrchestratorView {
    /// Takes what was read for `repo`, for this tab and for dispatches.
    pub(super) fn take_lessons(&mut self, found: Lessons) {
        self.lessons = found.to_send();
        self.lesson_panel.found = found;
    }

    pub(super) fn change_lesson(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(repo) = self.seen_repo else {
            return;
        };
        if self.lesson_panel.saving {
            return;
        }
        // Checked against what is shown first, so a refused edit keeps its
        // field and text open with the reason.
        let mut shown = self.lesson_panel.found.clone();
        if let Err(error) = change.apply(&mut shown) {
            self.lesson_panel.error = Some(error.to_string());
            cx.notify();
            return;
        }
        match change {
            Change::Edit { .. } => self.lesson_panel.editing = None,
            Change::Forget(_) => self.lesson_panel.forgetting = None,
            Change::Pin { .. } => {}
        }
        self.take_lessons(shown);
        self.lesson_panel.error = None;
        self.lesson_panel.saving = true;
        let saved = cx
            .background_executor()
            .spawn(async move { crate::lessons::update(repo, &change) });
        cx.spawn(async move |this, cx| {
            let outcome = saved.await;
            let _ = this.update(cx, |this, cx| {
                this.lesson_panel.saving = false;
                if this.seen_repo != Some(repo) {
                    return;
                }
                match outcome {
                    Ok(found) => this.take_lessons(found),
                    Err(error) => {
                        // What is shown was the change applied ahead of the
                        // file; read the file again.
                        this.lesson_panel.error = Some(error.to_string());
                        this.reload_lessons(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn edit_lesson(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let look = &self.look;
        let input = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
            input.set_text_selected(&text, cx);
            input
        });
        window.focus(&input.read(cx).focus.clone(), cx);
        self.lesson_panel.editing = Some((text, input));
        self.lesson_panel.forgetting = None;
        cx.notify();
    }

    fn save_lesson(&mut self, cx: &mut Context<Self>) {
        let Some((was, input)) = &self.lesson_panel.editing else {
            return;
        };
        let change = Change::Edit {
            text: input.read(cx).text().to_owned(),
            was: was.clone(),
        };
        self.change_lesson(change, cx);
    }

    pub(super) fn render_lessons(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let query = self.query.trim().to_lowercase();
        let rows: Vec<_> = self
            .lesson_panel
            .found
            .items()
            .iter()
            .enumerate()
            .filter(|(_, lesson)| query.is_empty() || lesson.text.to_lowercase().contains(&query))
            .collect();
        if rows.is_empty() && self.lesson_panel.error.is_none() {
            return self.render_empty(cx).into_any_element();
        }
        div()
            .id("orchestrator-lessons")
            .debug_selector(|| "orchestrator-lessons".into())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_3()
            .child(look.muted(tr(
                "What agents recorded about this repository. Pinned lessons are kept when the list is full and go first into every dispatch.",
            )))
            .children(self.lesson_panel.error.clone().map(|error| {
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(RED)))
                    .child(error)
            }))
            .children(
                rows.into_iter()
                    .map(|(at, lesson)| self.render_lesson(at, lesson, cx)),
            )
            .into_any_element()
    }

    fn render_lesson(&self, at: usize, lesson: &Lesson, cx: &mut Context<Self>) -> Div {
        let look = &self.look;
        let theme = &look.theme;
        let panel = &self.lesson_panel;
        let editing = panel
            .editing
            .as_ref()
            .filter(|(was, _)| *was == lesson.text)
            .map(|(_, input)| input.clone());
        let forgetting = panel.forgetting.as_deref() == Some(lesson.text.as_str());
        let pinned = lesson.pinned;
        let text = lesson.text.clone();
        let body = match &editing {
            Some(input) => div()
                .flex_1()
                .min_w_0()
                .px_2()
                .py(px(4.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" => this.save_lesson(cx),
                        "escape" => {
                            this.lesson_panel.editing = None;
                            cx.notify();
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(input.clone()),
            None => div().flex_1().min_w_0().child(lesson.text.clone()),
        };
        let pin = {
            let text = text.clone();
            look.toggle(("orchestrator-lesson-pin", at), tr("Pinned"), pinned)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let change = Change::Pin {
                        pinned: !pinned,
                        text: text.clone(),
                    };
                    this.change_lesson(change, cx);
                }))
        };
        let actions = match (editing.is_some(), forgetting) {
            (true, _) => [
                look.button(("orchestrator-lesson-save", at), tr("Save"), true)
                    .on_click(cx.listener(|this, _, _, cx| this.save_lesson(cx))),
                look.button(("orchestrator-lesson-cancel", at), tr("Cancel"), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lesson_panel.editing = None;
                        cx.notify();
                    })),
            ],
            (false, true) => [
                look.button(("orchestrator-lesson-forget", at), tr("Delete"), true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_lesson(Change::Forget(text.clone()), cx);
                    })),
                look.button(("orchestrator-lesson-cancel", at), tr("Cancel"), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lesson_panel.forgetting = None;
                        cx.notify();
                    })),
            ],
            (false, false) => [
                look.button(("orchestrator-lesson-edit", at), tr("Edit"), false)
                    .on_click(cx.listener({
                        let text = text.clone();
                        move |this, _, window, cx| this.edit_lesson(text.clone(), window, cx)
                    })),
                look.button(("orchestrator-lesson-delete", at), tr("Delete"), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.lesson_panel.forgetting = Some(text.clone());
                        this.lesson_panel.editing = None;
                        cx.notify();
                    })),
            ],
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .p_2()
            .rounded(px(corners::control()))
            .bg(rgb(theme.surface))
            .child(look.badge(tr(lesson.kind.label()), hue(lesson.kind)))
            .child(body)
            .child(look.muted(format!("{}%", lesson.confidence)))
            .child(pin)
            .children(actions)
    }
}
