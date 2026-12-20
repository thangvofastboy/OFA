//! Installing and removing a worktree's managed hook with Git itself:
//! `extensions.worktreeConfig` in the repository's configuration, then
//! `core.hooksPath` in the worktree's own `config.worktree`, pointing at
//! `ofa-guard` inside the worktree's private Git directory. Git removes
//! that directory, and with it the setting, when the worktree is removed.
//!
//! Nothing is written to the repository's shared `hooks` directory, and a
//! `core.hooksPath` the user set anywhere (system, global, repository, or
//! worktree) is never overwritten: the install is refused instead. Every
//! Git call is a bounded child process with a deadline; callers run on a
//! worker thread or the command line, never the UI thread.
use super::{
    Error, Result,
    hook::{self, Files},
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

/// The directory, inside a worktree's Git directory, holding its hooks.
pub(crate) const DIRECTORY: &str = "ofa-guard";
/// How long one Git call may take.
const GIT_LIMIT: Duration = Duration::from_secs(15);

/// Where a worktree's Git data is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) worktree: PathBuf,
    /// The worktree's own Git directory, `.git/worktrees/NAME`.
    pub(crate) git_dir: PathBuf,
    /// The repository's shared Git directory.
    pub(crate) common_dir: PathBuf,
}

impl Layout {
    /// The managed hook directory.
    pub(crate) fn managed(&self) -> PathBuf {
        self.git_dir.join(DIRECTORY)
    }

    /// The repository's own hooks directory.
    pub(crate) fn shared_hooks(&self) -> PathBuf {
        self.common_dir.join("hooks")
    }
}

/// Where a worktree's guard stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// The managed hook is installed and in use.
    Installed,
    /// Nothing is installed and no hooks path is set.
    Absent,
    /// The user set `core.hooksPath`; OFA leaves it alone.
    Foreign(String),
    /// The checkout is a repository's main worktree, whose configuration
    /// the user shares; OFA guards only the linked worktrees it made.
    NotLinked,
}

impl State {
    pub(crate) fn key(&self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Absent => "absent",
            Self::Foreign(_) => "foreign",
            Self::NotLinked => "not_linked",
        }
    }
}

/// Runs `git -C worktree ARGS`; its trimmed output, or `None` when Git
/// exits unsuccessfully, as `config --get` does for an unset key.
fn git(worktree: &Path, args: &[&str]) -> Result<Option<String>> {
    let mut command = Command::new("git");
    command.arg("-C").arg(worktree).args(args);
    let deadline = Instant::now() + GIT_LIMIT;
    let (ok, output) =
        crate::pull_request::run(&mut command, deadline, &|| false).map_err(|source| {
            Error::Git {
                operation: args.first().copied().unwrap_or("git").to_owned(),
                worktree: worktree.to_owned(),
                source: Box::new(source),
            }
        })?;
    Ok(ok.then(|| output.trim().to_owned()))
}

/// The Git directories of the worktree at `worktree`.
pub(crate) fn layout(worktree: &Path) -> Result<Layout> {
    let output =
        git(worktree, &["rev-parse", "--git-dir", "--git-common-dir"])?.ok_or_else(|| {
            Error::NotRepository {
                worktree: worktree.to_owned(),
            }
        })?;
    let mut lines = output.lines();
    let (Some(git_dir), Some(common_dir)) = (lines.next(), lines.next()) else {
        return Err(Error::NotRepository {
            worktree: worktree.to_owned(),
        });
    };
    let absolute = |path: &str| {
        let path = worktree.join(path);
        fs::canonicalize(&path).unwrap_or(path)
    };
    Ok(Layout {
        worktree: worktree.to_owned(),
        git_dir: absolute(git_dir),
        common_dir: absolute(common_dir),
    })
}

/// Where the worktree's guard stands.
pub(crate) fn state(layout: &Layout) -> Result<State> {
    if layout.git_dir == layout.common_dir {
        return Ok(State::NotLinked);
    }
    let Some(path) = git(&layout.worktree, &["config", "--get", "core.hooksPath"])? else {
        return Ok(State::Absent);
    };
    if ours(layout, &path) {
        Ok(State::Installed)
    } else {
        Ok(State::Foreign(path))
    }
}

/// Whether `path`, a `core.hooksPath` value, is the managed directory and
/// holds the managed hook.
fn ours(layout: &Layout, path: &str) -> bool {
    let managed = layout.managed();
    let same =
        Path::new(path) == managed || fs::canonicalize(path).is_ok_and(|found| found == managed);
    same && fs::read_to_string(managed.join(hook::HOOK)).is_ok_and(|text| hook::managed(&text))
}

/// The hooks the repository's own hooks directory holds, by name: the
/// executable files without the `.sample` suffix.
pub(crate) fn shared_hooks(layout: &Layout) -> Vec<String> {
    let Ok(entries) = fs::read_dir(layout.shared_hooks()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| executable(&entry.path()))
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|name| !name.ends_with(".sample"))
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(_: &Path) -> bool {
    true
}

