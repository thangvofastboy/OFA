//! A code tab's editor: the file read into a [`Buffer`], edited with the
//! keyboard, the mouse, and the platform's input method, and written back
//! with Save. Reading, colouring, saving, and watching the file run on the
//! background executor; drawing only reads what they produced.
//!
//! Agents change files while you look at them, so the file is checked every
//! two seconds. A change on disk is taken at once while nothing is unsaved;
//! otherwise the editor says so and keeps your text until you reload or
//! save over it.

mod annotate;
mod assist;
mod blame_hover;
mod changes_ui;
mod draw;
mod find;
mod fold;
mod keys;
mod layout;
mod lsp_ui;
mod paint;
mod status;

pub(crate) use annotate::OpenCommit;
pub(crate) use assist::LspAsk;

use super::buffer::Buffer;
use crate::{
    code_index,
    config::{FontConfig, Theme},
    review::highlight::{self, Span},
};
use gpui::{prelude::*, *};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

/// Lines coloured at most; the rest of a longer file draws plain.
const MAX_COLOURED_LINES: usize = 20_000;
/// How often the file is checked for changes made elsewhere.
const WATCH: Duration = Duration::from_secs(2);
/// The sizes zooming keeps the text within.
const MIN_FONT: f32 = 6.;
const MAX_FONT: f32 = 48.;
/// How long typing pauses before the text is coloured again.
const RECOLOUR: Duration = Duration::from_millis(150);

/// Something the tab's header shows changed: unsaved, saved, or a failure.
pub(crate) struct Changed;

impl EventEmitter<Changed> for CodeEditor {}

impl EventEmitter<crate::code_view::navigate::WindowAsk> for CodeEditor {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Loading,
    Ready,
    Failed(String),
}

/// What the file on disk was when last read or written, to notice another
/// program writing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            modified: metadata.modified().ok(),
            len: metadata.len(),
        })
    }
}

pub(crate) struct CodeEditor {
    pub(crate) focus: FocusHandle,
    path: PathBuf,
    name: String,
    pub(crate) state: State,
    pub(super) buffer: Buffer,
    /// Each line's colours, and the buffer revision they were worked out for.
    spans: Arc<Vec<Vec<Span>>>,
    coloured: Option<u64>,
    colouring: Option<Task<()>>,
    font: FontConfig,
    theme: Theme,
    /// How far the text is scrolled, right and down, never negative.
    scroll: Point<Pixels>,
    /// Bring the caret into view on the next paint.
    reveal: bool,
    selecting: bool,
    painted: paint::Painted,
    stamp: Option<Stamp>,
    /// The file changed on disk while the buffer had unsaved changes.
    pub(crate) conflict: bool,
    saving: bool,
    /// Why the last save failed, until the next one.
    pub(crate) save_error: Option<String>,
    /// The newest read; an older one's result is dropped.
    load: u64,
    /// The 1-based line to show once the file is read.
    pending_line: Option<u32>,
    /// The Find or Go to Line bar, while it is open.
    find: Option<find::Bar>,
    /// What the file's language server adds, and the save settings.
    assist: assist::Assist,
    /// Who last changed each line, while blame is on.
    blaming: annotate::Blaming,
    /// The blame the pointer rests on, and the commit messages read for it.
    blame_hover: Option<blame_hover::Hover>,
    messages: blame_hover::Messages,
    /// The server's documentation, signature and code actions shown.
    help: lsp_ui::Help,
    /// Points added to the font size by zooming this tab.
    zoom: f32,
    /// Whether Ctrl and the wheel zoom, and the motion toward the next step.
    wheel_zoom: (bool, crate::wheel_zoom::WheelZoom),
    /// The blocks folded, the rows drawn, and whether long lines wrap.
    folds: fold::Folds,
    layout: layout::Layout,
    wrap: bool,
    /// The wrap the settings last asked for, so Alt-Z holds until they change.
    wrap_setting: Option<bool>,
    /// What the text changed since the last commit, for the gutter.
    changes: changes_ui::Changes,
    /// The debugger's breakpoints in this file, and the line it stopped
    /// on, both 1-based.
    breakpoints: std::collections::BTreeSet<u32>,
    exec_line: Option<u32>,
    /// The language the text is coloured as, once known.
    language: Option<&'static str>,
    _watch: Task<()>,
}

