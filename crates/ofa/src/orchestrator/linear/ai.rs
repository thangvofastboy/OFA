//! Asking the Claude Code session on this machine about Linear issues: which
//! of a shortlist look related to one, and a short summary of one. Claude runs
//! non-interactively with every tool turned off, so it can only read the text
//! it is given and answer. Its answer is free text: anything that is not the
//! expected shape is "no answer", never an instruction, and identifiers it
//! names are checked against the shortlist before they are used.
//!
//! Issue text leaves the machine only after the user agrees for this run of
//! the app (see [`Consent`]); callers run these on a worker.

use super::super::Item;
use serde::Deserialize;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const PROGRAM: &str = "claude";
/// `-p` answers once and exits. `--tools ""` removes the built-in tools, and
/// the two flags after it keep the user's own setup out: no MCP server (an
/// issue's text could otherwise ask Claude to call a tool such as a Linear
/// one) and no settings, so none of the user's hooks or plugins run on the
/// issue text. `--bare` would do both but also drops the signed-in session.
pub(crate) const ARGS: [&str; 7] = [
    "-p",
    "--tools",
    "",
    "--strict-mcp-config",
    "--setting-sources",
    "",
    "--no-session-persistence",
];
const TIMEOUT: Duration = Duration::from_secs(180);
/// Characters of an issue's description sent, and bytes of an answer read.
const DESCRIPTION_LIMIT: usize = 2_000;
const OUTPUT_LIMIT: u64 = 64 * 1024;
/// Related issues returned at most.
const RELATED_LIMIT: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Claude Code is not installed or not signed in")]
    Unavailable,
    #[error("Claude Code gave no usable answer")]
    NoAnswer,
    #[error("issue text may not be sent to Claude Code until the user agrees")]
    NeedsConsent,
    #[error("Claude Code could not be started: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("Claude Code took too long to answer")]
    Timeout,
}

/// Whether the user has agreed, for this run of the app, that issue text goes
/// to Claude Code. Not stored anywhere.
#[derive(Debug, Default)]
pub(crate) struct Consent(bool);

/// The agreement of this run of the app, shared by every orchestrator view.
static SESSION_CONSENT: AtomicBool = AtomicBool::new(false);

impl Consent {
    /// What the user has agreed to so far in this run of the app.
    pub(crate) fn session() -> Self {
        Self(SESSION_CONSENT.load(Ordering::Relaxed))
    }

    /// The user agreed: issue text may go to Claude Code until the app quits.
    pub(crate) fn grant_session() {
        SESSION_CONSENT.store(true, Ordering::Relaxed);
    }

    pub(crate) fn granted(&self) -> bool {
        self.0
    }

    fn require(&self) -> Result<(), Error> {
        if self.0 {
            Ok(())
        } else {
            Err(Error::NeedsConsent)
        }
    }
}

/// Whether `claude` starts here. Decided once per run of the app.
pub(crate) fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        let mut command = Command::new(PROGRAM);
        // An app started from the Dock has not the shell's PATH.
        crate::login_env::apply(&mut command);
        command
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// What Claude answers to `prompt`. For callers that send text the user typed
/// themselves, so no consent is asked; run it off the UI thread.
pub(crate) fn ask(prompt: &str) -> Result<String, Error> {
    run(PROGRAM, prompt)
}

/// The identifiers in `candidates` that Claude finds related to `focus`,
/// most related first.
pub(crate) fn related(
    consent: &Consent,
    candidates: &[Item],
    focus: &Item,
) -> Result<Vec<String>, Error> {
    consent.require()?;
    let answer = run(PROGRAM, &related_prompt(candidates, focus))?;
    parse_related(&answer, candidates)
}

/// A short summary of `focus`.
pub(crate) fn brief(consent: &Consent, focus: &Item) -> Result<String, Error> {
    consent.require()?;
    let prompt = format!(
        "Summarize this issue in at most five short lines, in the language it is written in. \
         Reply with the summary only.\n\n{}",
        describe(focus)
    );
    let answer = run(PROGRAM, &prompt)?;
    let text = answer.trim();
    if text.is_empty() {
        return Err(Error::NoAnswer);
    }
    Ok(text.to_owned())
}

fn describe(item: &Item) -> String {
    let description: String = item
        .description
        .as_deref()
        .unwrap_or_default()
        .chars()
        .take(DESCRIPTION_LIMIT)
        .collect();
    format!("{}: {}\n{}", item.identifier, item.title, description)
}

fn related_prompt(candidates: &[Item], focus: &Item) -> String {
    let mut prompt = String::from(
        "Below is one Linear issue, then a list of other issues. Reply with a JSON array of the \
         identifiers from the list that are duplicates of, or closely related to, the first \
         issue, most related first. Use only identifiers from the list. Reply with the JSON \
         array only, for example [\"ENG-1\",\"ENG-2\"], or [] when none are related.\n\n\
         ISSUE\n",
    );
    prompt.push_str(&describe(focus));
    prompt.push_str("\n\nLIST\n");
    for item in candidates {
        prompt.push_str(&format!("{}: {}\n", item.identifier, item.title));
    }
    prompt
}

/// The identifiers in `text` that are also in `candidates`, in the order
/// given, at most [`RELATED_LIMIT`]. Anything that is not a JSON array of
/// strings is no answer.
pub(crate) fn parse_related(text: &str, candidates: &[Item]) -> Result<Vec<String>, Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Identifiers(Vec<String>);
    let body = text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let Identifiers(named) = serde_json::from_str(body).map_err(|_| Error::NoAnswer)?;
    let mut found: Vec<String> = Vec::new();
    for name in named {
        let known = candidates.iter().any(|item| item.identifier == name);
        if known && !found.contains(&name) {
            found.push(name);
        }
        if found.len() == RELATED_LIMIT {
            break;
        }
    }
    Ok(found)
}

/// Runs `program` with the prompt on stdin and returns what it printed. The
/// prompt never goes through a shell. A run that exceeds [`TIMEOUT`] is killed.
pub(crate) fn run(program: &str, prompt: &str) -> Result<String, Error> {
    let mut command = Command::new(program);
    crate::login_env::apply(&mut command);
    let mut child = command
        .args(ARGS)
        // A neutral directory, so Claude does not load a repository's
        // CLAUDE.md into the prompt it answers.
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(Error::Spawn)?;
    // Taking stdin and dropping it at the end of the statement closes it.
    let written = child
        .stdin
        .take()
        .ok_or(Error::NoAnswer)
        .and_then(|mut stdin| stdin.write_all(prompt.as_bytes()).map_err(Error::Spawn));
    if let Err(error) = written {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let mut stdout = child.stdout.take().ok_or(Error::NoAnswer)?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = (&mut stdout).take(OUTPUT_LIMIT).read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait().map_err(Error::Spawn)? {
            Some(status) => {
                let text = reader.join().unwrap_or_default();
                return if status.success() {
                    Ok(text)
                } else {
                    Err(Error::NoAnswer)
                };
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Timeout);
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}