/// Installs `files` as the worktree's hooks, or brings an installed set up
/// to date. Refuses a worktree whose hooks path the user set, the main
/// worktree, and a repository whose shared configuration sets `core.bare`
/// or `core.worktree`, which `extensions.worktreeConfig` would change.
/// Returns whether anything changed.
pub(crate) fn install(layout: &Layout, files: &Files) -> Result<bool> {
    let installed = match state(layout)? {
        State::NotLinked => {
            return Err(Error::NotLinked {
                worktree: layout.worktree.clone(),
            });
        }
        State::Foreign(path) => {
            return Err(Error::ForeignHooksPath {
                worktree: layout.worktree.clone(),
                path,
            });
        }
        State::Installed => true,
        State::Absent => false,
    };
    let managed = layout.managed();
    if !installed && managed.exists() && !holds_marker(&managed) {
        return Err(Error::ForeignDirectory { path: managed });
    }
    let changed = write(&managed, files)?;
    if installed {
        return Ok(changed);
    }
    let shared = layout.common_dir.join("config");
    let shared = shared.to_string_lossy();
    for key in ["core.bare", "core.worktree"] {
        let value = git(
            &layout.worktree,
            &["config", "--file", &shared, "--get", key],
        )?;
        if value
            .as_deref()
            .is_some_and(|value| key == "core.worktree" || value == "true")
        {
            return Err(Error::SharedCore {
                worktree: layout.worktree.clone(),
                key,
            });
        }
    }
    let enabled = git(
        &layout.worktree,
        &["config", "--local", "--get", "extensions.worktreeConfig"],
    )?;
    if enabled.as_deref() != Some("true") {
        set(
            layout,
            &["config", "--local", "extensions.worktreeConfig", "true"],
        )?;
    }
    let managed_text = managed.to_string_lossy();
    set(
        layout,
        &["config", "--worktree", "core.hooksPath", &managed_text],
    )?;
    Ok(true)
}

/// Removes the worktree's managed hooks: its `core.hooksPath`, only while
/// it names the managed directory, and the directory, only while its hook
/// carries the marker. `extensions.worktreeConfig` stays, as other
/// worktree settings may need it. Returns whether anything was removed.
pub(crate) fn uninstall(layout: &Layout) -> Result<bool> {
    let mut removed = false;
    let managed = layout.managed();
    let configured = git(
        &layout.worktree,
        &["config", "--worktree", "--get", "core.hooksPath"],
    )?;
    if configured
        .as_deref()
        .is_some_and(|path| Path::new(path) == managed)
    {
        set(
            layout,
            &["config", "--worktree", "--unset", "core.hooksPath"],
        )?;
        removed = true;
    }
    if managed.is_dir() && holds_marker(&managed) {
        fs::remove_dir_all(&managed).map_err(|source| Error::Write {
            path: managed.clone(),
            source,
        })?;
        removed = true;
    }
    Ok(removed)
}

fn set(layout: &Layout, args: &[&str]) -> Result<()> {
    git(&layout.worktree, args)?.ok_or_else(|| Error::Config {
        worktree: layout.worktree.clone(),
        operation: args.join(" "),
    })?;
    Ok(())
}

fn holds_marker(managed: &Path) -> bool {
    fs::read_to_string(managed.join(hook::HOOK)).is_ok_and(|text| hook::managed(&text))
}

/// Writes `files` into `managed`, replacing the managed files that differ
/// and removing managed stubs no longer wanted. Returns whether anything
/// changed.
fn write(managed: &Path, files: &Files) -> Result<bool> {
    let failed = |path: &Path| {
        let path = path.to_owned();
        move |source| Error::Write { path, source }
    };
    fs::create_dir_all(managed).map_err(failed(managed))?;
    let mut changed = false;
    for (name, text) in &files.files {
        let path = managed.join(name);
        if fs::read_to_string(&path).is_ok_and(|found| found == *text) {
            continue;
        }
        write_atomic(managed, &path, text).map_err(failed(&path))?;
        changed = true;
    }
    if let Ok(entries) = fs::read_dir(managed) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let wanted = files.files.iter().any(|(file, _)| *file == name);
            let path = entry.path();
            if !wanted && fs::read_to_string(&path).is_ok_and(|text| hook::managed(&text)) {
                fs::remove_file(&path).map_err(failed(&path))?;
                changed = true;
            }
        }
    }
    Ok(changed)
}

#[cfg(unix)]
fn set_mode(file: &fs::File, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if text.starts_with("#!") { 0o755 } else { 0o644 };
    file.set_permissions(fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_: &fs::File, _: &str) -> std::io::Result<()> {
    Ok(())
}

/// Replaces `path` whole through a temporary file in `managed`, so git never
/// runs a half-written hook and a crash never leaves one without its marker.
fn write_atomic(managed: &Path, path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(managed)?;
    file.write_all(text.as_bytes())?;
    set_mode(file.as_file(), text)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// The URL of the worktree's `origin` remote, which repository rules may
/// name.
pub(crate) fn origin(layout: &Layout) -> Result<Option<String>> {
    git(&layout.worktree, &["config", "--get", "remote.origin.url"])
}

/// The worktrees of `layout`'s repository with their branches, as `git
/// worktree list --porcelain` reports them.
pub(crate) fn worktrees(layout: &Layout) -> Result<Vec<(PathBuf, Option<String>)>> {
    let Some(output) = git(&layout.worktree, &["worktree", "list", "--porcelain"])? else {
        return Ok(Vec::new());
    };
    let mut found: Vec<(PathBuf, Option<String>)> = Vec::new();
    for line in output.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            found.push((PathBuf::from(path), None));
        } else if let Some(branch) = line.strip_prefix("branch ")
            && let Some(last) = found.last_mut()
        {
            last.1 = Some(
                branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .to_owned(),
            );
        }
    }
    Ok(found)
}
