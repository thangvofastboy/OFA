//! `docs`, read from the repository's files in this process, whether or not
//! OFA runs. Paths stay inside the repository folder.
use super::Output;
use crate::{
    cli::control::DocsCommand,
    doc_outline::{self, Error},
};
use serde_json::json;
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

/// The most lines `outline` prints for all files together.
const MAX_LINES: usize = 400;
/// Deeper headings are left to `section`.
const MAX_LEVEL: usize = 3;

pub(in crate::control::client) fn docs(
    command: DocsCommand,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    match command {
        DocsCommand::Outline { files, repo } => outline(&root(repo, context)?, files),
        DocsCommand::Section { file, title, repo } => {
            let root = root(repo, context)?;
            let text = doc_outline::read(&root, &file)?;
            let body = doc_outline::section(&text, &title).ok_or(Error::NoSection {
                path: file.clone(),
                title: title.clone(),
            })?;
            Ok(Output::data(
                body.to_owned(),
                &json!({ "file": file, "title": title, "text": body }),
            )?)
        }
    }
}

fn root(repo: Option<PathBuf>, context: &crate::control::Context) -> crate::Result<PathBuf> {
    Ok(match repo {
        Some(repo) => repo,
        None => context.base_dir()?,
    })
}

fn outline(root: &Path, files: Vec<PathBuf>) -> crate::Result<Output> {
    let files = if files.is_empty() {
        doc_outline::files(root)
    } else {
        files
    };
    let mut text = String::new();
    let mut lines = 0;
    let mut data = Vec::new();
    for file in files {
        let content = doc_outline::read(root, &file)?;
        let headings = doc_outline::headings(&content);
        let total: usize = headings.iter().map(|heading| heading.tokens).sum();
        let _ = writeln!(text, "{} (~{total} tokens)", file.display());
        for heading in headings.iter().filter(|heading| heading.level <= MAX_LEVEL) {
            if lines >= MAX_LINES {
                text.push_str("(outline cut; name files to see more)\n");
                return finish(text, data);
            }
            lines += 1;
            let _ = writeln!(
                text,
                "  L{:<5}{}{} (~{})",
                heading.line,
                "  ".repeat(heading.level - 1),
                heading.title,
                heading.tokens
            );
        }
        data.push(json!({ "file": file, "tokens": total, "headings": headings.iter().map(|heading| json!({
            "level": heading.level, "line": heading.line, "title": heading.title, "tokens": heading.tokens
        })).collect::<Vec<_>>() }));
    }
    finish(text, data)
}

fn finish(text: String, data: Vec<serde_json::Value>) -> crate::Result<Output> {
    Output::data(text.trim_end().to_owned(), &data)
}
