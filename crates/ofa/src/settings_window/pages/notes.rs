//! The Notes page: the notes, prompts for an AI, and tasks the user keeps in
//! the notebook folder (see [`crate::notebook`]), listed, filtered, added,
//! and changed here. Reading and writing the folder runs on the background
//! executor; the page shows the list as the last job read it.
use super::super::ui;
use crate::{
    config::{FontConfig, Theme},
    i18n::{tr, trf, trk},
    notebook::{self, Kind, Library, Note},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};

/// Rows drawn at most; a longer list is narrowed with the filter or search.
const SHOWN: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    NewNote,
    Search,
}

struct Editing {
    field: Field,
    input: Entity<SearchInput>,
}

pub(crate) struct NotesPage {
    /// A delete waiting for its second click.
    confirm_delete: Option<String>,
    editing: Option<Editing>,
    error: Option<String>,
    filter: Option<Kind>,
    font: FontConfig,
    /// Jobs not yet finished; the list refreshes as each ends.
    in_flight: usize,
    /// The kind a new note gets.
    new_kind: Kind,
    notes: Vec<Note>,
    query: String,
    theme: Theme,
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Note => trk("Note"),
        Kind::Prompt => trk("Prompt"),
        Kind::Task => trk("Task"),
    }
}

impl NotesPage {
    pub(crate) fn new(theme: Theme, font: FontConfig, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            confirm_delete: None,
            editing: None,
            error: None,
            filter: None,
            font,
            in_flight: 0,
            new_kind: Kind::default(),
            notes: Vec::new(),
            query: String::new(),
            theme,
        };
        page.reload(cx);
        page
    }

    pub(crate) fn set_look(&mut self, theme: &Theme, font: &FontConfig) {
        if &self.theme != theme {
            self.theme = theme.clone();
        }
        if &self.font != font {
            self.font = font.clone();
        }
    }

    /// Reads the folder again, as another window or an editor may have
    /// changed it.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.run(cx, |_| Ok(()));
    }

    /// Runs `job` on the folder off the UI thread, then shows the list it
    /// leaves, or why the job failed.
    fn run(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&Library) -> Result<(), notebook::Error> + Send + 'static,
    ) {
        self.in_flight += 1;
        let task = cx.background_executor().spawn(async move {
            let library = Library::open()?;
            job(&library)?;
            library.list()
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                match result {
                    Ok(notes) => {
                        this.notes = notes;
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn begin(&mut self, field: Field, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(SearchInput::new);
        let (font, theme) = (self.font.clone(), self.theme.clone());
        input.update(cx, |input, cx| {
            input.set_appearance(font, theme, cx);
            input.set_text_selected(text, cx);
            input.set_placeholder(
                match field {
                    Field::NewNote => tr("Write a note, a prompt, or a task"),
                    Field::Search => tr("Search notes"),
                },
                cx,
            );
        });
        let focus = input.read(cx).focus.clone();
        self.editing = Some(Editing { field, input });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let input = editing.input.read(cx);
        if input.is_composing() {
            self.editing = Some(editing);
            return;
        }
        let text = input.text().trim().to_owned();
        match editing.field {
            Field::Search => self.query = text,
            Field::NewNote if text.is_empty() => {}
            Field::NewNote => {
                let kind = self.new_kind;
                self.run(cx, move |library| {
                    library.create(kind, "", &text).map(|_| ())
                });
            }
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_none() {
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" => {
                self.commit(cx);
                cx.stop_propagation();
            }
            "escape" => {
                self.editing = None;
                cx.notify();
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    /// The notes the filter and search leave, in the list's order.
    fn visible(&self) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|note| self.filter.is_none_or(|kind| note.kind == kind))
            .filter(|note| note.matches(&self.query))
            .collect()
    }

    /// The field being edited, drawn with Save and Cancel; `None` otherwise.
    fn input_for(&self, field: Field, cx: &mut Context<Self>) -> Option<Div> {
        let editing = self
            .editing
            .as_ref()
            .filter(|editing| editing.field == field)?;
        let theme = &self.theme;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .w(px(260.))
                        .border_1()
                        .rounded(px(crate::config::corners::CONTROL))
                        .border_color(rgb(theme.active))
                        .child(editing.input.clone()),
                )
                .child(
                    ui::button(theme, "notes-save", tr("Save"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.commit(cx))),
                )
                .child(
                    ui::button(theme, "notes-cancel", tr("Cancel"), true).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.editing = None;
                            cx.notify();
                        },
                    )),
                ),
        )
    }

    fn kind_strip(&self, id: &'static str, cx: &mut Context<Self>) -> Div {
        let view = cx.entity().downgrade();
        ui::segmented(
            &self.theme,
            id,
            &Kind::ALL.map(|kind| (kind, tr(kind_label(kind)))),
            Some(self.new_kind),
            true,
            move |kind, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.new_kind = kind;
                    cx.notify();
                });
            },
        )
    }

    fn filter_strip(&self, cx: &mut Context<Self>) -> Div {
        let view = cx.entity().downgrade();
        let options: Vec<(Option<Kind>, &'static str)> = std::iter::once((None, tr("All")))
            .chain(Kind::ALL.map(|kind| {
                (
                    Some(kind),
                    match kind {
                        Kind::Note => tr("Notes"),
                        Kind::Prompt => tr("Prompts"),
                        Kind::Task => tr("Tasks"),
                    },
                )
            }))
            .collect();
        ui::segmented(
            &self.theme,
            "notes-filter",
            &options,
            Some(self.filter),
            true,
            move |filter, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.filter = filter;
                    cx.notify();
                });
            },
        )
    }

    fn note_row(&self, index: usize, note: &Note, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let id = note.id.clone();
        let mut title = note.title.clone();
        if note.pinned {
            title = format!("\u{2605} {title}");
        }
        if note.kind == Kind::Task && note.done {
            title = format!("\u{2713} {title}");
        }
        let preview = note.preview();
        let when = note
            .updated
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M");
        let detail = if preview.is_empty() {
            format!("{} \u{b7} {when}", tr(kind_label(note.kind)))
        } else {
            format!(
                "{} \u{b7} {when} \u{b7} {preview}",
                tr(kind_label(note.kind))
            )
        };
        let mut row = ui::row(theme, format!("notes-note-{index}"), title).description(detail);
        if note.kind == Kind::Task {
            let (task, done) = (id.clone(), note.done);
            row = row.control(
                ui::button(
                    theme,
                    format!("notes-done-{index}"),
                    if done { tr("Reopen") } else { tr("Done") },
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let task = task.clone();
                    this.run(cx, move |library| {
                        library.edit(&task, |note| note.done = !done).map(|_| ())
                    });
                })),
            );
        }
        let (pin, pinned) = (id.clone(), note.pinned);
        row = row.control(
            ui::button(
                theme,
                format!("notes-pin-{index}"),
                if pinned { tr("Unpin") } else { tr("Pin") },
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let pin = pin.clone();
                this.run(cx, move |library| {
                    library.edit(&pin, |note| note.pinned = !pinned).map(|_| ())
                });
            })),
        );
        let text = if note.body.trim().is_empty() {
            note.title.clone()
        } else {
            note.body.trim_end().to_owned()
        };
        row = row.control(
            ui::button(theme, format!("notes-copy-{index}"), tr("Copy"), true).on_click(
                cx.listener(move |_, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                }),
            ),
        );
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let open = id.clone();
            row = row.control(
                ui::button(theme, format!("notes-open-{index}"), tr("Open"), true).on_click(
                    cx.listener(move |_, _, _, cx| {
                        let open = open.clone();
                        let task = cx.background_executor().spawn(async move {
                            Library::open().and_then(|library| library.path_of(&open))
                        });
                        cx.spawn(async move |_, cx| {
                            if let Ok(path) = task.await {
                                cx.update(|cx| super::open_path(false, path, cx));
                            }
                        })
                        .detach();
                    }),
                ),
            );
        }
        let confirming = self.confirm_delete.as_deref() == Some(id.as_str());
        row = row.control(
            ui::button(
                theme,
                format!("notes-delete-{index}"),
                if confirming {
                    tr("Confirm delete")
                } else {
                    tr("Delete")
                },
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.confirm_delete.as_deref() == Some(id.as_str()) {
                    this.confirm_delete = None;
                    let id = id.clone();
                    this.run(cx, move |library| library.delete(&id));
                } else {
                    this.confirm_delete = Some(id.clone());
                    cx.notify();
                }
            })),
        );
        div().id(("notes-row", index)).child(row)
    }
}

