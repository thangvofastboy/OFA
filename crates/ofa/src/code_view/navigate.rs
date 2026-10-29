//! Where the code tabs have been: each jump to a definition, a reference,
//! a blamed line or a file from the pickers remembers the place it left,
//! so Back and Forward step through them as an IDE's navigation history
//! does; and the files opened most recently, newest first, for the Recent
//! Files picker. Both are this window's, kept for the session.
use crate::{HerdrWindow, editor::EditorTarget};
use gpui::{Context, Window};
use std::{collections::VecDeque, path::PathBuf};

/// Places remembered each way, and recent files kept.
const MAX_PLACES: usize = 100;
const MAX_RECENT: usize = 50;

/// What an editor asks that only the window can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowAsk {
    Back,
    Forward,
    RecentFiles,
    Debug(crate::dap::DebugKey),
    /// The breakpoint on this 1-based line of the tab's file, on or off.
    Breakpoint(u32),
}

#[derive(Debug, Default)]
pub(crate) struct History {
    back: Vec<EditorTarget>,
    forward: Vec<EditorTarget>,
    recent: VecDeque<PathBuf>,
}

impl History {
    /// Remembers that `left` was left for somewhere else.
    pub(crate) fn left(&mut self, left: EditorTarget) {
        if self.back.last() != Some(&left) {
            self.back.push(left);
        }
        if self.back.len() > MAX_PLACES {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    /// The place to go back (or forward) to from `here`, which is
    /// remembered the other way.
    pub(crate) fn step(&mut self, back: bool, here: Option<EditorTarget>) -> Option<EditorTarget> {
        let (from, to) = match back {
            true => (&mut self.back, &mut self.forward),
            false => (&mut self.forward, &mut self.back),
        };
        let target = from.pop()?;
        to.extend(here);
        if to.len() > MAX_PLACES {
            to.remove(0);
        }
        Some(target)
    }

    /// `path` was opened: it is the most recent file.
    pub(crate) fn opened(&mut self, path: PathBuf) {
        self.recent.retain(|known| *known != path);
        self.recent.push_front(path);
        self.recent.truncate(MAX_RECENT);
    }

    /// The files opened, newest first.
    pub(crate) fn recent(&self) -> impl Iterator<Item = &PathBuf> {
        self.recent.iter()
    }
}

impl HerdrWindow {
    /// The focused code tab's file and caret line.
    fn code_place(&self, window: &Window, cx: &gpui::App) -> Option<EditorTarget> {
        self.code_views
            .values()
            .find(|view| view.focus.contains_focused(window, cx) || view.focus.is_focused(window))
            .map(|view| {
                let editor = view.editor.read(cx);
                EditorTarget {
                    path: editor.path().to_owned(),
                    line: Some(editor.caret_line()),
                }
            })
    }

    /// Opens `target`, remembering where the focused code tab was so Back
    /// returns there.
    pub(crate) fn jump_to(
        &mut self,
        target: &EditorTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(here) = self.code_place(window, cx)
            && here != *target
        {
            self.ide.history.left(here);
        }
        self.open_code_view(target, window, cx);
    }

    /// Back or Forward through the places jumped from.
    pub(crate) fn navigate_code(
        &mut self,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = self.code_place(window, cx);
        if let Some(target) = self.ide.history.step(back, here) {
            self.open_code_view(&target, window, cx);
        }
    }

    /// Does what the editors asked since the last tick.
    pub(crate) fn answer_editor_asks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.ide.pending_open.take() {
            self.jump_to(&target, window, cx);
        }
        let asks: Vec<(PathBuf, WindowAsk)> = self
            .code_views
            .values_mut()
            // Runs every tick: only a tab that asked has its path copied.
            .filter(|view| !view.window_asks.is_empty())
            .flat_map(|view| {
                let path = view.editor.read(cx).path().to_owned();
                std::mem::take(&mut view.window_asks)
                    .into_iter()
                    .map(move |ask| (path.clone(), ask))
            })
            .collect();
        for (path, ask) in asks {
            match ask {
                WindowAsk::Back => self.navigate_code(true, window, cx),
                WindowAsk::Forward => self.navigate_code(false, window, cx),
                WindowAsk::RecentFiles => {
                    self.open_code_search(crate::code_search::Mode::Recent, window, cx);
                }
                WindowAsk::Debug(key) => {
                    self.ide.debug_file = Some(path.clone());
                    self.debug_key(key, &path, cx);
                }
                WindowAsk::Breakpoint(line) => self.toggle_breakpoint(&path, line, cx),
            }
        }
    }
}

#[cfg(test)]
mod tests;
