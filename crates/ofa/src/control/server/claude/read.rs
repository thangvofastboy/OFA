//! One bounded read of a pane's Claude Code session: Herdr's record of it,
//! then its transcript, memory files, skills and configured connectors. Opens
//! files, so only ever off the UI thread. Only names, sizes and counts leave.
use crate::{
    claude_session::{
        self,
        context::{self, Breakdown as Split},
        environ, gather,
        gather::Gathered,
        launches,
        locate::{ConfigOrigin, Located},
    },
    control::protocol::{
        ErrorCode,
        claude::{
            Breakdown, ConnectorRow, FoundBy, MAX_CONNECTORS, MAX_NOTES, Profile, Status,
            WindowSize,
        },
    },
    remote::{pane_get, pane_processes},
};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error("The pane has no folder to look for the session's files in")]
    NoCwd,
    #[error("This computer's home folder is unknown")]
    NoHome,
    #[error("The session has no reply yet, so it has no context to show")]
    NoReply,
    /// Herdr's own words for why the pane could not be described.
    #[error("Herdr could not describe pane {pane}: {why}")]
    Pane { pane: String, why: String },
    #[error(transparent)]
    Session(#[from] claude_session::Error),
}

impl Error {
    pub(super) fn code(&self) -> ErrorCode {
        use claude_session::Error as Session;
        match self {
            Self::NoReply | Self::Session(Session::NotClaude | Session::NoTranscript) => {
                ErrorCode::NotFound
            }
            Self::NoCwd | Self::NoHome | Self::Pane { .. } | Self::Session(_) => ErrorCode::Failed,
        }
    }
}

pub(super) fn read(daemon: &Path, boot_id: Option<&str>, pane_id: &str) -> Result<Status, Error> {
    let gathered = gather_pane(daemon, boot_id, pane_id)?;
    report(pane_id, &gathered)
}

pub(super) fn read_activity(
    daemon: &Path,
    boot_id: Option<&str>,
    pane_id: &str,
) -> Result<claude_session::activity::Activity, Error> {
    let gathered = gather_pane(daemon, boot_id, pane_id)?;
    Ok(gathered.activity)
}

fn gather_pane(daemon: &Path, boot_id: Option<&str>, pane_id: &str) -> Result<Gathered, Error> {
    let pane = pane_get(daemon, pane_id).map_err(|failure| Error::Pane {
        pane: pane_id.to_owned(),
        why: match failure {
            crate::remote::ApiFailure::Busy => "Herdr is busy".to_owned(),
            crate::remote::ApiFailure::Unavailable => "Herdr did not answer".to_owned(),
            crate::remote::ApiFailure::NotFound(why) | crate::remote::ApiFailure::Refused(why) => {
                why
            }
        },
    })?;
    let home = crate::config::home().map_err(|_| Error::NoHome)?;
    let roots = claude_session::allowed_roots(crate::cost::claude_roots(), &home);
    let cwd = pane_cwd(&pane).ok_or(Error::NoCwd)?;
    let launch = launch_of(&pane, daemon, boot_id, pane_id);
    gather::gather(
        &home,
        &roots,
        gather::Pane {
            cwd: Some(cwd),
            info: Some(&pane),
            launch: launch.as_deref(),
        },
        // Asked only when nothing earlier in the order settles the folder.
        // Only Linux can read a process's environment, so elsewhere Herdr is
        // not asked at all.
        || {
            #[cfg(target_os = "linux")]
            {
                let info = pane_processes(daemon, pane_id).ok()?;
                gather::process_config(&info, environ::read)
            }
            #[cfg(not(target_os = "linux"))]
            None
        },
    )
    .map_err(Into::into)
}

/// The config folder OFA started the pane's agent with. Herdr reuses pane
/// ids and restarts: a record counts only for the same terminal and the
/// daemon boot the window shows, and without a boot there is none.
fn launch_of(
    pane: &serde_json::Value,
    daemon: &Path,
    boot_id: Option<&str>,
    pane_id: &str,
) -> Option<std::path::PathBuf> {
    pane["terminal_id"]
        .as_str()
        .zip(boot_id)
        .and_then(|(terminal, boot)| launches::config_dir(daemon, pane_id, terminal, boot))
}

/// The folder the pane's agent runs in, as the drawer takes it: the
/// foreground process's, else the pane's own.
fn pane_cwd(pane: &serde_json::Value) -> Option<&str> {
    pane["foreground_cwd"]
        .as_str()
        .or_else(|| pane["cwd"].as_str())
}

fn report(pane: &str, gathered: &Gathered) -> Result<Status, Error> {
    let located = &gathered.located;
    let (memory_tokens, memory_files) = gathered.memory;
    let (skill_tokens, skills) = gathered.skills;
    let context = context::context(
        &gathered.head,
        &gathered.tail,
        memory_tokens,
        skill_tokens,
        None,
    )
    .ok_or(Error::NoReply)?;
    let mut notes: Vec<String> = Vec::new();
    // `gather` kept only the repository's own connectors for a session whose
    // config folder is unknown; the reader is told why.
    if located.ambiguous {
        notes.push(
            "Profile unknown (shared projects folder): showing the repository's connectors only"
                .to_owned(),
        );
    }
    notes.extend(
        gathered
            .configured
            .notes
            .iter()
            .map(|note| crate::cleanup::clip(&note.to_string())),
    );
    notes.truncate(MAX_NOTES);
    let total = gathered.configured.connectors.len();
    let rows = gathered
        .configured
        .connectors
        .iter()
        .take(MAX_CONNECTORS)
        .map(|connector| ConnectorRow {
            name: connector.name.clone(),
            scope: connector.scope,
            transport: connector.transport,
        })
        .collect();
    Ok(Status {
        autocompact: context.buffer.map(|buffer| buffer.0),
        breakdown: match context.breakdown {
            Split::Split {
                memory,
                messages,
                skills,
                system_and_tools,
            } => Breakdown::Split {
                estimated: true,
                memory: memory.0,
                messages: messages.0,
                skills: skills.0,
                system_and_tools: system_and_tools.0,
            },
            Split::Whole(reason) => Breakdown::Whole {
                reason,
                total: context.used,
            },
        },
        connectors: rows,
        connectors_omitted: total.saturating_sub(MAX_CONNECTORS),
        found_by: gathered.fallback.then_some(FoundBy::NewestInFolder),
        free: context.free.map(|free| free.0),
        memory_files,
        model: context.model,
        notes,
        pane: pane.to_owned(),
        profile: profile(located),
        skills,
        used: context.used,
        window: context.window.map(|window| WindowSize {
            inferred: window.inferred,
            tokens: window.tokens,
        }),
    })
}

fn profile(located: &Located) -> Profile {
    if located.ambiguous {
        return Profile::Unknown;
    }
    match &located.config.origin {
        ConfigOrigin::Default => Profile::Default,
        ConfigOrigin::Dir => Profile::Dir,
        ConfigOrigin::Profile(name) => Profile::Swap { name: name.clone() },
    }
}

#[cfg(test)]
mod tests;
