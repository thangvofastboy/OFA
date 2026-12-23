//! Finding a session's transcript, and reading bounded parts of it. This is
//! the one path every reader of a transcript goes through: the session id is
//! checked before it is joined to a path, the file must be a regular `.jsonl`
//! file that resolves inside one of the allowed `projects` folders (a symlink
//! out of them is refused), and the file opened must still be the one that
//! was resolved.
use super::{Error, Result};
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Claude Code's session ids are UUIDs; anything longer is not one.
const MAX_SESSION_ID: usize = 64;
/// The most claude-swap profile folders looked in.
const MAX_PROFILES: usize = 64;
/// The most entries of one project folder looked at for its newest transcript.
const MAX_PROJECT_ENTRIES: usize = 4096;

/// How Herdr names an agent's session.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Session {
    Id(String),
    Path(PathBuf),
}

/// Whose config folder a `projects` root belongs to, which decides where its
/// state file is and what `CLAUDE_CONFIG_DIR` a `claude` run for it gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConfigOrigin {
    /// `~/.claude` or `~/.config/claude`, used without `CLAUDE_CONFIG_DIR`.
    Default,
    /// A folder `CLAUDE_CONFIG_DIR` named for this app.
    Dir,
    /// A claude-swap profile's session folder.
    Profile(String),
}

/// A folder transcripts may be read from, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Root {
    pub(crate) origin: ConfigOrigin,
    /// The `projects` folder, as configured: not resolved, so a profile whose
    /// `projects` is a symlink keeps its own identity.
    pub(crate) path: PathBuf,
}

/// The config folder a session runs under: its `projects` root's parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConfigDir {
    pub(crate) dir: PathBuf,
    pub(crate) origin: ConfigOrigin,
}

impl ConfigDir {
    /// Claude Code's state file, which holds the user and local MCP scopes:
    /// `~/.claude.json` for the default folder, else `<dir>/.claude.json`.
    pub(crate) fn state_file(&self, home: &Path) -> PathBuf {
        match self.origin {
            ConfigOrigin::Default => home.join(".claude.json"),
            ConfigOrigin::Dir | ConfigOrigin::Profile(_) => self.dir.join(".claude.json"),
        }
    }

    /// The `CLAUDE_CONFIG_DIR` a `claude` run for this session needs: none
    /// for the default folder, which must also not inherit one.
    pub(crate) fn env(&self) -> crate::extensions::ConfigEnv<'_> {
        match self.origin {
            ConfigOrigin::Default => crate::extensions::ConfigEnv::Default,
            ConfigOrigin::Dir | ConfigOrigin::Profile(_) => {
                crate::extensions::ConfigEnv::Dir(&self.dir)
            }
        }
    }

    /// The claude-swap profile's name, when the session runs under one.
    pub(crate) fn profile(&self) -> Option<&str> {
        match &self.origin {
            ConfigOrigin::Profile(name) => Some(name),
            ConfigOrigin::Default | ConfigOrigin::Dir => None,
        }
    }
}

/// A resolved transcript and the config folder it was found under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Located {
    /// Set when another allowed root of a different origin resolves to the
    /// same folder, as claude-swap's profiles do by symlinking `projects` to
    /// `~/.claude/projects`: the transcript then cannot say which of them
    /// wrote it, and `config` is only the first in the roots' order.
    pub(crate) ambiguous: bool,
    pub(crate) config: ConfigDir,
    pub(crate) transcript: PathBuf,
}

/// The Claude session of a `pane.get` pane object.
pub(crate) fn session_of(pane: &Value) -> Result<Session> {
    let session = &pane["agent_session"];
    if session["agent"].as_str() != Some("claude") {
        return Err(Error::NotClaude);
    }
    let value = session["value"].as_str().ok_or(Error::NoTranscript)?;
    match session["kind"].as_str() {
        Some("id") => Ok(Session::Id(value.to_owned())),
        Some("path") => Ok(Session::Path(PathBuf::from(value))),
        _ => Err(Error::NoTranscript),
    }
}

/// The folders a transcript may be read from: Claude Code's own `projects`
/// folders (`claude`, as the cost scan finds them) and each claude-swap
/// profile's session folder, which an agent started under that profile
/// writes to as its `CLAUDE_CONFIG_DIR`. The default folders come first.
pub(crate) fn allowed_roots(claude: Vec<PathBuf>, home: &Path) -> Vec<Root> {
    let defaults = [
        home.join(".claude").join("projects"),
        home.join(".config").join("claude").join("projects"),
    ];
    let mut roots: Vec<Root> = claude
        .into_iter()
        .map(|path| Root {
            origin: if defaults.contains(&path) {
                ConfigOrigin::Default
            } else {
                ConfigOrigin::Dir
            },
            path,
        })
        .collect();
    let sessions = crate::claude_swap::profiles_dir(home).join(".sessions");
    if let Ok(profiles) = std::fs::read_dir(sessions) {
        let mut profiles: Vec<(String, PathBuf)> = profiles
            .flatten()
            .take(MAX_PROFILES)
            .filter_map(|profile| {
                let name = profile.file_name().into_string().ok()?;
                crate::company::valid_name(&name).then(|| (name, profile.path().join("projects")))
            })
            .collect();
        profiles.sort();
        roots.extend(profiles.into_iter().map(|(name, path)| Root {
            origin: ConfigOrigin::Profile(name),
            path,
        }));
    }
    roots
}

/// The session's transcript, resolved: it exists, is a regular `.jsonl`
/// file, and lies inside one of `roots` once every symlink is followed.
///
/// A path names its root by where it was written, before symlinks are
/// followed: a claude-swap profile's `projects` is a link to the default
/// folder, so only the path as Herdr gave it says the profile wrote it. That
/// root is taken when the resolved file is inside it; otherwise the first
/// root holding the resolved file is, and the match is ambiguous when
/// another root of a different origin resolves to the same folder.
pub(crate) fn find(roots: &[Root], session: &Session) -> Result<Located> {
    find_in(roots, session, true)
}

