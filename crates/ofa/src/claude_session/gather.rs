//! One bounded read of a pane's session, shared by the drawer and
//! `ofa claude status`: which transcript, which config folder (settled as
//! `config_dir` orders it), the start and end of the transcript, and the
//! sizes and servers the estimates and connector rows need. Socket-free:
//! callers ask Herdr for the pane and its processes, so this stays testable.
use super::{
    Error, Result,
    activity::{self, Activity},
    config_dir,
    connectors::{self, Configured},
    context::{self, Head, Tail},
    environ::ProcessConfig,
    locate::{self, Located, Root},
    memory,
};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The most foreground processes of a pane looked at for `claude`.
const MAX_PROCESSES: usize = 64;
/// The most `claude` processes whose environment one resolve reads.
const MAX_READ_PROCESSES: usize = 8;

/// What Herdr and OFA know of the pane, as the caller asked for it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pane<'a> {
    /// The folder the pane's agent runs in.
    pub(crate) cwd: Option<&'a str>,
    /// Herdr's `pane.get` object, when it answered.
    pub(crate) info: Option<&'a Value>,
    /// The config folder OFA started the pane's agent with (`launches`).
    pub(crate) launch: Option<&'a Path>,
}

/// A session found and read.
#[derive(Debug)]
pub(crate) struct Gathered {
    /// The plan, sub-agents, shells and changed files the transcript shows.
    pub(crate) activity: Activity,
    /// The servers its config scopes list. Only the project scope when the
    /// config folder is unknown (`located.ambiguous`).
    pub(crate) configured: Configured,
    /// Found as the newest transcript for the cwd, not named by Herdr.
    pub(crate) fallback: bool,
    pub(crate) head: Head,
    pub(crate) located: Located,
    /// The memory files' estimated tokens, and how many there are. Only the
    /// project's when the config folder is unknown (`located.ambiguous`).
    pub(crate) memory: (u64, usize),
    /// The checkout the cwd is in.
    pub(crate) repo: Option<PathBuf>,
    /// What Herdr named the session by, to tell when it changes.
    pub(crate) session_key: Option<String>,
    /// The skills' estimated tokens, and how many there are. Only the
    /// project's when the config folder is unknown.
    pub(crate) skills: (u64, usize),
    pub(crate) tail: Tail,
}

/// The pane's transcript: the one Herdr names when its agent is Claude
/// Code, else the newest for its cwd when Herdr names no agent (labelled a
/// fallback). A pane Herdr says runs another agent has none.
pub(crate) fn locate_pane(roots: &[Root], pane: Pane<'_>) -> Result<(Located, bool)> {
    if let Some(info) = pane.info {
        match locate::session_of(info) {
            Ok(session) => return Ok((locate::find(roots, &session)?, false)),
            Err(Error::NotClaude)
                if info["agent"]
                    .as_str()
                    .is_some_and(|agent| agent != "claude") =>
            {
                return Err(Error::NotClaude);
            }
            Err(_) => {}
        }
    }
    let cwd = pane.cwd.ok_or(Error::NoTranscript)?;
    Ok((locate::newest_for_cwd(roots, cwd)?, true))
}

/// What Herdr names a pane's agent session by: its id or transcript path.
pub(crate) fn session_key(info: &Value) -> Option<String> {
    info["agent_session"]["value"].as_str().map(str::to_owned)
}

/// Each `claude` process in a `pane.process_info` answer: its pid, and the
/// name Herdr gave it. A process counts when its name or its first
/// argument's file name is `claude`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn claude_processes(info: &Value) -> Vec<(u32, String)> {
    let Some(processes) = info["foreground_processes"].as_array() else {
        return Vec::new();
    };
    processes
        .iter()
        .take(MAX_PROCESSES)
        .filter(|process| {
            process["name"].as_str() == Some("claude")
                || process["argv"][0]
                    .as_str()
                    .and_then(|argv0| Path::new(argv0).file_name())
                    .is_some_and(|name| name == "claude")
        })
        .filter_map(|process| {
            let pid = u32::try_from(process["pid"].as_u64()?).ok()?;
            Some((pid, process["name"].as_str()?.to_owned()))
        })
        .collect()
}

/// The config folder the pane's `claude` processes run with, read for each
/// by `read` (pid, name), for at most [`MAX_READ_PROCESSES`] of them.
/// `None` when there is none, when one cannot be read, when there are more,
/// or when they disagree: the session then stays ambiguous. Folders are
/// compared as they resolve, so one spelled two ways agrees.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn process_config(
    info: &Value,
    mut read: impl FnMut(u32, &str) -> Option<ProcessConfig>,
) -> Option<ProcessConfig> {
    let processes = claude_processes(info);
    if processes.len() > MAX_READ_PROCESSES {
        return None;
    }
    let mut agreed: Option<ProcessConfig> = None;
    for (pid, name) in processes {
        let config = match read(pid, &name)? {
            ProcessConfig::Dir(dir) => ProcessConfig::Dir(dir.canonicalize().unwrap_or(dir)),
            ProcessConfig::Unset => ProcessConfig::Unset,
        };
        match &agreed {
            Some(seen) if *seen != config => return None,
            _ => agreed = Some(config),
        }
    }
    agreed
}

/// Reads the pane's session under `home`. `process` gives the pane's
/// `claude` process's config folder, and is called only when nothing
/// before it in `config_dir`'s order settles it.
pub(crate) fn gather(
    home: &Path,
    roots: &[Root],
    pane: Pane<'_>,
    process: impl FnOnce() -> Option<ProcessConfig>,
) -> Result<Gathered> {
    let (located, fallback) = locate_pane(roots, pane)?;
    let located = config_dir::settle(roots, located, pane.launch, process);
    let head = context::read_head(&located)?;
    let tail = context::read_tail(&located)?;
    let activity = activity::read(&located)?;
    let cwd = pane.cwd.map(Path::new);
    let repo = cwd.and_then(memory::repo_root);
    // With the config folder unknown, its own memory and skills might be
    // another profile's: only the project's count then. Files a CLAUDE.md
    // imports (`@path`) are never counted, user-level or not: only the
    // files Claude Code loads by name are sized.
    let user_level = !located.ambiguous;
    let user_memory = [
        located.config.dir.join("CLAUDE.md"),
        located.config.dir.join("rules"),
    ];
    let memory: Vec<_> = cwd
        .map_or_else(Vec::new, |cwd| {
            memory::memory_files(&located.config.dir, cwd, located.transcript.parent())
        })
        .into_iter()
        .filter(|file| user_level || !user_memory.iter().any(|user| file.path.starts_with(user)))
        .collect();
    let mut skill_roots = Vec::new();
    if user_level {
        skill_roots.push(located.config.dir.join("skills"));
    }
    skill_roots.extend(
        repo.as_ref()
            .map(|repo| repo.join(".claude").join("skills")),
    );
    let skills = memory::skills(&skill_roots);
    let configured = if located.ambiguous {
        connectors::project_only(repo.as_deref())
    } else {
        connectors::configured(
            &located.config.state_file(home),
            repo.as_deref(),
            pane.cwd.unwrap_or_default(),
        )
    };
    Ok(Gathered {
        activity,
        configured,
        fallback,
        head,
        memory: (memory.iter().map(|file| file.tokens).sum(), memory.len()),
        repo,
        session_key: pane.info.and_then(session_key),
        skills: (skills.iter().map(|(_, tokens)| tokens).sum(), skills.len()),
        tail,
        located,
    })
}
