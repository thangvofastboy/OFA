//! The editor's keys. Text itself arrives through the input method (see
//! `paint`), so letters typed with Telex, VNI, or any other IME compose
//! there; this handles movement, deletion, and commands. Shortcuts follow
//! the platform: Cmd on macOS, Ctrl elsewhere, with Option or Ctrl for word
//! moves.
use super::CodeEditor;
use crate::code_view::buffer::Buffer;
use gpui::{ClipboardItem, Context, KeyDownEvent, Modifiers, Window};

/// What a key asks of the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Left {
        extend: bool,
        word: bool,
    },
    Right {
        extend: bool,
        word: bool,
    },
    Up {
        extend: bool,
    },
    Down {
        extend: bool,
    },
    Home {
        extend: bool,
    },
    End {
        extend: bool,
    },
    Top {
        extend: bool,
    },
    Bottom {
        extend: bool,
    },
    PageUp {
        extend: bool,
    },
    PageDown {
        extend: bool,
    },
    Backspace {
        word: bool,
    },
    Delete {
        word: bool,
    },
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
    MoveLines {
        up: bool,
    },
    DuplicateLines,
    DeleteLines,
    Find,
    FindNext {
        back: bool,
    },
    GoToLine,
    Definition,
    Complete,
    Format,
    /// Cmd-D or Ctrl-D: the next match of the selection gets a caret.
    AddNextMatch,
    /// A caret on the line above or below.
    AddCaret {
        down: bool,
    },
    References,
    Rename,
    CodeActions,
    Signature,
    Back,
    Forward,
    RecentFiles,
    /// Cmd or Ctrl with `=`, `-` or `0`: the text larger, smaller, or as set.
    Zoom(i8),
    Fold,
    Unfold,
    ToggleWrap,
    Debug(crate::dap::DebugKey),
}