/// [`find`]; `trust_path` says whether a path's own root names its writer,
/// which a path this module picked from a shared folder does not.
fn find_in(roots: &[Root], session: &Session, trust_path: bool) -> Result<Located> {
    let resolved_roots: Vec<(&Root, PathBuf)> = roots
        .iter()
        .filter_map(|root| Some((root, root.path.canonicalize().ok()?)))
        .collect();
    if resolved_roots.is_empty() {
        return Err(Error::NoTranscript);
    }
    let (candidate, named) = match session {
        Session::Path(path) => (
            path.clone(),
            resolved_roots.iter().find(|(root, _)| {
                // A `..` can step out of the root it starts in into
                // another profile's, so such a path names none.
                trust_path
                    && path.is_absolute()
                    && !path
                        .components()
                        .any(|part| part == std::path::Component::ParentDir)
                    && path.starts_with(&root.path)
            }),
        ),
        Session::Id(id) => {
            if !is_session_id(id) {
                return Err(Error::BadId);
            }
            let name = format!("{id}.jsonl");
            let mut folders: Vec<&PathBuf> = Vec::new();
            for (_, root) in &resolved_roots {
                if !folders.contains(&root) {
                    folders.push(root);
                }
            }
            let found = folders
                .into_iter()
                .filter_map(|root| std::fs::read_dir(root).ok())
                .flat_map(|projects| projects.flatten())
                .map(|project| project.path().join(&name))
                .find(|path| path.exists())
                .ok_or(Error::NoTranscript)?;
            (found, None)
        }
    };
    let resolved = candidate.canonicalize().map_err(|_| Error::NoTranscript)?;
    let named = named.filter(|(_, root)| resolved.starts_with(root));
    let Some((root, resolved_root)) = named.or_else(|| {
        resolved_roots
            .iter()
            .find(|(_, root)| resolved.starts_with(root))
    }) else {
        return Err(Error::Outside);
    };
    if !resolved.is_file() || resolved.extension().is_none_or(|ext| ext != "jsonl") {
        return Err(Error::NoTranscript);
    }
    let ambiguous = named.is_none()
        && resolved_roots
            .iter()
            .any(|(other, path)| path == resolved_root && other.origin != root.origin);
    Ok(Located {
        ambiguous,
        config: ConfigDir {
            dir: root.path.parent().unwrap_or(&root.path).to_owned(),
            origin: root.origin.clone(),
        },
        transcript: resolved,
    })
}

fn is_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_SESSION_ID
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The newest transcript Claude Code wrote for `cwd`, for a pane whose agent
/// Herdr has not named a session for. Each root's project folder for `cwd`
/// is looked in, newest file first, within [`MAX_PROJECT_ENTRIES`]; the file
/// found then goes through [`find`] like any other.
pub(crate) fn newest_for_cwd(roots: &[Root], cwd: &str) -> Result<Located> {
    let folder = crate::teleport::claude_project_dir(cwd);
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    let mut read: Vec<PathBuf> = Vec::new();
    for root in roots {
        // Profiles that link to the same folder are read once.
        let Ok(resolved) = root.path.canonicalize() else {
            continue;
        };
        if read.contains(&resolved) {
            continue;
        }
        read.push(resolved);
        let Ok(entries) = std::fs::read_dir(root.path.join(&folder)) else {
            continue;
        };
        for entry in entries.flatten().take(MAX_PROJECT_ENTRIES) {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
                continue;
            };
            if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                newest = Some((modified, path));
            }
        }
    }
    let (_, path) = newest.ok_or(Error::NoTranscript)?;
    find_in(roots, &Session::Path(path), false)
}

/// Whether `file`, just opened from `resolved`, is still what `resolved`
/// names: not swapped for a symlink or another file since it was resolved.
#[cfg(unix)]
fn is_same_file(file: &File, resolved: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), std::fs::symlink_metadata(resolved)) {
        (Ok(opened), Ok(named)) => {
            named.is_file() && opened.dev() == named.dev() && opened.ino() == named.ino()
        }
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_same_file(file: &File, resolved: &Path) -> bool {
    std::fs::symlink_metadata(resolved).is_ok_and(|named| named.is_file())
        && file.metadata().is_ok_and(|opened| opened.is_file())
}

pub(super) fn open(path: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // A FIFO swapped in after a caller checked the path must not block
    // waiting for a writer; the same-file check then refuses it.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        rustix::fs::OFlags::NONBLOCK.bits() as i32,
    );
    let file = options.open(path).map_err(|source| Error::Read {
        path: path.to_owned(),
        source,
    })?;
    if !is_same_file(&file, path) {
        return Err(Error::Outside);
    }
    Ok(file)
}

/// The last `limit` bytes of a resolved transcript, from the start of a
/// line: a cut first line is dropped. Bytes, not text, as the cut may fall
/// inside a character.
pub(crate) fn tail(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let mut file = open(path)?;
    let len = file.metadata().map_err(read)?.len();
    let start = len.saturating_sub(limit);
    file.seek(SeekFrom::Start(start)).map_err(read)?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).map_err(read)?;
    if start > 0 {
        let from = bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |at| at + 1);
        bytes.drain(..from);
    }
    Ok(bytes)
}

/// The first `limit` bytes of a resolved transcript, up to the end of its
/// last whole line: a line the bound cuts is dropped.
pub(crate) fn head(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open(path)?
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
    if bytes.len() as u64 == limit {
        let end = bytes
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |at| at + 1);
        bytes.truncate(end);
    }
    Ok(bytes)
}
