//! The project's tasks, run from the IDE tree's header: the scripts of
//! `package.json` (with the package manager its lockfile names) and of
//! `composer.json`, Cargo's build, test and run, a Makefile's and a
//! justfile's targets, and PHPUnit. A task runs in a new pane beside the
//! terminal, so its output stays in a terminal the daemon owns, and a
//! `path:line` it prints opens in a code tab when clicked. Names come from
//! the project's files, which are untrusted: one that is not plain letters,
//! digits and `-_:.` is left out, so the typed line is never more than the
//! words it names.
use crate::{HerdrWindow, i18n::tr, window::Flash};
use gpui::{prelude::*, *};
use std::path::Path;

/// Tasks listed at most.
const MAX_TASKS: usize = 200;
/// Bytes of a project file read for its tasks.
const MAX_FILE: u64 = 1 << 20;

/// One task: what the list shows, and the line typed to run it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Task {
    pub(crate) label: String,
    pub(crate) line: String,
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with(['-', '.'])
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_:.".contains(ch))
}

fn read(root: &Path, name: &str) -> Option<String> {
    let path = root.join(name);
    let metadata = std::fs::symlink_metadata(&path).ok()?;
    (metadata.is_file() && metadata.len() <= MAX_FILE)
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
}

/// The tasks of the project at `root`. Blocking: it reads files.
pub(crate) fn find(root: &Path) -> Vec<Task> {
    let mut tasks = Vec::new();
    let mut add = |label: String, line: String| {
        if tasks.len() < MAX_TASKS {
            tasks.push(Task { label, line });
        }
    };
    if let Some(text) = read(root, "package.json")
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let manager = ["pnpm-lock.yaml", "yarn.lock", "bun.lockb", "bun.lock"]
            .iter()
            .zip(["pnpm", "yarn", "bun", "bun"])
            .find(|(lock, _)| root.join(lock).is_file())
            .map_or("npm", |(_, manager)| manager);
        for name in json
            .get("scripts")
            .and_then(|scripts| scripts.as_object())
            .into_iter()
            .flat_map(|scripts| scripts.keys())
            .filter(|name| plain(name))
        {
            add(
                format!("{manager} run {name}"),
                format!("{manager} run {name}"),
            );
        }
    }
    if let Some(text) = read(root, "composer.json")
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
    {
        for name in json
            .get("scripts")
            .and_then(|scripts| scripts.as_object())
            .into_iter()
            .flat_map(|scripts| scripts.keys())
            .filter(|name| plain(name))
        {
            add(
                format!("composer run {name}"),
                format!("composer run-script {name}"),
            );
        }
    }
    if root.join("vendor/bin/phpunit").is_file() {
        add("phpunit".into(), "vendor/bin/phpunit".into());
    }
    if root.join("bin/console").is_file() {
        add(
            "symfony cache:clear".into(),
            "php bin/console cache:clear".into(),
        );
    }
    if root.join("Cargo.toml").is_file() {
        for verb in ["build", "test", "run", "clippy"] {
            add(format!("cargo {verb}"), format!("cargo {verb}"));
        }
    }
    for (file, tool) in [
        ("Makefile", "make"),
        ("makefile", "make"),
        ("justfile", "just"),
    ] {
        let Some(text) = read(root, file) else {
            continue;
        };
        for target in targets(&text) {
            add(format!("{tool} {target}"), format!("{tool} {target}"));
        }
    }
    tasks
}

/// The targets a Makefile or justfile defines, in order, once each.
pub(crate) fn targets(text: &str) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.starts_with([' ', '\t', '#', '.']) {
            continue;
        }
        let Some((head, rest)) = line.split_once(':') else {
            continue;
        };
        // `:=` is an assignment, as is `name := value` in a justfile.
        if rest.starts_with('=') {
            continue;
        }
        let name = head.split_whitespace().next().unwrap_or("");
        if plain(name) && !name.contains('%') && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

impl HerdrWindow {
    /// Opens the task list, reading the project's tasks in the background.
    pub(super) fn open_task_list(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        if self.ide.tasks.take().is_some() {
            cx.notify();
            return;
        }
        let read = cx.background_executor().spawn(async move { find(&root) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| {
                if found.is_empty() {
                    this.show_flash(Flash::warning(tr("This project lists no tasks")), cx);
                } else {
                    this.ide.tasks = Some(found);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_task(&mut self, task: Task, cx: &mut Context<Self>) {
        self.ide.tasks = None;
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        match self.run_in_split(task.line.clone(), &root) {
            Ok(()) => self.show_flash(
                Flash::success(crate::i18n::trf("Running {}", &[&task.label])),
                cx,
            ),
            Err(error) => self.show_flash(Flash::warning(error.to_string()), cx),
        }
        cx.notify();
    }

    /// The task list, under the tree's header.
    pub(super) fn render_task_list(
        &self,
        top: f32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let tasks = self.ide.tasks.as_ref()?;
        let theme = &self.theme;
        Some(
            div()
                .debug_selector(|| "ide-tasks".into())
                .id("ide-tasks")
                .absolute()
                .top(px(top))
                .left(px(6.))
                .right(px(6.))
                .max_h(px(360.))
                .overflow_y_scroll()
                .p(px(4.))
                .flex()
                .flex_col()
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .shadow_lg()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.ide.tasks = None;
                    cx.notify();
                }))
                .children(tasks.iter().enumerate().map(|(index, task)| {
                    let chosen = task.clone();
                    div()
                        .id(("ide-task", index))
                        .debug_selector(move || format!("ide-task-{index}"))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(crate::config::corners::small()))
                        .cursor_pointer()
                        .hover(|row| row.bg(rgb(theme.active)))
                        .child(task.label.clone())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.run_task(chosen.clone(), cx)),
                        )
                })),
        )
    }
}

#[cfg(test)]
mod tests;
