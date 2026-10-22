//! Unified git diff parser and interactive approval view.
//!
//! Parses patches into structured hunks with line numbers, addition/deletion
//! classification, and renders side-by-side or unified review cards with
//! one-click approval actions.

#![allow(dead_code)]

use crate::config::corners;
use gpui::{prelude::*, *};

/// The semantic classification of a diff line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineKind {
    Addition,
    Deletion,
    Context,
    #[allow(dead_code)]
    Header,
}

/// A single line in a diff hunk.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub(crate) kind: LineKind,
    pub(crate) text: String,
    pub(crate) old_line: Option<usize>,
    pub(crate) new_line: Option<usize>,
}

/// A contiguous block of modifications within a file.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffHunk {
    pub(crate) header: String,
    pub(crate) lines: Vec<DiffLine>,
}

/// The set of hunks and stats for a single file.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileDiff {
    pub(crate) old_path: String,
    pub(crate) new_path: String,
    pub(crate) hunks: Vec<DiffHunk>,
    pub(crate) additions: usize,
    pub(crate) deletions: usize,
}

/// A parsed snapshot of all changed files in a patch.
#[allow(dead_code)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DiffSnapshot {
    pub(crate) files: Vec<FileDiff>,
    pub(crate) total_additions: usize,
    pub(crate) total_deletions: usize,
}

impl DiffSnapshot {
    /// Parses a raw unified git diff string.
    pub(crate) fn parse(raw: &str) -> Self {
        let mut files = Vec::new();
        let mut current_file: Option<FileDiff> = None;
        let mut current_hunk: Option<DiffHunk> = None;
        let mut old_line_num = 0usize;
        let mut new_line_num = 0usize;

        for line in raw.lines() {
            if line.starts_with("diff --git ") {
                if let Some(hunk) = current_hunk.take() {
                    if let Some(file) = current_file.as_mut() {
                        file.hunks.push(hunk);
                    }
                }
                if let Some(file) = current_file.take() {
                    files.push(file);
                }

                let parts: Vec<&str> = line.split_whitespace().collect();
                let old_p = parts
                    .get(2)
                    .and_then(|p| p.strip_prefix("a/"))
                    .unwrap_or("")
                    .to_string();
                let new_p = parts
                    .get(3)
                    .and_then(|p| p.strip_prefix("b/"))
                    .unwrap_or("")
                    .to_string();
                current_file = Some(FileDiff {
                    old_path: old_p,
                    new_path: new_p,
                    hunks: Vec::new(),
                    additions: 0,
                    deletions: 0,
                });
            } else if line.starts_with("--- ") {
                if let Some(file) = current_file.as_mut() {
                    let path = line
                        .strip_prefix("--- ")
                        .unwrap_or("")
                        .trim()
                        .strip_prefix("a/")
                        .unwrap_or(line.strip_prefix("--- ").unwrap_or(""));
                    if !path.is_empty() && path != "/dev/null" {
                        file.old_path = path.to_string();
                    }
                }
            } else if line.starts_with("+++ ") {
                if let Some(file) = current_file.as_mut() {
                    let path = line
                        .strip_prefix("+++ ")
                        .unwrap_or("")
                        .trim()
                        .strip_prefix("b/")
                        .unwrap_or(line.strip_prefix("+++ ").unwrap_or(""));
                    if !path.is_empty() && path != "/dev/null" {
                        file.new_path = path.to_string();
                    }
                }
            } else if line.starts_with("@@ ") {
                if let Some(hunk) = current_hunk.take() {
                    if let Some(file) = current_file.as_mut() {
                        file.hunks.push(hunk);
                    }
                }
                // Parse @@ -old,count +new,count @@
                let (old_start, new_start) = parse_hunk_header(line);
                old_line_num = old_start;
                new_line_num = new_start;

                current_hunk = Some(DiffHunk {
                    header: line.to_string(),
                    lines: Vec::new(),
                });
            } else if let Some(hunk) = current_hunk.as_mut() {
                if let Some(addition) = line.strip_prefix('+') {
                    if let Some(file) = current_file.as_mut() {
                        file.additions += 1;
                    }
                    hunk.lines.push(DiffLine {
                        kind: LineKind::Addition,
                        text: addition.to_string(),
                        old_line: None,
                        new_line: Some(new_line_num),
                    });
                    new_line_num += 1;
                } else if let Some(deletion) = line.strip_prefix('-') {
                    if let Some(file) = current_file.as_mut() {
                        file.deletions += 1;
                    }
                    hunk.lines.push(DiffLine {
                        kind: LineKind::Deletion,
                        text: deletion.to_string(),
                        old_line: Some(old_line_num),
                        new_line: None,
                    });
                    old_line_num += 1;
                } else if let Some(ctx) = line.strip_prefix(' ') {
                    hunk.lines.push(DiffLine {
                        kind: LineKind::Context,
                        text: ctx.to_string(),
                        old_line: Some(old_line_num),
                        new_line: Some(new_line_num),
                    });
                    old_line_num += 1;
                    new_line_num += 1;
                }
            }
        }

        if let Some(hunk) = current_hunk.take() {
            if let Some(file) = current_file.as_mut() {
                file.hunks.push(hunk);
            }
        }
        if let Some(file) = current_file.take() {
            files.push(file);
        }

        let total_additions = files.iter().map(|f| f.additions).sum();
        let total_deletions = files.iter().map(|f| f.deletions).sum();

        Self {
            files,
            total_additions,
            total_deletions,
        }
    }

