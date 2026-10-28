//! The checkout's history and the refs a review can be compared with: its
//! recent commits, newest first, optionally only those touching one path,
//! and its branches, remote branches and tags, most recently committed
//! first. A revision typed by the user is checked before Git sees it and
//! resolved to the commit it names, so a review always compares commits,
//! never a name that moves while it is read. Everything here runs Git,
//! so it belongs on a background thread.
use std::time::{Duration, Instant};

/// Commits and refs listed at most.
pub(crate) const MAX_ROWS: usize = 300;
/// Bytes of a revision the user may type.
const MAX_REVISION: usize = 255;
const TIMEOUT: Duration = Duration::from_secs(15);
/// The tree with nothing in it, which a root commit is compared with.
pub(super) const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Separates fields Git prints; it cannot occur in a ref name, a hash, an
/// author's name or a subject line.
const FIELD: char = '\u{1f}';

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0:?} is not a revision Git can be asked about")]
    Invalid(String),
    #[error("No commit is named {0:?}")]
    Unknown(String),
}

/// A revision as the user typed or picked it: a branch, tag, commit hash,
/// or an expression such as `HEAD~3`. Nothing Git could read as an option,
/// a range, or a pathspec.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Revision(String);

impl Revision {
    pub(crate) fn parse(text: &str) -> Result<Self, Error> {
        let text = text.trim();
        let plain = !text.is_empty()
            && text.len() <= MAX_REVISION
            && !text.starts_with(['-', '/', '.'])
            && !text.contains("..")
            && !text.contains(':')
            && !text
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || "?*[\\".contains(c));
        match plain {
            true => Ok(Self(text.to_owned())),
            false => Err(Error::Invalid(text.to_owned())),
        }
    }
}

impl std::fmt::Display for Revision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// One commit of the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Commit {
    pub(crate) hash: String,
    pub(crate) short: String,
    pub(crate) author: String,
    /// Unix seconds, as the committer's clock had it.
    pub(crate) time: i64,
    pub(crate) subject: String,
}

/// What kind of ref a [`Ref`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefKind {
    Branch,
    Remote,
    Tag,
}

/// A branch, remote branch, or tag to compare with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ref {
    /// Its short name, as `git branch` prints it.
    pub(crate) name: String,
    pub(crate) kind: RefKind,
    pub(crate) short: String,
    pub(crate) subject: String,
}

fn git(checkout: &str, args: &[&str], operation: &'static str) -> crate::Result<String> {
    crate::git::git(checkout, args, operation, Instant::now() + TIMEOUT, &|| {
        false
    })
}

/// The full hash of the commit `revision` names. Blocking.
pub(crate) fn resolve(checkout: &str, revision: &Revision) -> crate::Result<String> {
    let commit = format!("{revision}^{{commit}}");
    git(
        checkout,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &commit,
        ],
        "find a commit",
    )
    .ok()
    .filter(|hash| hash.len() >= 40 && hash.chars().all(|c| c.is_ascii_hexdigit()))
    .ok_or_else(|| Error::Unknown(revision.to_string()).into())
}

/// The first parent of `commit`, a full hash, or the empty tree for a root
/// commit. Blocking.
pub(super) fn parent(checkout: &str, commit: &str) -> String {
    let parent = format!("{commit}^1^{{commit}}");
    git(
        checkout,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &parent,
        ],
        "find a commit's parent",
    )
    .unwrap_or_else(|_| EMPTY_TREE.to_owned())
}

/// The newest commits reachable from `HEAD`, at most [`MAX_ROWS`], only
/// those that changed `path` when one is given. Blocking.
pub(crate) fn log(checkout: &str, path: Option<&str>) -> crate::Result<Vec<Commit>> {
    let count = format!("--max-count={MAX_ROWS}");
    let format = format!("--format=%H{FIELD}%h{FIELD}%an{FIELD}%ct{FIELD}%s");
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        "log",
        "--no-color",
        &count,
        &format,
        "HEAD",
        "--",
    ];
    let literal = path.map(super::budget::literal);
    args.extend(literal.as_deref());
    Ok(parse_log(&git(checkout, &args, "read the history")?))
}

/// The commits `git log` printed in the format [`log`] asks for.
pub(crate) fn parse_log(text: &str) -> Vec<Commit> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(5, FIELD);
            let (hash, short, author, time, subject) = (
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
            );
            Some(Commit {
                hash: hash.to_owned(),
                short: short.to_owned(),
                author: clean(author),
                time: time.parse().ok()?,
                subject: clean(subject),
            })
        })
        .take(MAX_ROWS)
        .collect()
}

/// Local branches, remote branches and tags, at most [`MAX_ROWS`], the most
/// recently committed first. Blocking.
pub(crate) fn refs(checkout: &str) -> crate::Result<Vec<Ref>> {
    let count = format!("--count={MAX_ROWS}");
    let format = format!(
        "--format=%(refname){FIELD}%(refname:short){FIELD}%(objectname:short){FIELD}%(subject)"
    );
    let text = git(
        checkout,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            &count,
            &format,
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
        "list branches and tags",
    )?;
    Ok(parse_refs(&text))
}

/// The refs `git for-each-ref` printed in the format [`refs`] asks for. A
/// remote's `HEAD`, which only points at one of its branches, is left out.
pub(crate) fn parse_refs(text: &str) -> Vec<Ref> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, FIELD);
            let (full, name, short, subject) = (
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
            );
            let kind = if full.starts_with("refs/heads/") {
                RefKind::Branch
            } else if full.starts_with("refs/remotes/") {
                if full.ends_with("/HEAD") {
                    return None;
                }
                RefKind::Remote
            } else {
                RefKind::Tag
            };
            Some(Ref {
                name: name.to_owned(),
                kind,
                short: short.to_owned(),
                subject: clean(subject),
            })
        })
        .collect()
}

/// Remote text, as a commit's author or subject is, without control or
/// direction-override characters.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| !crate::notifications::unsafe_char(c))
        .collect()
}
