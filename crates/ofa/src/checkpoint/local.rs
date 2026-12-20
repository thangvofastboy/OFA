//! The checkout of a directory on this machine, found with Git, for what runs
//! in this process: the `checkpoint` and `scripts list` commands, and the
//! checkpoint a gate takes before a risky check.
use crate::{Error, Result, checkpoint::Checkout, process, usage::Host};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

/// How long one Git query may take. A checkout on a stalled mount, or Git
/// waiting on a lock or hook, ends instead of holding its thread.
const TIMEOUT: Duration = Duration::from_secs(10);
/// Bytes of a query's output kept; an answer is one short line.
const MAX_OUTPUT: usize = 64 * 1024;

/// One line of a Git query in `dir`, or `None` when Git refused it.
fn git(dir: &Path, args: &[&str]) -> Result<Option<String>> {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir).args(args);
    let output = match process::run_command(command, "", TIMEOUT, MAX_OUTPUT) {
        Err(process::Error::Spawn(source)) => return Err(Error::LocalGit(source)),
        result => result?,
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.trim_end_matches(['\n', '\r']);
    Ok((output.status.success() && !line.is_empty()).then(|| line.to_owned()))
}

/// The checkout `dir` is in, named as the daemon names it: this machine, the
/// repository's Git common directory (absolute and canonical), and the
/// checked-out branch.
pub(crate) fn checkout(dir: &Path) -> Result<Checkout> {
    let common = git(dir, &["rev-parse", "--git-common-dir"])?.ok_or(Error::NotInCheckout)?;
    // Git may print it relative to `dir`.
    let common = std::fs::canonicalize(dir.join(common)).map_err(Error::LocalGit)?;
    let key = common.to_str().ok_or(Error::NotInCheckout)?;
    let branch =
        git(dir, &["symbolic-ref", "-q", "--short", "HEAD"])?.ok_or(Error::DetachedHead)?;
    Checkout::new(Host::Local, key, Some(&branch)).ok_or(Error::NotInCheckout)
}

/// The root of the checkout `dir` is in.
pub(crate) fn root(dir: &Path) -> Result<PathBuf> {
    git(dir, &["rev-parse", "--show-toplevel"])?
        .map(PathBuf::from)
        .ok_or(Error::NotInCheckout)
}