impl Render for NotesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let new_row = ui::row(&theme, "notes-new", tr("New note")).description(tr(
            "A note, a prompt to send to an AI later, or a task. Open one to write more.",
        ));
        let new_row = match self.input_for(Field::NewNote, cx) {
            Some(input) => new_row.control(input),
            None => new_row.control(
                ui::button(&theme, "notes-new-button", tr("New note"), true).on_click(
                    cx.listener(|this, _, window, cx| this.begin(Field::NewNote, "", window, cx)),
                ),
            ),
        }
        .control(self.kind_strip("notes-new-kind", cx));
        let search_row =
            ui::row(&theme, "notes-search", tr("Search")).description(if self.query.is_empty() {
                tr("Every word must appear in the title, the text, or the kind.").to_owned()
            } else {
                trf("Showing notes with: {}", &[&self.query])
            });
        let search_row = match self.input_for(Field::Search, cx) {
            Some(input) => search_row.control(input),
            None => {
                let query = self.query.clone();
                search_row.control(
                    ui::button(&theme, "notes-search-button", tr("Search"), true).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.begin(Field::Search, &query, window, cx)
                        }),
                    ),
                )
            }
        };
        let search_row = if self.query.is_empty() {
            search_row
        } else {
            search_row.control(
                ui::button(&theme, "notes-search-clear", tr("Clear"), true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.query.clear();
                        cx.notify();
                    },
                )),
            )
        };
        let visible = self.visible();
        let total = visible.len();
        let mut list = div().flex().flex_col();
        for (index, note) in visible.into_iter().take(SHOWN).enumerate() {
            list = list.child(self.note_row(index, note, cx));
        }
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .on_key_down(cx.listener(Self::key))
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "notes-error".into())
                    .mt(px(12.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.ink(0xd96b6b)))
                    .child(error)
            }))
            .child(ui::section(&theme, trk("Notes"), None))
            .child(new_row)
            .child(
                ui::row(&theme, "notes-filter-row", tr("Show"))
                    .control(self.filter_strip(cx))
                    .control(
                        ui::button(&theme, "notes-refresh", tr("Refresh"), self.in_flight == 0)
                            .when(self.in_flight == 0, |button| {
                                button.on_click(cx.listener(|this, _, _, cx| this.reload(cx)))
                            }),
                    ),
            )
            .child(search_row)
            .child(list)
            .child(
                div()
                    .debug_selector(|| "notes-count".into())
                    .py(px(8.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(if total == 0 {
                        tr("No notes here yet. Add one above, or put Markdown files in the notebook folder.")
                            .to_owned()
                    } else if total > SHOWN {
                        trf("Showing {} of {} notes. Narrow them with the filter or search.", &[&SHOWN, &total])
                    } else {
                        trf("{} note(s)", &[&total])
                    }),
            )
    }
}
