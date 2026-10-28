//! The editor's keys. Text itself arrives through the input method (see
//! `paint`), so letters typed with Telex, VNI, or any other IME compose
//! there; this handles movement, deletion, and commands. Shortcuts follow
//! the platform: Cmd on macOS, Ctrl elsewhere, with Option or Ctrl for word
//! moves.
use super::CodeEditor;
use gpui::{ClipboardItem, Context, KeyDownEvent, Modifiers, Window};

/// What a key asks of the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Left { extend: bool, word: bool },
    Right { extend: bool, word: bool },
    Up { extend: bool },
    Down { extend: bool },
    Home { extend: bool },
    End { extend: bool },
    Top { extend: bool },
    Bottom { extend: bool },
    PageUp { extend: bool },
    PageDown { extend: bool },
    Backspace { word: bool },
    Delete { word: bool },
    DeleteToLineStart,
    Newline,
    Indent,
    Outdent,
    Collapse,
    SelectAll,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    Save,
    ToggleComment,
    MoveLines { up: bool },
    DuplicateLines,
    DeleteLines,
    Find,
    FindNext { back: bool },
    GoToLine,
    Definition,
    Complete,
    Format,
}

/// Cmd on macOS, Ctrl elsewhere, with neither Alt nor the other.
fn primary(modifiers: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.platform && !modifiers.control && !modifiers.alt
    } else {
        modifiers.control && !modifiers.platform && !modifiers.alt
    }
}

/// Option on macOS, Ctrl elsewhere: what moves by words.
fn word(modifiers: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.alt && !modifiers.platform && !modifiers.control
    } else {
        modifiers.control && !modifiers.platform && !modifiers.alt
    }
}

/// The editor's meaning of `key` with `modifiers`, if it has one.
pub(crate) fn key(key: &str, modifiers: Modifiers) -> Option<Key> {
    let extend = modifiers.shift;
    let plain = !modifiers.platform && !modifiers.control && !modifiers.alt && !modifiers.function;
    let mac = cfg!(target_os = "macos");
    // Ctrl-G on every platform, as VS Code binds it; Cmd-G on macOS finds
    // the next match.
    if key == "g" && modifiers.control && !modifiers.platform && !modifiers.alt {
        return (!extend).then_some(Key::GoToLine);
    }
    // Ctrl-Space completes on every platform, as in VS Code.
    if key == "space" && modifiers.control && !modifiers.platform && !modifiers.alt && !extend {
        return Some(Key::Complete);
    }
    // Alt with Up or Down moves lines, and with Shift copies them; Alt on
    // macOS still moves by words sideways. Shift-Alt-F formats.
    if modifiers.alt && !modifiers.platform && !modifiers.control {
        match key {
            "f" if extend => return Some(Key::Format),
            "up" | "down" if extend => return Some(Key::DuplicateLines),
            "up" | "down" => return Some(Key::MoveLines { up: key == "up" }),
            _ => {}
        }
    }
    if primary(modifiers) {
        return Some(match (key, modifiers.shift) {
            ("s", false) => Key::Save,
            ("/", false) => Key::ToggleComment,
            ("k", true) => Key::DeleteLines,
            ("f", false) => Key::Find,
            ("g", back) if mac => Key::FindNext { back },
            ("z", false) => Key::Undo,
            ("z", true) | ("y", false) => Key::Redo,
            ("a", false) => Key::SelectAll,
            ("c", false) => Key::Copy,
            ("x", false) => Key::Cut,
            ("v", false) => Key::Paste,
            ("left", _) if mac => Key::Home { extend },
            ("right", _) if mac => Key::End { extend },
            ("up", _) if mac => Key::Top { extend },
            ("down", _) if mac => Key::Bottom { extend },
            ("home", _) => Key::Top { extend },
            ("end", _) => Key::Bottom { extend },
            ("backspace", false) if mac => Key::DeleteToLineStart,
            ("left", _) => Key::Left { extend, word: true },
            ("right", _) => Key::Right { extend, word: true },
            ("backspace", false) => Key::Backspace { word: true },
            ("delete", false) => Key::Delete { word: true },
            _ => return None,
        });
    }
    if word(modifiers) {
        return match key {
            "left" => Some(Key::Left { extend, word: true }),
            "right" => Some(Key::Right { extend, word: true }),
            "backspace" => Some(Key::Backspace { word: true }),
            "delete" => Some(Key::Delete { word: true }),
            _ => None,
        };
    }
    if !plain {
        return None;
    }
    Some(match key {
        "left" => Key::Left {
            extend,
            word: false,
        },
        "right" => Key::Right {
            extend,
            word: false,
        },
        "up" => Key::Up { extend },
        "down" => Key::Down { extend },
        "home" => Key::Home { extend },
        "end" => Key::End { extend },
        "pageup" => Key::PageUp { extend },
        "pagedown" => Key::PageDown { extend },
        "backspace" if !extend => Key::Backspace { word: false },
        "delete" if !extend => Key::Delete { word: false },
        "enter" => Key::Newline,
        "tab" if extend => Key::Outdent,
        "tab" => Key::Indent,
        "escape" => Key::Collapse,
        "f3" => Key::FindNext { back: extend },
        "f12" if !extend => Key::Definition,
        _ => return None,
    })
}

