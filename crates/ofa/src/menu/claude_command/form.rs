//! The form a catalog row with slots opens: a text field for each word,
//! number, line of text or Custom remainder, chips for a fixed choice, and
//! this computer's claude-swap profiles under a profile name. Submitting
//! renders the text with the catalog's own rules, so a value they refuse
//! stays in the form with the reason, and nothing is typed.

use super::super::Page;
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow,
    claude_commands::{self, Row, SlotKind},
    search_input::SearchInput,
};
use gpui::*;

/// One slot's value as the user is filling it in.
pub(crate) enum Field {
    /// One of the slot's options, once chosen.
    Choice(Option<&'static str>),
    Text(Entity<SearchInput>),
}

pub(crate) struct Form {
    pub(crate) error: Option<String>,
    pub(crate) fields: Vec<Field>,
    /// The host the form was opened on, whose snapshot `pane` came from.
    pub(crate) host: String,
    pub(crate) pane: Option<String>,
    /// Why this computer's profiles are not listed, when they cannot be.
    pub(crate) profile_note: Option<&'static str>,
    /// This computer's claude-swap profile names, once read; empty for an
    /// SSH host, whose profiles are typed by name.
    pub(crate) profiles: Vec<String>,
    pub(crate) row: &'static Row,
}

impl std::fmt::Debug for Form {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Form")
            .field("error", &self.error)
            .field("row", &self.row.id)
            .finish_non_exhaustive()
    }
}

impl Form {
    fn values(&self, cx: &App) -> Vec<String> {
        self.fields
            .iter()
            .map(|field| match field {
                Field::Choice(chosen) => chosen.unwrap_or_default().to_owned(),
                Field::Text(input) => input.read(cx).text().to_owned(),
            })
            .collect()
    }

    pub(crate) fn inputs(&self) -> impl Iterator<Item = &Entity<SearchInput>> {
        self.fields.iter().filter_map(|field| match field {
            Field::Text(input) => Some(input),
            Field::Choice(_) => None,
        })
    }
}

/// The hint a slot's field shows while it is empty.
pub(crate) fn placeholder(kind: SlotKind) -> String {
    match kind {
        SlotKind::Choice(_) => String::new(),
        SlotKind::Custom { .. } => tr("The rest of the command").to_owned(),
        SlotKind::Number { min, max } => trf("A number from {} to {}", &[&min, &max]),
        SlotKind::ProfileName => tr("Profile name").to_owned(),
        SlotKind::Prose { max } => trf("One line, at most {} characters", &[&max]),
        SlotKind::Word => tr("One word").to_owned(),
    }
}

impl HerdrWindow {
    /// Opens `row`'s form for `pane`, the palette's target.
    pub(crate) fn open_claude_form(
        &mut self,
        row: &'static Row,
        pane: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_menu(window, cx);
        if !self.open_menu(window, cx) {
            return;
        }
        let fields: Vec<Field> = row
            .slots
            .iter()
            .map(|slot| match slot.kind {
                SlotKind::Choice(_) => Field::Choice(None),
                kind => {
                    let input = cx.new(SearchInput::new);
                    input.update(cx, |input, cx| {
                        input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
                        input.set_placeholder(&placeholder(kind), cx);
                    });
                    Field::Text(input)
                }
            })
            .collect();
        if let Some(Field::Text(first)) =
            fields.iter().find(|field| matches!(field, Field::Text(_)))
        {
            window.focus(&first.read(cx).focus.clone(), cx);
        }
        let wants_profiles = row
            .slots
            .iter()
            .any(|slot| slot.kind == SlotKind::ProfileName);
        let host = self.selected_host_id().to_owned();
        self.menu.claude_form = Some(Form {
            error: None,
            fields,
            host,
            pane,
            profile_note: None,
            profiles: Vec::new(),
            row,
        });
        self.menu.page = Some(Page::ClaudeForm);
        if wants_profiles
            && !self.endpoints[self.selected_endpoint]
                .connection
                .target
                .is_remote()
        {
            self.read_claude_profiles(cx);
        }
        cx.notify();
    }

    /// Lists this computer's profiles off the UI thread, for the open form.
    fn read_claude_profiles(&mut self, cx: &mut Context<Self>) {
        let Ok(home) = crate::config::home() else {
            if let Some(form) = &mut self.menu.claude_form {
                form.profile_note = Some(tr(
                    "Your home folder was not found, so profiles are not listed; type the name.",
                ));
            }
            return;
        };
        let read = cx.background_executor().spawn(async move {
            crate::claude_swap::profiles(&home)
                .into_iter()
                .map(|profile| profile.name)
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let names = read.await;
            this.update(cx, |this, cx| {
                if let Some(form) = &mut this.menu.claude_form {
                    form.profiles = names;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Picks `option` for the choice in slot `index`.
    pub(crate) fn choose_claude_slot(
        &mut self,
        index: usize,
        option: &'static str,
        cx: &mut Context<Self>,
    ) {
        if let Some(Field::Choice(chosen)) = self
            .menu
            .claude_form
            .as_mut()
            .and_then(|form| form.fields.get_mut(index))
        {
            *chosen = Some(option);
            cx.notify();
        }
    }

    /// Puts a listed profile's name in slot `index`.
    pub(crate) fn pick_claude_profile(
        &mut self,
        index: usize,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Field::Text(input)) = self
            .menu
            .claude_form
            .as_ref()
            .and_then(|form| form.fields.get(index))
        {
            let input = input.clone();
            input.update(cx, |input, cx| input.set_text_selected(name, cx));
            window.focus(&input.read(cx).focus.clone(), cx);
        }
    }

    /// Renders the form's values with the catalog's rules and types the
    /// command, or asks first; a refusal stays in the form.
    pub(crate) fn submit_claude_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.menu.claude_form else {
            return;
        };
        if form.inputs().any(|input| input.read(cx).is_composing()) {
            return;
        }
        let (row, host, pane) = (form.row, form.host.clone(), form.pane.clone());
        let values = form.values(cx);
        let values: Vec<&str> = values.iter().map(String::as_str).collect();
        let result = self
            .prepare_claude_command(row, &values, &host, pane.as_deref())
            .and_then(|prepared| self.run_claude_command(prepared, window, cx));
        if let Err(error) = result {
            if let Some(form) = &mut self.menu.claude_form {
                form.error = Some(error.shown());
            }
            cx.notify();
        }
    }

    pub(in crate::menu) fn claude_form_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let composing = self
            .menu
            .claude_form
            .as_ref()
            .is_some_and(|form| form.inputs().any(|input| input.read(cx).is_composing()));
        // Fields edit themselves; the form owns only Escape and Enter.
        if composing || !matches!(event.keystroke.key.as_str(), "escape" | "enter") {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss_menu(window, cx),
            // The Enter that chose the palette row may still be held.
            "enter" if event.is_held => {}
            _ => self.submit_claude_form(window, cx),
        }
    }
}

/// Whether a listed profile can be typed: claude-swap names outside the
/// word set are shown, but not offered.
pub(crate) fn typeable(name: &str) -> bool {
    claude_commands::is_word(name)
}
