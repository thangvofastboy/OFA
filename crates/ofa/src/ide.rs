//! IDE mode: the window shown as an editor. The sidebar's place holds the
//! focused checkout's file tree, and the editor groups stack: code tabs
//! above, the workspace's terminal and its agent below. Files open as code
//! tabs, edited in place. It is this window's own presentation for the
//! session, like zen mode: the daemon and its other clients see nothing
//! change, and leaving it shows the sidebar and the groups side by side
//! again, with every tab where it was.
//!
//! The tree is Git's listing of the checkout, read off the UI thread when
//! the mode starts and again every few seconds, since agents add and
//! change files while you look.
//!
//! The explorer shows the same tree, with its right-click menu, in the
//! sidebar's place without the editor layout: the terminal keeps its groups.

mod explorer;
mod file_kind;
mod files;
mod last_commit;
mod naming;
mod projects;
mod render;
pub(crate) mod source_control;
mod tasks;

use crate::{
    HerdrWindow,
    browser::{GroupId, Pick},
    code_index,
    editor::EditorTarget,
    project_files,
};
pub(crate) use files::Error;
use gpui::{prelude::*, *};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

/// How often the tree is read again while the mode is on.
const REFRESH: Duration = Duration::from_secs(5);
/// The editor group's share of the height when the mode arranges them.
const EDITOR_SHARE: f32 = 0.65;
/// The tree's width when the sidebar has none of its own.
pub(crate) const TREE_WIDTH: f32 = 260.;

/// What the tree panel shows.
#[derive(Debug, Default)]
enum Listing {
    /// No checkout is known yet, or none holds the focused pane.
    #[default]
    Locating,
    Ready(explorer::Tree),
    Failed(String),
}

#[derive(Default)]
pub(crate) struct Ide {
    on: bool,
    /// The tree is shown without the editor layout.
    explorer: bool,
    /// The checkout the tree lists.
    root: Option<PathBuf>,
    listing: Listing,
    /// Git's listing the tree was last built from, so an unchanged one is
    /// not built again on every refresh.
    last_read: Option<project_files::Listing>,
    reading: bool,
    /// The file last opened from the tree, relative to `root`.
    selected: Option<String>,
    scroll: UniformListScrollHandle,
    /// Reads the tree again while the mode is on; dropped when it ends.
    refresh: Option<Task<()>>,
    /// The focused pane's folder the checkout was last looked for from.
    located: Option<String>,
    /// Whether the header's list of projects is open.
    picking: bool,
    /// A row's right-click menu, while it is open.
    menu: Option<naming::Menu>,
    /// The name being typed for a new or renamed file, or a delete asked.
    naming: Option<naming::Naming>,
    /// What the project leaves out of search, dimmed in the tree.
    excluded: crate::search_scope::Matcher,
    /// The tree lists only the files Git reports a change in.
    changed_only: bool,
    /// Each hovered row's last commit, for its tooltip.
    last_commits: last_commit::LastCommits,
    /// Where code tabs jumped from, and the files opened recently.
    pub(crate) history: crate::code_view::navigate::History,
    /// The files staged for the next commit, and the commit message field.
    staged: std::collections::HashSet<String>,
    commit_message: Option<Entity<crate::search_input::SearchInput>>,
    /// The project's tasks, while their list is open.
    tasks: Option<Vec<tasks::Task>>,
    /// A file a clicked terminal path asked to open in a code tab, on the
    /// next tick, which has the window to open it with.
    pub(crate) pending_open: Option<EditorTarget>,
    /// The debugger, and the file its keys were last pressed in.
    pub(crate) debugger: crate::dap::Debugger,
    pub(crate) debug_file: Option<PathBuf>,
}

impl HerdrWindow {
    /// The checkout the tree lists, if any.
    pub(crate) fn ide_root(&self) -> Option<PathBuf> {
        self.ide.root.clone()
    }

    /// Whether this window is drawn as an editor.
    pub(crate) fn ide_on(&self) -> bool {
        self.ide.on && !self.zen_layout()
    }