impl CodeEditor {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The input method owns every key while it composes, and the find
        // bar's field its own keys, which pass the editor on their way out.
        if self.buffer.marked.is_some()
            || self.state != super::State::Ready
            || !self.focus.is_focused(window)
        {
            return;
        }
        let keystroke = &event.keystroke;
        let bare = !keystroke.modifiers.modified();
        if bare && self.completing() && self.popup_key(&keystroke.key, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        let Some(key) = key(&keystroke.key, keystroke.modifiers) else {
            return;
        };
        if matches!(key, Key::Find | Key::GoToLine) {
            let mode = match key {
                Key::Find => super::find::Mode::Find,
                _ => super::find::Mode::Line,
            };
            self.open_find(mode, window, cx);
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        if self.press(key, cx) {
            cx.stop_propagation();
            window.prevent_default();
        }
    }

    /// `press`, only while the text itself holds the keyboard.
    pub(super) fn press_focused(&mut self, key: Key, window: &Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(window) {
            self.press(key, cx);
        }
    }

    /// Does what `key` asks; whether the editor used it.
    pub(crate) fn press(&mut self, key: Key, cx: &mut Context<Self>) -> bool {
        // Any key but a backspace within the word leaves the list.
        if !matches!(key, Key::Backspace { word: false }) {
            self.close_completions();
        }
        let buffer = &mut self.buffer;
        let page = isize::try_from(self.painted.rows.max(2) - 1).unwrap_or(1);
        let edits = match key {
            Key::Left { extend, word } => {
                buffer.move_left(extend, word);
                false
            }
            Key::Right { extend, word } => {
                buffer.move_right(extend, word);
                false
            }
            Key::Up { extend } => {
                buffer.move_rows(-1, extend);
                false
            }
            Key::Down { extend } => {
                buffer.move_rows(1, extend);
                false
            }
            Key::PageUp { extend } => {
                buffer.move_rows(-page, extend);
                false
            }
            Key::PageDown { extend } => {
                buffer.move_rows(page, extend);
                false
            }
            Key::Home { extend } => {
                buffer.move_home(extend);
                false
            }
            Key::End { extend } => {
                buffer.move_end(extend);
                false
            }
            Key::Top { extend } => {
                buffer.move_to_start(extend);
                false
            }
            Key::Bottom { extend } => {
                buffer.move_to_end(extend);
                false
            }
            Key::Collapse => {
                let cursor = buffer.cursor;
                buffer.select_to(cursor, false);
                false
            }
            Key::SelectAll => {
                buffer.select_all();
                false
            }
            Key::Copy => {
                let selected = buffer.selected();
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
                }
                false
            }
            Key::Cut => match buffer.cut() {
                Some(cut) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(cut));
                    true
                }
                None => false,
            },
            Key::Paste => match cx.read_from_clipboard().and_then(|item| item.text()) {
                Some(text) => {
                    self.buffer.insert(&text);
                    true
                }
                None => false,
            },
            Key::Backspace { word } => {
                buffer.delete_backward(word);
                self.backspaced();
                true
            }
            Key::Delete { word } => {
                buffer.delete_forward(word);
                true
            }
            Key::DeleteToLineStart => {
                buffer.delete_to_line_start();
                true
            }
            Key::Newline => {
                buffer.newline();
                true
            }
            Key::Indent => {
                buffer.indent();
                true
            }
            Key::Outdent => {
                buffer.outdent();
                true
            }
            Key::Undo => buffer.undo(),
            Key::Redo => buffer.redo(),
            Key::Save => {
                self.save_or_format(cx);
                return true;
            }
            Key::Definition => {
                let offset = buffer.cursor;
                if self.assist.served {
                    cx.emit(super::LspAsk::Definition { offset });
                }
                return true;
            }
            Key::Complete => {
                let offset = buffer.cursor;
                if self.assist.served {
                    cx.emit(super::LspAsk::Complete { offset });
                }
                return true;
            }
            Key::Format => {
                if self.assist.formats {
                    cx.emit(super::LspAsk::Format { save: false });
                }
                return true;
            }
            Key::ToggleComment => match super::super::comment::prefix(&self.name) {
                Some(prefix) => {
                    buffer.toggle_comment(prefix);
                    true
                }
                None => false,
            },
            Key::MoveLines { up } => buffer.move_lines(up),
            Key::DuplicateLines => {
                buffer.duplicate_lines();
                true
            }
            Key::DeleteLines => {
                buffer.delete_lines();
                true
            }
            Key::FindNext { back } => {
                self.step_find(back, cx);
                return true;
            }
            // Opened by `key_down`, which has the window to focus the bar.
            Key::Find | Key::GoToLine => return false,
        };
        if edits {
            self.edited(cx);
        } else {
            self.reveal = true;
            cx.notify();
        }
        true
    }
}
