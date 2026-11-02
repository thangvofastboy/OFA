//! Committing from the IDE tree: with only changed files shown, a field
//! under the header takes the commit message, each changed file has a
//! button that stages it, or unstages it once staged, and Commit records
//! the staged files, or every change when none is staged, as the titlebar's
//! Git menu does. Git runs in the background; the tree is read again when
//! it is done.
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
    search_input::SearchInput,
    window::Flash,
};
use gpui::{prelude::*, *};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// Bytes a commit message may take.
const MAX_MESSAGE: usize = 64 << 10;
const TIMEOUT: Duration = Duration::from_secs(60);

/// What is asked of Git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Stage(String),
    Unstage(String),
    /// Commits what is staged, or every change when `all`.
    Commit {
        message: String,
        all: bool,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Write a commit message first")]
    NoMessage,
    #[error("The commit message is too long")]
    LongMessage,
    #[error("The checkout's path is not UTF-8")]
    Path,
}

/// Runs `op` in the checkout at `root`. Blocking: it runs Git.
pub(crate) fn run(root: &Path, op: &Op) -> crate::Result<String> {
    let checkout = root.to_str().ok_or(Error::Path)?;
    let git = |args: &[&str], operation| {
        crate::git::git(checkout, args, operation, Instant::now() + TIMEOUT, &|| {
            false
        })
    };
    match op {
        Op::Stage(path) => {
            git(&["add", "--", &literal(path)], "stage a file")?;
            Ok(trf("Staged {}", &[path]))
        }
        Op::Unstage(path) => {
            // A checkout with no commit yet has no HEAD to reset to.
            let unstaged = git(
                &["restore", "--staged", "--", &literal(path)],
                "unstage a file",
            )
            .or_else(|_| {
                git(
                    &["rm", "--cached", "-q", "--", &literal(path)],
                    "unstage a file",
                )
            });
            unstaged?;
            Ok(trf("Unstaged {}", &[path]))
        }
        Op::Commit { message, all } => {
            let message = message.trim();
            if message.is_empty() {
                return Err(Error::NoMessage.into());
            }
            if message.len() > MAX_MESSAGE {
                return Err(Error::LongMessage.into());
            }
            if *all {
                git(&["add", "-A"], "stage changes")?;
            }
            git(&["commit", "-q", "-m", message], "commit")?;
            let head = git(
                &["log", "-1", "--pretty=format:%h %s"],
                "read the new commit",
            )?;
            Ok(trf("Committed {}", &[&head]))
        }
    }
}

/// `path` as a pathspec that matches only itself.
fn literal(path: &str) -> String {
    format!(":(top,literal){path}")
}

impl HerdrWindow {
    /// Runs `op` on the tree's checkout, then reads the tree again.
    pub(super) fn source_control(&mut self, op: Op, cx: &mut Context<Self>) {
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        let committing = matches!(op, Op::Commit { .. });
        let task = cx
            .background_executor()
            .spawn(async move { run(&root, &op) });
        cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(said) => {
                        if committing && let Some(input) = &this.ide.commit_message {
                            input.update(cx, |input, cx| input.clear(cx));
                        }
                        this.show_flash(Flash::success(said), cx);
                    }
                    Err(error) => this.show_flash(Flash::warning(error.to_string()), cx),
                }
                this.read_ide_tree(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The commit field, made the first time the changed files show.
    pub(super) fn commit_input(&mut self, cx: &mut Context<Self>) -> Entity<SearchInput> {
        if let Some(input) = &self.ide.commit_message {
            return input.clone();
        }
        let (font, theme) = (self.config.ui.clone(), self.theme.clone());
        let input = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("Commit message"), cx);
            input.set_appearance(font, theme, cx);
            input
        });
        self.ide.commit_message = Some(input.clone());
        input
    }

    fn commit_from_tree(&mut self, cx: &mut Context<Self>) {
        let Some(input) = &self.ide.commit_message else {
            return;
        };
        let message = input.read(cx).text().to_owned();
        let all = self.ide.staged.is_empty();
        self.source_control(Op::Commit { message, all }, cx);
    }

    /// The commit bar under the header, while only changed files show.
    pub(super) fn render_commit_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let input = self.ide.commit_message.clone()?;
        if !self.ide.changed_only {
            return None;
        }
        let theme = &self.theme;
        let label = match self.ide.staged.len() {
            0 => tr("Commit All").to_owned(),
            count => trf("Commit {} Staged", &[&count]),
        };
        Some(
            div()
                .debug_selector(|| "ide-commit-bar".into())
                .flex_none()
                .px(px(8.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(6.))
                .border_b_1()
                .border_color(rgb(theme.active))
                .child(div().flex_1().min_w_0().child(input))
                .child(
                    div()
                        .id("ide-commit")
                        .debug_selector(|| "ide-commit".into())
                        .flex_none()
                        .px_2()
                        .py(px(2.))
                        .rounded(px(crate::config::corners::small()))
                        .cursor_pointer()
                        .bg(rgb(theme.active))
                        .child(label)
                        .on_click(cx.listener(|this, _, _, cx| this.commit_from_tree(cx))),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let modifiers = event.keystroke.modifiers;
                    if event.keystroke.key == "enter" && (modifiers.control || modifiers.platform) {
                        this.commit_from_tree(cx);
                        cx.stop_propagation();
                    }
                })),
        )
    }

    /// A changed file's button: stage it, or unstage it once staged.
    pub(super) fn stage_button(&self, path: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let staged = self.ide.staged.contains(path);
        let selector = format!("ide-stage-{path}");
        let path = path.to_owned();
        let theme = &self.theme;
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .flex_none()
            .size(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(crate::config::corners::small()))
            .cursor_pointer()
            .text_color(rgb(match staged {
                true => theme.ink(theme.palette[2]),
                false => theme.muted,
            }))
            .hover(|button| button.bg(rgb(theme.surface)))
            .tooltip(self.hint(match staged {
                true => tr("Unstage"),
                false => tr("Stage"),
            }))
            .child(if staged { "\u{2212}" } else { "+" })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let op = match staged {
                    true => Op::Unstage(path.clone()),
                    false => Op::Stage(path.clone()),
                };
                this.source_control(op, cx);
            }))
    }
}

#[cfg(test)]
mod tests;
