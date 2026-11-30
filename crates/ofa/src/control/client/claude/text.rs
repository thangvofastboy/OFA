//! A pane's Claude session as lines for a person. Every figure that is an
//! estimate says so; nothing is read from the transcript's text.
use crate::{
    claude_session::{
        connectors::{Scope, Transport},
        context::Unusable,
    },
    control::protocol::claude::{Breakdown, FoundBy, Profile, Status, WindowSize},
};
use std::fmt::Write as _;

/// A token count: `842`, `56.0k`, `1.00M`.
fn tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", n as f64 / 1_000.0),
        _ => format!("{:.2}M", n as f64 / 1_000_000.0),
    }
}

/// An estimated count, marked with "≈".
fn estimated(n: u64) -> String {
    format!("\u{2248} {}", tokens(n))
}

fn window(window: WindowSize) -> String {
    // A window inferred from usage is a lower bound.
    if window.inferred {
        format!("\u{2265} {}", tokens(window.tokens))
    } else {
        tokens(window.tokens)
    }
}

fn why(reason: Unusable) -> &'static str {
    match reason {
        Unusable::AboveTotal => "the first reply held more than the last",
        Unusable::Compacted => "the session was compacted",
        Unusable::NoFirstTurn => "the session's first reply was not found",
        Unusable::OtherModel => "the first reply was another model's",
        Unusable::Resumed => "the session was resumed",
    }
}

fn profile(profile: &Profile) -> String {
    match profile {
        Profile::Default => "default".into(),
        Profile::Dir => "CLAUDE_CONFIG_DIR folder".into(),
        Profile::Swap { name } => name.clone(),
        Profile::Unknown => "unknown (shared projects folder)".into(),
    }
}

fn scope(scope: Scope) -> &'static str {
    match scope {
        Scope::Live => "live",
        Scope::Local => "local",
        Scope::Project => "project",
        Scope::User => "user",
    }
}

fn transport(transport: Transport) -> &'static str {
    match transport {
        Transport::Http => "http",
        Transport::Sse => "sse",
        Transport::Stdio => "stdio",
        Transport::Unknown => "unknown",
    }
}

pub(super) fn status(status: &Status) -> String {
    let mut out = format!("Claude Code session in pane {}", status.pane);
    if status.found_by == Some(FoundBy::NewestInFolder) {
        out.push_str(" (newest session in this folder)");
    }
    let _ = writeln!(out, "\nModel: {}", status.model);
    let _ = writeln!(out, "Profile: {}", profile(&status.profile));
    let _ = write!(out, "Context: {} used", tokens(status.used));
    match status.window {
        Some(size) => {
            let _ = write!(out, " of {}", window(size));
            if let Some(percent) = status.used.saturating_mul(100).checked_div(size.tokens) {
                let _ = write!(out, " ({percent}%)");
            }
        }
        None => out.push_str(" (window unknown)"),
    }
    if let Some(free) = status.free {
        let _ = write!(out, ", free {}", estimated(free));
    }
    if let Some(buffer) = status.autocompact {
        let _ = write!(out, ", autocompact buffer {}", estimated(buffer));
    }
    out.push('\n');
    match status.breakdown {
        Breakdown::Split {
            memory,
            messages,
            skills,
            system_and_tools,
            ..
        } => {
            let _ = writeln!(out, "Breakdown (estimated):");
            for (label, n) in [
                ("System prompt and tools", system_and_tools),
                ("Memory files", memory),
                ("Skills", skills),
                ("Messages", messages),
            ] {
                let _ = writeln!(out, "  {label:<24} {}", estimated(n));
            }
        }
        Breakdown::Whole { reason, total } => {
            let _ = writeln!(
                out,
                "Session so far: {} (no split: {})",
                tokens(total),
                why(reason)
            );
        }
    }
    let _ = writeln!(
        out,
        "Memory files: {}  Skills: {}",
        status.memory_files, status.skills
    );
    if status.connectors.is_empty() {
        out.push_str("Connectors: none configured\n");
    } else {
        let _ = writeln!(out, "Connectors (configured):");
        for connector in &status.connectors {
            let _ = writeln!(
                out,
                "  {}  {}  {}",
                connector.name,
                scope(connector.scope),
                transport(connector.transport)
            );
        }
        if status.connectors_omitted > 0 {
            let _ = writeln!(out, "  ... and {} more", status.connectors_omitted);
        }
    }
    for note in &status.notes {
        let _ = writeln!(out, "Note: {note}");
    }
    out.truncate(out.trim_end().len());
    out
}