    /// Whether the file tree stands in the sidebar's place: IDE mode, or
    /// the explorer alone.
    pub(crate) fn tree_shown(&self) -> bool {
        (self.ide.on || self.ide.explorer) && !self.zen_layout()
    }

    /// Shows or hides the explorer: the tree in the sidebar's place, the
    /// terminal's groups left as they are.
    pub(crate) fn toggle_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ide.explorer = !self.ide.explorer;
        if self.ide.explorer {
            if self.zen_active() {
                self.toggle_zen(window, cx);
            }
            self.start_tree(cx);
        } else {
            self.stop_tree_when_hidden();
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Finds the focused checkout and keeps its tree read, unless already.
    fn start_tree(&mut self, cx: &mut Context<Self>) {
        self.locate_ide_checkout(cx);
        if self.ide.refresh.is_some() {
            return;
        }
        self.ide.refresh = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                if !crate::power::foreground() {
                    continue;
                }
                if this.update(cx, |this, cx| this.read_ide_tree(cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Stops reading the tree and closes what floats over it, once neither
    /// IDE mode nor the explorer shows it.
    fn stop_tree_when_hidden(&mut self) {
        if self.ide.on || self.ide.explorer {
            return;
        }
        self.ide.refresh = None;
        self.ide.picking = false;
        self.ide.menu = None;
        self.ide.naming = None;
    }

    /// Where the terminal sits against the code, while the window is drawn
    /// as an editor.
    pub(crate) fn ide_side(&self) -> Option<crate::config::TerminalSide> {
        self.ide_on().then_some(self.config.code.terminal)
    }

    /// Moves the terminal to the next side of the code and saves it. The
    /// window redraws at once; the save follows off the UI thread.
    pub(crate) fn move_ide_terminal(&mut self, cx: &mut Context<Self>) {
        use crate::config::{Config, preferences::Preference};
        if self.config_load.is_some() {
            return;
        }
        let side = self.config.code.terminal.next();
        self.config.code.terminal = side;
        cx.notify();
        self.save_preference(
            move || Config::save_preference(Preference::CodeTerminal(side)),
            cx,
        );
    }

    pub(crate) fn toggle_ide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ide.on {
            self.ide.on = false;
            self.stop_tree_when_hidden();
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        if self.zen_active() {
            self.toggle_zen(window, cx);
        }
        self.ide.on = true;
        self.arrange_ide_groups(window, cx);
        self.start_tree(cx);
        cx.notify();
    }

    /// Two groups, stacked: the first for code tabs, the last showing the
    /// terminal. A split the user made is kept as it is.
    fn arrange_ide_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.browser_key().is_none() {
            return;
        }
        if !self.is_split() {
            self.split_active_group(window, cx);
            let slots = self.group_slots();
            let (Some(top), Some(bottom)) = (slots.first(), slots.last()) else {
                return;
            };
            let (top, bottom) = (top.id, bottom.id);
            let terminal = match self.group_pick(top) {
                Some(pick @ Pick::Herdr(_)) => Some(pick),
                _ => self
                    .focused_herdr_tab()
                    .map(|tab| Pick::Herdr(tab.to_owned())),
            };
            if let Some(pick) = terminal {
                self.move_tab_to_group(pick, bottom, window, cx);
            }
            if let Some(layout) = self.ensure_layout() {
                layout.drag(0, EDITOR_SHARE, 1.);
            }
            self.activate_group(top, window, cx);
        }
    }

    /// The group code tabs open in while the mode is on: the top one.
    pub(crate) fn ide_editor_group(&self) -> Option<GroupId> {
        self.ide_on()
            .then(|| self.group_slots().first().map(|slot| slot.id))
            .flatten()
    }

    /// Finds the checkout holding the focused pane's folder, then lists it.
    fn locate_ide_checkout(&mut self, cx: &mut Context<Self>) {
        let cwd = self.ide_focused_cwd();
        self.ide.located.clone_from(&cwd);
        let Some(cwd) = cwd.filter(|_| !self.selected_is_remote()) else {
            self.ide.listing = Listing::Failed(crate::Error::CodeIndexRoot.to_string());
            return;
        };
        let found = cx
            .background_executor()
            .spawn(async move { code_index::checkout_root(&cwd, &AtomicBool::new(false)) });
        cx.spawn(async move |this, cx| {
            let root = found.await;
            let _ = this.update(cx, |this, cx| {
                match root {
                    Ok(root) => {
                        if this.ide.root.as_ref() != Some(&root) {
                            this.ide.listing = Listing::Locating;
                            this.ide.selected = None;
                        }
                        this.ide.excluded = crate::search_scope::Exclusions::matcher(cx, &root);
                        this.ide.root = Some(root);
                        this.read_ide_tree(cx);
                    }
                    Err(error) => this.ide.listing = Listing::Failed(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the checkout's files again off the UI thread, keeping the
    /// folders that were open.
    fn read_ide_tree(&mut self, cx: &mut Context<Self>) {
        if !(self.ide.on || self.ide.explorer) || self.ide.reading {
            return;
        }
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        let Some(checkout) = root.to_str().map(str::to_owned) else {
            return;
        };
        self.ide.reading = true;
        let read = cx
            .background_executor()
            .spawn(async move { project_files::read(&checkout) });
        cx.spawn(async move |this, cx| {
            let listing = read.await;
            let _ = this.update(cx, |this, cx| {
                this.ide.reading = false;
                if this.ide.root.as_ref() != Some(&root) {
                    return;
                }
                let changed_only = this.ide.changed_only;
                // Nothing moved since the last read: keep the tree as it is.
                if let Ok(read) = &listing
                    && this.ide.last_read.as_ref() == Some(read)
                    && matches!(&this.ide.listing, Listing::Ready(tree) if tree.changed_only == changed_only)
                {
                    return;
                }
                // Files may have been committed since.
                this.ide.last_commits.clear();
                // Flipped folders mean the opposite once the filter changes.
                let flipped = match &this.ide.listing {
                    Listing::Ready(tree) if tree.changed_only == changed_only => {
                        tree.flipped_folders()
                    }
                    _ => Default::default(),
                };
                this.ide.listing = match listing {
                    Ok(listing) => {
                        this.ide.staged = listing.staged.clone();
                        let tree = explorer::Tree::new(&listing, flipped, changed_only);
                        this.ide.last_read = Some(listing);
                        Listing::Ready(tree)
                    }
                    Err(error) => Listing::Failed(error.to_string()),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens `path`, relative to the listed checkout, in a code tab of the
    /// editor group.
    fn open_from_tree(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        self.ide.selected = Some(path.to_owned());
        let target = EditorTarget {
            path: root.join(path),
            line: None,
        };
        self.open_code_view(&target, window, cx);
    }

    /// Opens `path` as `open_from_tree` does, with every line's blame in
    /// the gutter.
    fn blame_from_tree(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(full) = self.ide.root.as_ref().map(|root| root.join(path)) else {
            return;
        };
        self.open_from_tree(path, window, cx);
        if let Some(view) = self
            .code_views
            .values()
            .find(|view| view.editor.read(cx).path() == full)
        {
            view.editor.update(cx, |editor, cx| editor.show_blame(cx));
        }
    }

    /// Marks `path` in the tree, opening the folders above it, when it is
    /// in the listed checkout: a file opened from a link or Go to File shows
    /// where it is.
    pub(crate) fn reveal_in_tree(&mut self, path: &Path) {
        let Some(relative) = self
            .ide
            .root
            .as_deref()
            .and_then(|root| path.strip_prefix(root).ok())
            .and_then(Path::to_str)
            .map(|relative| relative.replace('\\', "/"))
        else {
            return;
        };
        if let Listing::Ready(tree) = &mut self.ide.listing {
            tree.reveal(&relative);
        }
        self.ide.selected = Some(relative);
    }

    /// Opens or closes a folder of the tree.
    /// Lists only the changed files, or every file again.
    fn toggle_changed_only(&mut self, cx: &mut Context<Self>) {
        self.ide.changed_only = !self.ide.changed_only;
        if self.ide.changed_only {
            self.commit_input(cx);
        }
        self.read_ide_tree(cx);
        cx.notify();
    }

    fn toggle_tree_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Listing::Ready(tree) = &mut self.ide.listing {
            tree.toggle(path);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests;
