//! The window's side of debugging: starting a session for the focused code
//! tab's file, the keys that drive it (F5 starts or continues, Shift-F5
//! stops, F10 steps over, F11 into, Shift-F11 out), breakpoints toggled in
//! the gutter, the stopped line shown in its code tab, and the panel under
//! the code with the controls, the stack, the variables and the output.
use super::{
    connection::Connection,
    launch,
    session::{Effect, Phase, Session},
};
use crate::{HerdrWindow, editor::EditorTarget, fonts::StyledFont, i18n::tr, window::Flash};
use gpui::{prelude::*, *};
use std::path::{Path, PathBuf};

/// Output lines the panel shows, the newest last.
const SHOWN_OUTPUT: usize = 200;

/// A debugging key, as the editor reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DebugKey {
    StartOrContinue,
    Stop,
    StepOver,
    StepIn,
    StepOut,
}

impl HerdrWindow {
    /// Does what a debugging key asks, for the code tab showing `file`.
    pub(crate) fn debug_key(&mut self, key: DebugKey, file: &Path, cx: &mut Context<Self>) {
        let Some(session) = &mut self.ide.debugger.session else {
            if key == DebugKey::StartOrContinue {
                self.start_debugging(file, cx);
            }
            return;
        };
        match key {
            DebugKey::StartOrContinue => session.control("continue"),
            DebugKey::Stop => session.stop(),
            DebugKey::StepOver => session.control("next"),
            DebugKey::StepIn => session.control("stepIn"),
            DebugKey::StepOut => session.control("stepOut"),
        }
        cx.notify();
    }

