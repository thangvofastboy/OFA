//! What the drawer's rows say, from prepared state: pure, so tests check
//! the text without a window.
use super::PrRow;
use crate::{
    claude_session::{
        connectors::{Scope, Transport},
        context::{Breakdown, Context, Unusable},
        locate::{ConfigOrigin, Located},
    },
    extensions::ServerStatus,
    i18n::{tr, trf, trk},
    pull_request::{PullRequest, State},
};

/// One row of the context section, and the hue of its bar, if it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) hue: Option<usize>,
    /// An English label, translated where it is drawn.
    pub(crate) label: &'static str,
    pub(crate) tokens: u64,
}

/// The hue of the autocompact buffer, after the four estimated rows.
const BUFFER_HUE: usize = 4;

/// A token count as the drawer shows it: `830`, `136.5k`, `1M`, `1.2M`.
pub(crate) fn tokens(count: u64) -> String {
    let tenths = |unit: u64| (count + unit / 20) / (unit / 10);
    let short = |tenths: u64, suffix: &str| {
        if tenths.is_multiple_of(10) {
            format!("{}{suffix}", tenths / 10)
        } else {
            format!("{}.{}{suffix}", tenths / 10, tenths % 10)
        }
    };
    if count < 1_000 {
        count.to_string()
    } else if tenths(1_000) < 10_000 {
        short(tenths(1_000), "k")
    } else {
        short(tenths(1_000_000), "M")
    }
}

/// "Used 14% · 136.5k / 1M", or "Used 136.5k" when the window is unknown.
/// A window inferred from usage reads "≥1M".
pub(crate) fn used_line(context: &Context) -> String {
    let used = tokens(context.used);
    match context.window {
        Some(window) if window.tokens > 0 => {
            let percent = (context.used * 100 + window.tokens / 2) / window.tokens;
            let size = if window.inferred {
                format!("≥{}", tokens(window.tokens))
            } else {
                tokens(window.tokens)
            };
            trf("Used {}% · {} / {}", &[&percent, &used, &size])
        }
        _ => trf("Used {}", &[&used]),
    }
}

/// The context rows: the split (or one "Session so far" row), then the
/// buffer and the free space when the window is known.
pub(crate) fn context_rows(context: &Context) -> Vec<Row> {
    let row = |hue, label, tokens| Row { hue, label, tokens };
    let mut rows = match context.breakdown {
        Breakdown::Split {
            memory,
            messages,
            skills,
            system_and_tools,
        } => vec![
            row(Some(0), trk("Messages"), messages.0),
            row(Some(1), trk("System prompt + tools"), system_and_tools.0),
            row(Some(2), trk("Memory files"), memory.0),
            row(Some(3), trk("Skills"), skills.0),
        ],
        Breakdown::Whole(_) => vec![row(Some(0), trk("Session so far"), context.used)],
    };
    if let Some(buffer) = context.buffer {
        rows.push(row(Some(BUFFER_HUE), trk("Autocompact buffer"), buffer.0));
    }
    if let Some(free) = context.free {
        rows.push(row(None, trk("Free space"), free.0));
    }
    rows
}

/// The shares of the window each coloured row takes, for the stacked bar.
pub(crate) fn shares(context: &Context, rows: &[Row]) -> Vec<(usize, f32)> {
    let Some(window) = context.window.filter(|window| window.tokens > 0) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| Some((row.hue?, row.tokens as f32 / window.tokens as f32)))
        .collect()
}

/// Why the context is not split, as the note under it says.
pub(crate) fn whole_reason(reason: Unusable) -> &'static str {
    match reason {
        Unusable::AboveTotal => {
            tr("The first reply held more than the last, so there is no split.")
        }
        Unusable::Compacted => tr("The session was compacted, so there is no split."),
        Unusable::NoFirstTurn => {
            tr("The session's first reply was not found, so there is no split.")
        }
        Unusable::OtherModel => {
            tr("The model changed since the first reply, so there is no split.")
        }
        Unusable::Resumed => tr("The transcript starts mid-session, so there is no split."),
    }
}

/// The profile line of the Environment section.
pub(crate) fn profile(located: &Located) -> String {
    if located.ambiguous {
        return tr("Profile: unknown (shared projects folder)").to_owned();
    }
    if let Some(name) = located.config.profile() {
        return trf("Profile: {}", &[&name]);
    }
    match &located.config.origin {
        ConfigOrigin::Dir => trf("Profile: {}", &[&located.config.dir.display()]),
        ConfigOrigin::Default | ConfigOrigin::Profile(_) => tr("Profile: default").to_owned(),
    }
}

pub(crate) fn scope(scope: Scope) -> &'static str {
    match scope {
        Scope::Live => tr("plugin or claude.ai"),
        Scope::Local => tr("local"),
        Scope::Project => tr("project"),
        Scope::User => tr("user"),
    }
}

pub(crate) fn transport(transport: Transport) -> &'static str {
    match transport {
        Transport::Http => "http",
        Transport::Sse => "sse",
        Transport::Stdio => "stdio",
        Transport::Unknown => "",
    }
}

/// A server's status, or "…" before Refresh has checked it.
pub(crate) fn status(status: Option<ServerStatus>) -> &'static str {
    match status {
        None => "…",
        Some(ServerStatus::Connected) => tr("Connected"),
        Some(ServerStatus::NeedsAuth) => tr("Needs sign-in"),
        Some(ServerStatus::Failed) => tr("Failed"),
        Some(ServerStatus::Unknown) => tr("Unknown"),
    }
}

/// The drawer's copy of a cached pull request: remote text, clipped.
pub(crate) fn pr_row(pr: &PullRequest) -> PrRow {
    const MAX_TITLE: usize = 200;
    PrRow {
        additions: pr.additions,
        changed_files: pr.changed_files,
        checks: pr.checks_summary.chars().take(MAX_TITLE).collect(),
        deletions: pr.deletions,
        number: pr.number,
        state: match pr.state {
            State::Merged => trk("Merged"),
            State::Closed => trk("Closed"),
            _ if pr.is_draft => trk("Draft"),
            _ => trk("Open"),
        },
        title: pr.title.chars().take(MAX_TITLE).collect(),
        url: pr.url.clone(),
    }
}
