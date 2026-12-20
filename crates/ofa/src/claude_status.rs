//! The Claude Code session used last, for the status bar: its model, the effort
//! set for that model, the advisor model, and the context the last reply held.
//! Read from `~/.claude` on a background task, never on the UI thread.
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime},
};

#[cfg(test)]
mod tests;

/// How often the session is read again; the status bar only repaints on a change.
pub(crate) const INTERVAL: Duration = Duration::from_secs(5);
/// The tail of a transcript read for its last main-thread reply. A reply's
/// line is far smaller; the first line of the tail may be cut and is skipped,
/// as may the character the cut lands in.
const TAIL: u64 = 256 * 1024;
/// How long the newest transcript found is trusted before every project is
/// walked again; a session started elsewhere shows within this time.
const RESCAN: Duration = Duration::from_secs(30);
/// The most directory entries, projects and files together, one walk reads.
const MAX_ENTRIES: usize = 100_000;

/// The newest transcript the last walk found, shared by every window's poll.
static NEWEST: Mutex<Option<Newest>> = Mutex::new(None);

struct Newest {
    projects: PathBuf,
    path: PathBuf,
    scanned: Instant,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    model: Option<String>,
    effort: Option<String>,
    advisor: Option<String>,
    context: Option<u64>,
    profile: Option<String>,
}

impl Status {
    /// The claude-swap profile in use, if claude-swap is set up.
    pub(crate) fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }

    /// The last reply's share of its model's window, 0..=100; `None` when the
    /// model's window is unknown. Read per call, so a compaction past a 200K
    /// default may drop the inferred 1M tier back; accepted.
    pub(crate) fn context_percent(&self) -> Option<f32> {
        let used = self.context?;
        let window = crate::claude_session::window_size::window_size(self.model.as_deref()?, used)?;
        Some((used as f64 * 100. / window.tokens.max(1) as f64).min(100.) as f32)
    }

    /// The whole label as one string; the bar draws its parts separately.
    #[cfg(test)]
    pub(crate) fn label(&self) -> Option<String> {
        let mut parts = self.head_parts();
        if let Some(label) = self.context_label() {
            parts.push(label);
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// The label without the context figure, which the bar draws on its own.
    pub(crate) fn head_label(&self) -> Option<String> {
        let parts = self.head_parts();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// The whole label as the status bar shows it, for the phone: the model,
    /// effort and advisor, then the context of the last reply.
    pub(crate) fn full_label(&self) -> Option<String> {
        let mut parts = self.head_parts();
        if let Some(label) = self.context_label() {
            parts.push(label);
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    pub(crate) fn context_label(&self) -> Option<String> {
        self.context
            .map(|context| format!("ctx {}", tokens(context)))
    }

    fn head_parts(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(model) = &self.model {
            parts.push(pretty_model(model));
        }
        if let Some(effort) = &self.effort {
            parts.push(effort.clone());
        }
        if let Some(advisor) = &self.advisor {
            parts.push(format!("advisor {}", pretty_model(advisor)));
        }
        parts
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    model_settings: BTreeMap<String, ModelSetting>,
    advisor_model: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ModelSetting {
    effort_level: Option<String>,
}

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
}

/// Reads the newest session under `home/.claude`. Missing files give an empty
/// status, so a machine without Claude Code shows nothing.
pub(crate) fn read(home: &Path) -> Status {
    let claude = home.join(".claude");
    let mut status = Status::default();
    if let Some(transcript) = newest_transcript(&claude.join("projects"))
        && let Some(last) = last_reply(&transcript)
    {
        status.model = last.model;
        status.context = last.context;
    }
    let settings = fs::read_to_string(claude.join("settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default();
    status.effort = status
        .model
        .as_ref()
        .and_then(|model| settings.model_settings.get(model))
        .and_then(|setting| setting.effort_level.clone());
    status.advisor = settings.advisor_model;
    status.profile = crate::claude_swap::current(home);
    status
}

/// The most recently written transcript, one directory level under
/// `projects`. A whole walk runs at most every [`RESCAN`]; in between the
/// last one found is kept while it still exists.
fn newest_transcript(projects: &Path) -> Option<PathBuf> {
    let mut cache = NEWEST.lock().unwrap_or_else(PoisonError::into_inner);
    newest_cached(&mut cache, projects, Instant::now())
}

fn newest_cached(cache: &mut Option<Newest>, projects: &Path, now: Instant) -> Option<PathBuf> {
    if let Some(found) = cache.as_ref()
        && found.projects == projects
        && now.saturating_duration_since(found.scanned) < RESCAN
        && found.path.is_file()
    {
        return Some(found.path.clone());
    }
    let path = walk(projects);
    *cache = path.clone().map(|path| Newest {
        projects: projects.to_owned(),
        path,
        scanned: now,
    });
    path
}

/// Every transcript under `projects`, read up to [`MAX_ENTRIES`] entries.
fn walk(projects: &Path) -> Option<PathBuf> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    let mut seen = 0;
    for project in fs::read_dir(projects).ok()?.flatten() {
        seen += 1;
        if seen > MAX_ENTRIES {
            break;
        }
        let Ok(files) = fs::read_dir(project.path()) else {
            continue;
        };
        for file in files.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                break;
            }
            let path = file.path();
            if path.extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Ok(modified) = file.metadata().and_then(|meta| meta.modified()) else {
                continue;
            };
            if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                newest = Some((modified, path));
            }
        }
    }
    newest.map(|(_, path)| path)
}

struct Reply {
    model: Option<String>,
    context: Option<u64>,
}

/// The last main-thread assistant reply in the transcript's tail.
fn last_reply(path: &Path) -> Option<Reply> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    // Bytes, not a string: the cut may split a character, which must not
    // lose the whole tail.
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    // A tail that starts inside the file starts inside a line.
    let text = if start > 0 {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    } else {
        &text
    };
    text.lines().rev().find_map(reply)
}

fn reply(line: &str) -> Option<Reply> {
    let line: Line = serde_json::from_str(line).ok()?;
    if line.kind.as_deref() != Some("assistant") || line.sidechain {
        return None;
    }
    let message = line.message?;
    let usage = message.usage?;
    let context = [
        usage.input_tokens,
        usage.cache_creation_input_tokens,
        usage.cache_read_input_tokens,
    ]
    .into_iter()
    .flatten()
    .fold(0u64, u64::saturating_add);
    Some(Reply {
        model: message.model,
        context: Some(context),
    })
}

/// `claude-sonnet-5-5` reads as `Sonnet 5.5`; a bare alias such as `fable` as `Fable`.
pub(crate) fn pretty_model(id: &str) -> String {
    let id = id.strip_prefix("claude-").unwrap_or(id);
    let mut words: Vec<&str> = id.split('-').collect();
    let mut version = Vec::new();
    while words.len() > 1 && words.last().is_some_and(|word| word.parse::<u32>().is_ok()) {
        version.insert(0, words.pop().unwrap_or_default());
    }
    let name = words.join(" ");
    let mut name: Vec<char> = name.chars().collect();
    if let Some(first) = name.first_mut() {
        *first = first.to_ascii_uppercase();
    }
    let name: String = name.into_iter().collect();
    if version.is_empty() {
        name
    } else {
        format!("{name} {}", version.join("."))
    }
}

/// `262123` reads as `262k`, and small counts as themselves.
fn tokens(count: u64) -> String {
    if count >= 1000 {
        format!("{}k", (count + 500) / 1000)
    } else {
        count.to_string()
    }
}