impl Key {
    /// Whether the key acts at every caret; the rest leave only the first.
    fn at_every_caret(self) -> bool {
        matches!(
            self,
            Self::Left { .. }
                | Self::Right { .. }
                | Self::Up { .. }
                | Self::Down { .. }
                | Self::Home { .. }
                | Self::End { .. }
                | Self::Backspace { .. }
                | Self::Delete { .. }
                | Self::Newline
                | Self::Indent
                | Self::Outdent
                | Self::Copy
                | Self::Cut
                | Self::Paste
                | Self::AddNextMatch
                | Self::AddCaret { .. }
        )
    }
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
    // Ctrl-Space completes on every platform, as in VS Code, and with
    // Shift shows the signature of the call.
    if key == "space" && modifiers.control && !modifiers.platform && !modifiers.alt {
        return Some(if extend {
            Key::Signature
        } else {
            Key::Complete
        });
    }
    // Alt with Up or Down moves lines, and with Shift copies them; Alt on
    // macOS still moves by words sideways. Shift-Alt-F formats.
    if modifiers.alt && !modifiers.platform && !modifiers.control {
        match key {
            "f" if extend => return Some(Key::Format),
            "z" if !extend => return Some(Key::ToggleWrap),
            "up" | "down" if extend => return Some(Key::DuplicateLines),
            "up" | "down" => return Some(Key::MoveLines { up: key == "up" }),
            _ => {}
        }
    }
    // Cmd-Alt or Ctrl-Alt with Up or Down adds a caret there.
    let caret_keys = if mac {
        modifiers.platform && modifiers.alt && !modifiers.control
    } else {
        modifiers.control && modifiers.alt && !modifiers.platform
    };
    // Fold and unfold: Cmd-Alt-[ and ] on macOS, Ctrl-Shift-[ and ] elsewhere.
    let fold_keys = if mac {
        caret_keys
    } else {
        modifiers.control && extend && !modifiers.alt && !modifiers.platform
    };
    if fold_keys {
        match key {
            "[" | "{" => return Some(Key::Fold),
            "]" | "}" => return Some(Key::Unfold),
            _ => {}
        }
    }
    if caret_keys && !extend && matches!(key, "up" | "down") {
        return Some(Key::AddCaret {
            down: key == "down",
        });
    }
    // Back and Forward as PhpStorm binds them: Cmd-[ and Cmd-] on macOS,
    // Ctrl-Alt-Left and Right elsewhere.
    if !mac && caret_keys && !extend && matches!(key, "left" | "right") {
        return Some(if key == "left" {
            Key::Back
        } else {
            Key::Forward
        });
    }
    if primary(modifiers) {
        return Some(match (key, modifiers.shift) {
            ("d", false) => Key::AddNextMatch,
            ("e", false) => Key::RecentFiles,
            ("[", false) if mac => Key::Back,
            ("]", false) if mac => Key::Forward,
            ("=" | "+", _) => Key::Zoom(1),
            ("-", false) => Key::Zoom(-1),
            ("0", false) => Key::Zoom(0),
            (".", false) => Key::CodeActions,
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
        "f5" => Key::Debug(match extend {
            true => crate::dap::DebugKey::Stop,
            false => crate::dap::DebugKey::StartOrContinue,
        }),
        "f10" if !extend => Key::Debug(crate::dap::DebugKey::StepOver),
        "f11" => Key::Debug(match extend {
            true => crate::dap::DebugKey::StepOut,
            false => crate::dap::DebugKey::StepIn,
        }),
        "f12" if !extend => Key::Definition,
        "f12" => Key::References,
        "f2" if !extend => Key::Rename,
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
        if bare && self.help_key(&keystroke.key, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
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
        if !key.at_every_caret() {
            self.buffer.clear_carets();
        }
        let pairs = self.assist.auto_close;
        let buffer = &mut self.buffer;
        let page = isize::try_from(self.painted.rows.max(2) - 1).unwrap_or(1);
        let edits = match key {
            Key::Left { extend, word } => {
                buffer.at_each_caret(|buffer| buffer.move_left(extend, word));
                false
            }
            Key::Right { extend, word } => {
                buffer.at_each_caret(|buffer| buffer.move_right(extend, word));
                false
            }
            Key::Up { extend } => {
                buffer.at_each_caret(|buffer| buffer.move_rows(-1, extend));
                false
            }
            Key::Down { extend } => {
                buffer.at_each_caret(|buffer| buffer.move_rows(1, extend));
                false
            }
            Key::AddNextMatch => {
                buffer.add_next_match();
                false
            }
            Key::AddCaret { down } => {
                buffer.add_caret_vertically(down);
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
                buffer.at_each_caret(|buffer| buffer.move_home(extend));
                false
            }
            Key::End { extend } => {
                buffer.at_each_caret(|buffer| buffer.move_end(extend));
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
                let selected = buffer.selected_everywhere();
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected));
                }
                false
            }
            Key::Cut if buffer.has_carets() => {
                let selected = buffer.selected_everywhere();
                if selected.is_empty() {
                    return true;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(selected));
                buffer.at_each_caret(|buffer| {
                    let _ = buffer.cut();
                });
                true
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
                    self.buffer.at_each_caret(|buffer| buffer.insert(&text));
                    true
                }
                None => false,
            },
            Key::Backspace { word } => {
                buffer.at_each_caret(|buffer| {
                    if word || !pairs || !buffer.delete_pair() {
                        buffer.delete_backward(word);
                    }
                });
                self.backspaced();
                true
            }
            Key::Delete { word } => {
                buffer.at_each_caret(|buffer| buffer.delete_forward(word));
                true
            }
            Key::DeleteToLineStart => {
                buffer.delete_to_line_start();
                true
            }
            Key::Newline => {
                self.help = Default::default();
                let buffer = &mut self.buffer;
                buffer.at_each_caret(Buffer::newline);
                true
            }
            Key::Indent => {
                buffer.at_each_caret(Buffer::indent);
                true
            }
            Key::Outdent => {
                buffer.at_each_caret(Buffer::outdent);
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
            Key::Back | Key::Forward | Key::RecentFiles | Key::Debug(_) => {
                use crate::code_view::navigate::WindowAsk;
                cx.emit(match key {
                    Key::Back => WindowAsk::Back,
                    Key::Forward => WindowAsk::Forward,
                    Key::Debug(debug) => WindowAsk::Debug(debug),
                    _ => WindowAsk::RecentFiles,
                });
                return true;
            }
            Key::Zoom(step) => {
                self.zoom(step, cx);
                return true;
            }
            Key::Fold | Key::Unfold => {
                let line = buffer.row_of(buffer.cursor);
                match key {
                    Key::Fold => self.folds.fold_around(&self.buffer, line),
                    _ => {
                        if !self.folds.toggle_if_folded(line) {
                            self.folds.unfold_around(&self.buffer, line);
                        }
                    }
                }
                cx.notify();
                return true;
            }
            Key::ToggleWrap => {
                self.wrap = !self.wrap;
                self.scroll.x = gpui::px(0.);
                cx.notify();
                return true;
            }
            Key::References | Key::Rename | Key::Signature | Key::CodeActions => {
                let offset = buffer.cursor;
                let selection = buffer.selection();
                if self.assist.served {
                    cx.emit(match key {
                        Key::References => super::LspAsk::References { offset },
                        Key::Rename => super::LspAsk::Rename { offset },
                        Key::Signature => super::LspAsk::Signature { offset },
                        _ => super::LspAsk::CodeActions {
                            start: selection.start,
                            end: selection.end,
                        },
                    });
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