    /// Starts debugging `file`, as the project's `launch.json` or the file
    /// itself says, off the UI thread.
    fn start_debugging(&mut self, file: &Path, cx: &mut Context<Self>) {
        let root = self
            .ide_root()
            .or_else(|| file.parent().map(Path::to_owned))
            .unwrap_or_default();
        let file = file.to_owned();
        self.ide.debugger.output.clear();
        self.ide.debugger.error = None;
        let start = cx.background_executor().spawn(async move {
            let launch = launch::find(&root, &file)?;
            let args: Vec<String> = launch
                .adapter
                .args
                .iter()
                .map(|arg| (*arg).to_owned())
                .collect();
            let connection = Connection::spawn(launch.adapter.command, &args, &root)?;
            Session::start(connection, launch)
        });
        cx.spawn(async move |this, cx| {
            let started = start.await;
            let _ = this.update(cx, |this, cx| {
                match started {
                    Ok(session) => {
                        let name = session.name().to_owned();
                        this.ide.debugger.session = Some(session);
                        this.show_flash(
                            Flash::success(crate::i18n::trf("Debugging {}", &[&name])),
                            cx,
                        );
                    }
                    Err(error) => {
                        let error = crate::Error::from(error).to_string();
                        this.ide.debugger.error = Some(error.clone());
                        this.show_flash(Flash::warning(error), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Turns the breakpoint on 1-based `line` of `file` on or off, and shows
    /// the file's breakpoints in its code tabs.
    pub(crate) fn toggle_breakpoint(&mut self, file: &Path, line: u32, cx: &mut Context<Self>) {
        self.ide.debugger.toggle(file, line);
        self.show_breakpoints(file, cx);
    }

    fn show_breakpoints(&mut self, file: &Path, cx: &mut Context<Self>) {
        let lines = self.ide.debugger.lines_of(file);
        for view in self.code_views.values() {
            if view.editor.read(cx).path() == file {
                view.editor
                    .update(cx, |editor, cx| editor.set_breakpoints(&lines, cx));
            }
        }
    }

    /// Runs every window tick: handles what the adapter sent, and shows the
    /// line the program stopped on.
    pub(crate) fn poll_debugger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ide.debugger.session.is_none() {
            return;
        }
        let effects = self.ide.debugger.poll();
        if effects.is_empty() {
            return;
        }
        for effect in effects {
            match effect {
                Effect::Show { path, line } => {
                    let target = EditorTarget {
                        path: path.clone(),
                        line: Some(line),
                    };
                    self.open_code_view(&target, window, cx);
                    self.show_breakpoints(&path, cx);
                    self.show_exec_line(Some((&path, line)), cx);
                }
                Effect::Resumed => self.show_exec_line(None, cx),
            }
        }
        cx.notify();
    }

    fn show_exec_line(&mut self, at: Option<(&PathBuf, u32)>, cx: &mut Context<Self>) {
        for view in self.code_views.values() {
            let line = at
                .filter(|(path, _)| view.editor.read(cx).path() == path.as_path())
                .map(|(_, line)| line);
            view.editor
                .update(cx, |editor, cx| editor.set_exec_line(line, cx));
        }
    }

    /// The debug panel under the code, while a session runs or its output
    /// is kept.
    pub(crate) fn render_debug_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let debugger = &self.ide.debugger;
        if debugger.session.is_none() && debugger.output.is_empty() && debugger.error.is_none() {
            return None;
        }
        let theme = &self.theme;
        let status = match debugger.session.as_ref().map(|session| &session.phase) {
            None => tr("Not running").to_owned(),
            Some(Phase::Starting) => tr("Starting\u{2026}").to_owned(),
            Some(Phase::Running) => tr("Running").to_owned(),
            Some(Phase::Stopped { reason, .. }) => crate::i18n::trf("Paused ({})", &[reason]),
            Some(Phase::Ended) => tr("Ended").to_owned(),
        };
        let stopped = matches!(
            debugger.session.as_ref().map(|session| &session.phase),
            Some(Phase::Stopped { .. })
        );
        let running = debugger.session.is_some();
        let button = |id: &'static str, label: &'static str, key: DebugKey, enabled: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px_2()
                .rounded(px(crate::config::corners::small()))
                .when(!enabled, |button| button.opacity(0.4))
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(|button| button.bg(rgb(theme.active)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let file = this.ide.debug_file.clone().unwrap_or_default();
                            this.debug_key(key, &file, cx);
                        }))
                })
                .child(label)
        };
        let frames = debugger
            .session
            .as_ref()
            .map(|session| session.frames.clone())
            .unwrap_or_default();
        let variables = debugger
            .session
            .as_ref()
            .map(|session| session.variables.clone())
            .unwrap_or_default();
        let output: Vec<String> = debugger
            .output
            .iter()
            .rev()
            .take(SHOWN_OUTPUT)
            .rev()
            .cloned()
            .collect();
        let column = |id: &'static str| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .h(px(180.))
                .overflow_y_scroll()
                .px(px(8.))
                .flex()
                .flex_col()
        };
        Some(
            div()
                .debug_selector(|| "code-debug".into())
                .flex_none()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(rgb(theme.active))
                .text_size(px(self.config.ui.size))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .text_color(rgb(theme.muted))
                                .child(debugger.error.clone().unwrap_or(status)),
                        )
                        .child(button(
                            "debug-continue",
                            tr("Continue"),
                            DebugKey::StartOrContinue,
                            !running || stopped,
                        ))
                        .child(button(
                            "debug-over",
                            tr("Step Over"),
                            DebugKey::StepOver,
                            stopped,
                        ))
                        .child(button(
                            "debug-in",
                            tr("Step Into"),
                            DebugKey::StepIn,
                            stopped,
                        ))
                        .child(button(
                            "debug-out",
                            tr("Step Out"),
                            DebugKey::StepOut,
                            stopped,
                        ))
                        .child(button("debug-stop", tr("Stop"), DebugKey::Stop, running)),
                )
                .child(
                    div()
                        .flex()
                        .child(
                            column("debug-frames").children(frames.into_iter().enumerate().map(
                                |(index, frame)| {
                                    let label = match &frame.path {
                                        Some(path) => format!(
                                            "{}  {}:{}",
                                            frame.name,
                                            path.file_name()
                                                .map(|name| name.to_string_lossy())
                                                .unwrap_or_default(),
                                            frame.line
                                        ),
                                        None => frame.name.clone(),
                                    };
                                    div()
                                        .id(("debug-frame", index))
                                        .truncate()
                                        .cursor_pointer()
                                        .hover(|row| row.bg(rgb(theme.active)))
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if let Some(session) = &mut this.ide.debugger.session {
                                                session.inspect(frame.id);
                                            }
                                            if let Some(path) = frame.path.clone() {
                                                let target = EditorTarget {
                                                    path,
                                                    line: Some(frame.line),
                                                };
                                                this.open_code_view(&target, window, cx);
                                            }
                                        }))
                                },
                            )),
                        )
                        .child(
                            column("debug-variables")
                                .border_l_1()
                                .border_color(rgb(theme.active))
                                .children(variables.into_iter().map(|variable| {
                                    div()
                                        .flex()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .flex_none()
                                                .text_color(rgb(theme.ink(theme.palette[4])))
                                                .child(variable.name),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .child(variable.value),
                                        )
                                })),
                        )
                        .child(
                            column("debug-output")
                                .border_l_1()
                                .border_color(rgb(theme.active))
                                .text_font(&self.config.terminal)
                                .children(
                                    output
                                        .into_iter()
                                        .map(|line| div().whitespace_nowrap().child(line)),
                                ),
                        ),
                ),
        )
    }
}