    /// Renders a unified review card for this diff snapshot.
    #[allow(dead_code)]
    pub(crate) fn render_card(
        &self,
        theme: &crate::config::Theme,
        on_approve: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
        on_reject: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
    ) -> Div {
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .rounded(px(corners::PANEL))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(theme.active));

        // Header toolbar
        let mut header = div()
            .flex()
            .items_center()
            .justify_between()
            .pb(px(8.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme.foreground))
                            .child(format!("Changes ({} files)", self.files.len())),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(0x22c55e))
                            .child(format!("+{}", self.total_additions)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(0xef4444))
                            .child(format!("-{}", self.total_deletions)),
                    ),
            );

        if on_approve.is_some() || on_reject.is_some() {
            let mut actions = div().flex().gap(px(6.));
            if let Some(approve) = on_approve {
                actions = actions.child(
                    div()
                        .id("diff-approve-btn")
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(corners::SMALL))
                        .bg(rgb(0x15803d))
                        .text_color(rgb(0xffffff))
                        .text_size(px(12.))
                        .cursor_pointer()
                        .on_click(move |e, window, app| approve(e, window, app))
                        .child("Approve"),
                );
            }
            if let Some(reject) = on_reject {
                actions = actions.child(
                    div()
                        .id("diff-reject-btn")
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(corners::SMALL))
                        .bg(rgb(0xb91c1c))
                        .text_color(rgb(0xffffff))
                        .text_size(px(12.))
                        .cursor_pointer()
                        .on_click(move |e, window, app| reject(e, window, app))
                        .child("Reject"),
                );
            }
            header = header.child(actions);
        }

        list = list.child(header);

        // Render file hunks
        for file in &self.files {
            let mut file_box = div()
                .flex()
                .flex_col()
                .rounded(px(corners::SMALL))
                .border_1()
                .border_color(rgb(theme.active))
                .overflow_hidden();

            // File path row
            file_box = file_box.child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .bg(rgb(theme.active))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(13.))
                    .text_color(rgb(theme.foreground))
                    .child(if file.new_path.is_empty() {
                        file.old_path.clone()
                    } else {
                        file.new_path.clone()
                    }),
            );

            for hunk in &file.hunks {
                for line in &hunk.lines {
                    let (bg, fg, sign) = match line.kind {
                        LineKind::Addition => (0x10351d, 0x4ade80, "+"),
                        LineKind::Deletion => (0x3b1219, 0xf87171, "-"),
                        LineKind::Context => (theme.surface, theme.muted, " "),
                        LineKind::Header => (theme.active, theme.muted, "@"),
                    };
                    file_box = file_box.child(
                        div()
                            .flex()
                            .px(px(6.))
                            .py(px(1.))
                            .bg(rgb(bg))
                            .text_color(rgb(fg))
                            .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                            .text_size(px(12.))
                            .child(div().w(px(16.)).flex_none().child(sign))
                            .child(div().flex_1().child(line.text.clone())),
                    );
                }
            }

            list = list.child(file_box);
        }

        list
    }
}

fn parse_hunk_header(header: &str) -> (usize, usize) {
    let mut old_start = 1;
    let mut new_start = 1;
    let parts: Vec<&str> = header.split_whitespace().collect();
    for part in parts {
        if let Some(old) = part.strip_prefix('-') {
            if let Some((start, _)) = old.split_once(',') {
                old_start = start.parse().unwrap_or(1);
            } else {
                old_start = old.parse().unwrap_or(1);
            }
        } else if let Some(new) = part.strip_prefix('+') {
            if let Some((start, _)) = new.split_once(',') {
                new_start = start.parse().unwrap_or(1);
            } else {
                new_start = new.parse().unwrap_or(1);
            }
        }
    }
    (old_start, new_start)
}