impl CodeEditor {
    pub(crate) fn new(path: PathBuf, line: Option<u32>, cx: &mut Context<Self>) -> Self {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH).await;
                // Nobody sees the file change while the app is behind others.
                if !crate::power::foreground() {
                    continue;
                }
                let checked = this.update(cx, |this, cx| {
                    this.check_disk(cx);
                    this.refresh_blame(cx);
                });
                if checked.is_err() {
                    return;
                }
            }
        });
        let mut editor = Self {
            focus: cx.focus_handle(),
            path,
            name,
            state: State::Loading,
            buffer: Buffer::new(""),
            spans: Arc::default(),
            coloured: None,
            colouring: None,
            font: crate::config::Config::default().terminal,
            theme: Theme::default(),
            scroll: Point::default(),
            reveal: false,
            selecting: false,
            painted: paint::Painted::default(),
            stamp: None,
            conflict: false,
            saving: false,
            save_error: None,
            load: 0,
            pending_line: line,
            find: None,
            assist: assist::Assist::default(),
            blaming: annotate::Blaming::default(),
            blame_hover: None,
            messages: blame_hover::Messages::default(),
            help: lsp_ui::Help::default(),
            zoom: 0.,
            wheel_zoom: (true, Default::default()),
            folds: fold::Folds::default(),
            layout: layout::Layout::default(),
            wrap: false,
            wrap_setting: None,
            changes: changes_ui::Changes::default(),
            breakpoints: Default::default(),
            exec_line: None,
            language: None,
            _watch: watch,
        };
        editor.read(true, cx);
        editor
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Types `text` at the caret, as the input method would.
    #[cfg(test)]
    pub(crate) fn insert_for_test(&mut self, text: &str, cx: &mut Context<Self>) {
        self.buffer.insert(text);
        self.edited(cx);
    }

    /// The file's name, which picks its language.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Bumped by every change to the text.
    pub(crate) fn revision(&self) -> u64 {
        self.buffer.revision
    }

    /// The indentation a format should keep: its width and whether it is
    /// spaces.
    pub(crate) fn indent_style(&self) -> (usize, bool) {
        self.buffer.indent_style()
    }

    /// The language server's part, as the window found it: whether one
    /// serves this file, whether it formats, and what triggers completion.
    pub(crate) fn set_server(&mut self, served: bool, formats: bool, triggers: &[String]) {
        self.assist.served = served;
        self.assist.formats = formats;
        if self.assist.triggers != triggers {
            self.assist.triggers = triggers.to_vec();
        }
    }

    /// The `[code]` settings that change how the editor saves.
    pub(crate) fn set_saving(&mut self, code: &crate::config::Code) {
        self.assist.format_on_save = code.format_on_save;
        self.assist.auto_save = code.auto_save;
        self.assist.auto_close = code.auto_close_brackets;
        if self.wrap_setting != Some(code.word_wrap) {
            self.wrap_setting = Some(code.word_wrap);
            self.wrap = code.word_wrap;
        }
    }

    /// `[input] ctrl_scroll_zoom`.
    pub(crate) fn set_wheel_zoom(&mut self, enabled: bool) {
        self.wheel_zoom.0 = enabled;
    }

    pub(crate) fn set_breakpoints(
        &mut self,
        lines: &std::collections::BTreeSet<u32>,
        cx: &mut Context<Self>,
    ) {
        if &self.breakpoints != lines {
            self.breakpoints = lines.clone();
            cx.notify();
        }
    }

    /// The line the debugger stopped on, 1-based, or none.
    pub(crate) fn set_exec_line(&mut self, line: Option<u32>, cx: &mut Context<Self>) {
        if self.exec_line != line {
            self.exec_line = line;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn breakpoints(&self) -> &std::collections::BTreeSet<u32> {
        &self.breakpoints
    }

    /// The rows drawn, the font size, and where the line numbers and rows
    /// are, for tests.
    #[cfg(test)]
    pub(crate) fn drawn_rows(&self) -> usize {
        self.layout.len()
    }

    /// The text's size, zoom included.
    pub(crate) fn font_size(&self) -> f32 {
        self.font.size
    }

    /// The middle of the row where source `offset` is drawn, on the window.
    #[cfg(test)]
    pub(crate) fn drawn_at(&self, offset: usize) -> Option<Point<Pixels>> {
        let at = self.point_of(offset)?;
        Some(point(at.x + px(1.), at.y + self.painted.line_height / 2.))
    }

    #[cfg(test)]
    pub(crate) fn number_zone_x(&self) -> Option<Pixels> {
        let zone = self.painted.number_zone.as_ref()?;
        Some((zone.start + zone.end) / 2.)
    }

    #[cfg(test)]
    pub(crate) fn row_height(&self) -> f32 {
        f32::from(self.painted.line_height)
    }

    /// The 0-based lines beginning the blocks that hold line `line`, and
    /// `line` itself, for the breadcrumbs.
    pub(crate) fn blocks_holding(&self, line: usize) -> Vec<usize> {
        let mut starts = fold::holding(&self.buffer, line);
        starts.push(line);
        starts
    }

    pub(crate) fn text(&self) -> &str {
        self.buffer.text()
    }

    /// The selected text, empty with no selection.
    pub(crate) fn selected(&self) -> &str {
        self.buffer.selected()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.saving
    }

    /// The 1-based line the caret is on.
    pub(crate) fn caret_line(&self) -> u32 {
        u32::try_from(self.buffer.row_of(self.buffer.cursor) + 1).unwrap_or(u32::MAX)
    }

    pub(crate) fn set_appearance(
        &mut self,
        font: &FontConfig,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) {
        let mut font = font.clone();
        font.size = (font.size + self.zoom).clamp(MIN_FONT, MAX_FONT);
        if self.font == font && &self.theme == theme {
            return;
        }
        self.font = font;
        self.theme = theme.clone();
        cx.notify();
    }

    /// The text a point larger (`1`), smaller (`-1`), or back to the size
    /// set (`0`), for this tab.
    pub(super) fn zoom(&mut self, step: i8, cx: &mut Context<Self>) {
        let before = self.zoom;
        self.zoom = match step {
            0 => 0.,
            step => self.zoom + f32::from(step),
        };
        let size = (self.font.size - before + self.zoom).clamp(MIN_FONT, MAX_FONT);
        self.zoom += size - (self.font.size - before + self.zoom);
        self.font.size = size;
        cx.notify();
    }

    /// Puts the caret at the start of 1-based `line` and brings it into
    /// view, now or once the file is read.
    pub(crate) fn go_to(&mut self, line: u32, cx: &mut Context<Self>) {
        if self.state != State::Ready {
            self.pending_line = Some(line);
            return;
        }
        let row = usize::try_from(line.saturating_sub(1)).unwrap_or(0);
        let row = row.min(self.buffer.line_count() - 1);
        let offset = self.buffer.offset_at(row, 0);
        self.buffer.select_to(offset, false);
        self.painted.center = true;
        self.reveal = true;
        cx.notify();
    }

    /// Reads the file off the UI thread. A `forced` read, which the user
    /// asked for, replaces the text; one the disk watch started keeps any
    /// typing made while it ran, and reports the change instead.
    fn read(&mut self, forced: bool, cx: &mut Context<Self>) {
        self.load += 1;
        let load = self.load;
        let revision = (!forced).then_some(self.buffer.revision);
        let path = self.path.clone();
        let read = cx.background_executor().spawn(async move {
            let stamp = Stamp::of(&path);
            code_index::read_source(&path).map(|text| (text, stamp))
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| this.was_read(load, revision, read, cx));
        })
        .detach();
    }

    fn was_read(
        &mut self,
        load: u64,
        revision: Option<u64>,
        read: Option<(String, Option<Stamp>)>,
        cx: &mut Context<Self>,
    ) {
        if load != self.load {
            return;
        }
        let Some((text, stamp)) = read else {
            if self.state == State::Loading {
                self.state =
                    State::Failed(crate::Error::CodeView(super::Error::Unreadable).to_string());
            } else {
                // The file is gone or no longer text: say so, so Save does
                // not quietly write the old text over what is there now.
                self.conflict = true;
            }
            cx.emit(Changed);
            cx.notify();
            return;
        };
        // Typed into while the disk watch's read ran: keep the typing.
        if revision.is_some_and(|revision| revision != self.buffer.revision) {
            self.conflict = true;
            cx.emit(Changed);
            cx.notify();
            return;
        }
        if self.state == State::Ready {
            self.buffer.reload(&text);
        } else {
            self.buffer = Buffer::new(&text);
        }
        self.state = State::Ready;
        self.stamp = stamp;
        self.conflict = false;
        if let Some(line) = self.pending_line.take() {
            self.go_to(line, cx);
        }
        self.recolour(Duration::ZERO, cx);
        // The file read is a new one to blame, when blame is wanted.
        self.refresh_blame(cx);
        self.refresh_base(cx);
        cx.emit(Changed);
        cx.notify();
    }

    /// Takes the file as it is on disk now, dropping unsaved changes.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.read(true, cx);
    }

    /// Reads the file again, then puts the caret on 1-based `line`: the
    /// line is of the new text, as the index that found it was.
    pub(crate) fn reload_at(&mut self, line: Option<u32>, cx: &mut Context<Self>) {
        if line.is_some() {
            self.pending_line = line;
        }
        self.read(true, cx);
    }

    /// Notices another program changing the file: taken at once when
    /// nothing is unsaved, else reported.
    fn check_disk(&mut self, cx: &mut Context<Self>) {
        if self.state != State::Ready || self.saving {
            return;
        }
        let path = self.path.clone();
        let known = self.stamp;
        let stat = cx
            .background_executor()
            .spawn(async move { Stamp::of(&path) });
        cx.spawn(async move |this, cx| {
            let now = stat.await;
            let _ = this.update(cx, |this, cx| {
                if now == known || this.stamp != known || this.saving {
                    return;
                }
                // Deleted, or changed under unsaved typing: report it.
                if now.is_none() || this.buffer.is_dirty() {
                    if !this.conflict {
                        this.conflict = true;
                        cx.emit(Changed);
                        cx.notify();
                    }
                } else {
                    this.read(false, cx);
                }
            });
        })
        .detach();
    }

    /// Writes the text to the file off the UI thread, through a file beside
    /// it that replaces it, so a failure never leaves half a file. The
    /// file's permissions are kept.
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        if self.state != State::Ready || self.saving {
            return;
        }
        self.saving = true;
        self.save_error = None;
        // A read still on its way holds the text from before this save.
        self.load += 1;
        let text = self.buffer.text().to_owned();
        let contents = self.buffer.contents();
        let path = self.path.clone();
        let written = cx
            .background_executor()
            .spawn(async move { write(&path, contents.as_bytes()).map(|()| Stamp::of(&path)) });
        cx.spawn(async move |this, cx| {
            let written = written.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match written {
                    Ok(stamp) => {
                        this.buffer.mark_saved(text);
                        this.refresh_base(cx);
                        this.stamp = stamp;
                        this.conflict = false;
                    }
                    Err(error) => this.save_error = Some(error.to_string()),
                }
                cx.emit(Changed);
                cx.notify();
            });
        })
        .detach();
        cx.emit(Changed);
        cx.notify();
    }

    /// Colours the text again after `delay`, unless it changes first.
    fn recolour(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let revision = self.buffer.revision;
        if self.coloured == Some(revision) {
            return;
        }
        let name = self.name.clone();
        self.colouring = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            // The text is copied once typing pauses, not on every keystroke
            // that restarts the wait.
            let Ok(text) = this.update(cx, |this, _| this.buffer.text().to_owned()) else {
                return;
            };
            let (spans, language) = cx
                .background_executor()
                .spawn(async move {
                    let spans = highlight::colour_file(&name, &text, MAX_COLOURED_LINES);
                    (spans, highlight::language_name(&name))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.language = language;
                if this.buffer.revision == revision {
                    this.spans = Arc::new(spans);
                    this.coloured = Some(revision);
                    cx.notify();
                }
            });
        }));
    }

    /// Called after every change to the text.
    fn edited(&mut self, cx: &mut Context<Self>) {
        self.refresh_matches();
        self.compare_after_edit(cx);
        self.schedule_auto_save(cx);
        self.reveal = true;
        self.recolour(RECOLOUR, cx);
        cx.emit(Changed);
        cx.notify();
    }
}

/// Replaces `path`'s contents with `bytes` through a temporary file in the
/// same folder, keeping the file's permissions.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let folder = path.parent().unwrap_or(Path::new("."));
    let permissions = std::fs::metadata(path)
        .ok()
        .map(|metadata| metadata.permissions());
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    if let Some(permissions) = permissions {
        file.as_file().set_permissions(permissions)?;
    }
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

impl Focusable for CodeEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests;
