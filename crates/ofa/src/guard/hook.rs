//! The files of a worktree's managed hook directory: the `pre-push` hook,
//! `guard.json` naming the run it guards, `protected` with the patterns of
//! the company's protected branches, and a forwarding stub for each hook
//! the repository's own `hooks` directory holds, so setting `core.hooksPath`
//! for the worktree keeps those running.
//!
//! The hook asks `ofa guard check-push` first, which decides with the
//! company's current policy and records a refusal in the run's timeline.
//! Without the executable it decides alone from `protected`, with the
//! member's push scope as it was when the hook was written.
use super::patterns;
use crate::company::PushScope;
use herdr_client::shell_quote;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// The line every file OFA manages there starts its body with; nothing
/// without it is ever removed or rewritten.
pub(crate) const MARKER: &str = "# ofa-managed-hook";
/// The hook OFA writes itself.
pub(crate) const HOOK: &str = "pre-push";
/// What the hook and `check-push` read about the run.
pub(crate) const SETTINGS: &str = "guard.json";
/// The patterns the hook reads when `ofa` is out of reach.
pub(crate) const PROTECTED: &str = "protected";
/// The largest `guard.json` read.
pub(crate) const MAX_SETTINGS: u64 = 64 * 1024;
/// Client-side hooks forwarded to the repository's own; others run there
/// only, or never on a client.
pub(crate) const FORWARDED: &[&str] = &[
    // keep-sorted start
    "applypatch-msg",
    "commit-msg",
    "fsmonitor-watchman",
    "post-applypatch",
    "post-checkout",
    "post-commit",
    "post-index-change",
    "post-merge",
    "post-rewrite",
    "pre-applypatch",
    "pre-auto-gc",
    "pre-commit",
    "pre-merge-commit",
    "pre-rebase",
    "prepare-commit-msg",
    "reference-transaction",
    "sendemail-validate",
    // keep-sorted end
];

/// The run a hook guards, as `guard.json` holds it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Settings {
    pub(crate) version: u32,
    pub(crate) company: String,
    /// The run's member; `None` for a run dispatched without one.
    pub(crate) member: Option<String>,
    /// The repository's UUID, as the ledger keys it.
    pub(crate) repo: Uuid,
    /// The main checkout, which repository rules name.
    pub(crate) repo_path: PathBuf,
    pub(crate) repo_remote: Option<String>,
    pub(crate) run: String,
    /// The protected globs and the member's push scope when the hook was
    /// written, for deciding when the company file cannot be read.
    pub(crate) protected: Vec<String>,
    pub(crate) scope: String,
}

impl Settings {
    pub(crate) const VERSION: u32 = 1;

    /// The scope as written, refusing all pushes when it is unknown.
    pub(crate) fn push_scope(&self) -> PushScope {
        PushScope::parse(&self.scope).unwrap_or(PushScope::None)
    }
}

/// Every file of a managed directory, by name, with its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Files {
    pub(crate) files: Vec<(String, String)>,
}

/// The files guarding `settings`' run: `ofa` is the executable the hook
/// asks, `shared_hooks` the repository's own hooks directory, and
/// `existing` the hooks found there, which get forwarding stubs.
pub(crate) fn files(
    settings: &Settings,
    ofa: Option<&Path>,
    shared_hooks: &Path,
    existing: &[String],
) -> Result<Files, serde_json::Error> {
    let mut files = vec![
        (HOOK.to_owned(), script(ofa, shared_hooks)),
        (
            SETTINGS.to_owned(),
            serde_json::to_string_pretty(settings)? + "\n",
        ),
        (
            PROTECTED.to_owned(),
            patterns::file(settings.push_scope(), &settings.protected),
        ),
    ];
    for name in existing {
        if FORWARDED.contains(&name.as_str()) {
            files.push((name.clone(), stub(&shared_hooks.join(name))));
        }
    }
    files.sort();
    Ok(Files { files })
}

/// A hook running the repository's own `hook`, when it is still there.
pub(crate) fn stub(hook: &Path) -> String {
    format!(
        "#!/bin/sh\n{MARKER}: forwards to the repository's own hook\nhook={}\n[ -x \"$hook\" ] || exit 0\nexec \"$hook\" \"$@\"\n",
        shell_quote(&hook.to_string_lossy())
    )
}

/// The `pre-push` hook. Git hands it the remote's name and URL, and one
/// line per ref pushed on standard input: local ref, local object, remote
/// ref, remote object.
pub(crate) fn script(ofa: Option<&Path>, shared_hooks: &Path) -> String {
    let ofa = ofa.map_or_else(String::new, |ofa| ofa.to_string_lossy().into_owned());
    format!(
        r#"#!/bin/sh
{MARKER}: pre-push guard
# OFA wrote this hook for an agent run's worktree and removes it with the
# worktree or when [guard] pre_push is turned off. It refuses pushes to the
# company's protected branches unless the run's member may push them.
# `git push --no-verify` skips every hook: keep GitHub branch protection on.
dir=$(cd "$(dirname "$0")" && pwd)
ofa={ofa}
shared={shared}
refs=$(cat)
feed() {{ if [ -n "$refs" ]; then printf '%s\n' "$refs"; fi; }}
status=0
if [ -n "$ofa" ] && [ -x "$ofa" ]; then
    feed | "$ofa" guard check-push --config "$dir/{SETTINGS}" || status=$?
else
    scope=$(sed -n 's/^scope //p' "$dir/{PROTECTED}")
    while read -r local_ref local_object remote_ref remote_object; do
        case $remote_ref in
            refs/heads/*) branch=${{remote_ref#refs/heads/}} ;;
            *) continue ;;
        esac
        if [ "$scope" = any ]; then continue; fi
        if [ "$scope" != unprotected ]; then
            echo "ofa guard: this run's member may not push $branch" >&2
            status=1
            continue
        fi
        slashes=$(printf '%s' "$branch" | tr -cd / | wc -c | tr -d ' ')
        while read -r kind count pattern; do
            [ "$kind" = pattern ] || continue
            case $branch in
                $pattern)
                    if [ "$count" = - ] || [ "$count" = "$slashes" ]; then
                        echo "ofa guard: $branch is a protected branch; this run's member may not push it" >&2
                        status=1
                    fi
                    ;;
            esac
        done < "$dir/{PROTECTED}"
    done <<OFA_REFS
$refs
OFA_REFS
fi
[ "$status" -eq 0 ] || exit "$status"
if [ -x "$shared/{HOOK}" ]; then
    feed | "$shared/{HOOK}" "$@"
    exit $?
fi
exit 0
"#,
        ofa = shell_quote(&ofa),
        shared = shell_quote(&shared_hooks.to_string_lossy()),
    )
}

/// Whether `text` is a file OFA wrote.
pub(crate) fn managed(text: &str) -> bool {
    text.lines().take(3).any(|line| line.starts_with(MARKER))
}
