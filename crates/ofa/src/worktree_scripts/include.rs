//! Copies the ignored files a repository's `.worktreeinclude` names from its
//! main checkout into a linked worktree before that worktree's scripts are
//! read, so a personal `.herdr/worktree.toml` or `.env` reaches it.
//!
//! Adapted from Sheprd's `worktree_scripts/include.rs` (Apache-2.0): Git on
//! the daemon's host decides what matches (untracked, ignored, matching
//! `.worktreeinclude`), existing files are never overwritten, symlinks are
//! copied as links, and paths escaping the worktree are refused.

use super::{Checkout, Error};
use herdr_client::{ConnectTarget, ScriptHost, ScriptLimits, run_script, shell_quote};
use std::{sync::atomic::AtomicBool, time::Duration};

/// The include list relative to the main checkout; used by Windows/tests.
#[cfg(any(windows, test))]
const PATH: &str = ".worktreeinclude";
/// Output bound (one line printed per copied file so long copies keep flowing).
const MAX_OUTPUT: u64 = 1024 * 1024;
const IDLE: Duration = Duration::from_secs(60);

const BODY: &str = r#"set -eu
[ -f "$r/.worktreeinclude" ] || exit 0
herdr_linuxbrew=
case "$(uname -s)" in Linux) herdr_linuxbrew=/home/linuxbrew/.linuxbrew/bin:;; esac
PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$herdr_linuxbrew$HOME/.nix-profile/bin"
export PATH
g() { git -c core.fsmonitor=false "$@"; }
w=$(cd -P -- "$w" && pwd -P)
cd -- "$r"
listed=$(mktemp "${TMPDIR:-/tmp}/herdr-worktreeinclude.XXXXXX")
ignored=$(mktemp "${TMPDIR:-/tmp}/herdr-worktreeinclude.XXXXXX")
trap 'rm -f "$listed" "$ignored"' EXIT
g ls-files -z --others --ignored --exclude-from=.worktreeinclude >"$listed"
g check-ignore -z --stdin <"$listed" >"$ignored" || [ $? -eq 1 ]
W=$w xargs -0 sh -ec '
umask 077
reach() {
  p=$2
  while :; do
    case $(ls -ld -- "$p" | cut -c"$1") in x|s|t) ;; *) return 1 ;; esac
    [ "$p" = / ] && return 0
    p=$(dirname -- "$p")
  done
}
for f do
  if [ -e "$W/$f" ] || [ -L "$W/$f" ]; then continue; fi
  if [ ! -f "$f" ] && [ ! -L "$f" ]; then continue; fi
  d=$(dirname -- "$f")
  a=$d
  while [ "$a" != . ] && [ ! -e "$W/$a" ] && [ ! -L "$W/$a" ]; do a=$(dirname -- "$a"); done
  real=$(cd -P -- "$W/$a" 2>/dev/null && pwd -P) || continue
  case $real/ in "$W"/*) ;; *) continue ;; esac
  mkdir -p -- "$W/$d"
  s=$W/$d/.worktreeinclude.$$
  t=$s/file
  if [ -d "$s" ] && [ ! -L "$s" ]; then rm -f -- "$t"; rmdir -- "$s"; fi
  mkdir -- "$s"
  if ! cp -RPp -- "$f" "$t"; then rm -f -- "$t"; rmdir -- "$s"; exit 1; fi
  if [ ! -L "$t" ]; then
    from=$(cd -P -- "$d" && pwd -P)
    into=$(cd -P -- "$W/$d" && pwd -P)
    if ! reach 7 "$from" && reach 7 "$into"; then chmod g-rwx "$t"; fi
    if ! reach 10 "$from" && reach 10 "$into"; then chmod o-rwx "$t"; fi
  fi
  if [ -e "$W/$f" ] || [ -L "$W/$f" ]; then rm -f -- "$t"; rmdir -- "$s"; continue; fi
  mv -f -- "$t" "$W/$f"
  rmdir -- "$s"
  printf "\n"
done' sh <"$ignored"
"#;

/// Copies files named in `checkout.root/.worktreeinclude` into `checkout.path`.
/// Blocking: call only on a background executor. Never cancelled mid-copy so
/// truncated files are not left behind for retries to skip.
pub(crate) fn copy(target: &ConnectTarget, checkout: &Checkout) -> crate::Result<()> {
    let Some(root) = checkout
        .root
        .as_deref()
        .filter(|root| *root != checkout.path)
    else {
        return Ok(());
    };
    match target {
        ConnectTarget::Ssh { target, .. } => run(ScriptHost::Ssh(target), root, &checkout.path),
        ConnectTarget::Local | ConnectTarget::Session { .. } | ConnectTarget::Socket(_) => {
            local(root, &checkout.path)
        }
        ConnectTarget::Wsl { .. } => Err(Error::UnsupportedHost.into()),
    }
}

#[cfg(not(windows))]
fn local(root: &str, checkout: &str) -> crate::Result<()> {
    run(ScriptHost::Local, root, checkout)
}

#[cfg(windows)]
fn local(root: &str, _: &str) -> crate::Result<()> {
    if std::path::Path::new(root).join(PATH).is_file() {
        return Err(Error::CopyUnsupported.into());
    }
    Ok(())
}

fn run(host: ScriptHost<'_>, root: &str, checkout: &str) -> crate::Result<()> {
    run_script(
        host,
        &script(root, checkout),
        std::io::empty(),
        std::io::sink(),
        ScriptLimits {
            output: MAX_OUTPUT,
            idle: IDLE,
        },
        &AtomicBool::new(false),
    )
    .map_err(Error::Copy)?;
    Ok(())
}

fn script(root: &str, checkout: &str) -> String {
    format!(
        "r={} w={}\n{BODY}",
        shell_quote(root),
        shell_quote(checkout)
    )
}

#[cfg(test)]
mod tests;
