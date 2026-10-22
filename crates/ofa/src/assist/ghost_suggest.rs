//! AI command ghost-text and contextual suggestions.
//!
//! Provides inline completion ahead of the cursor based on project markers
//! (Cargo.toml, package.json, git) and common developer commands.

#![allow(dead_code)]

/// An auto-suggestion for the terminal or prompt input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub(crate) prefix: String,
    pub(crate) completion: String,
    pub(crate) description: String,
}

impl Suggestion {
    /// The full command with suggestion accepted.
    pub(crate) fn full_command(&self) -> String {
        format!("{}{}", self.prefix, self.completion)
    }
}

struct KnownCommand {
    pattern: &'static str,
    description: &'static str,
    requires_git: bool,
    requires_cargo: bool,
    requires_npm: bool,
}

const COMMAND_CANDIDATES: &[KnownCommand] = &[
    KnownCommand {
        pattern: "git status",
        description: "Show working tree status",
        requires_git: true,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "git diff",
        description: "Show changes between commits or tree",
        requires_git: true,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "git checkout",
        description: "Switch branches or restore files",
        requires_git: true,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "git pull",
        description: "Fetch and integrate with remote",
        requires_git: true,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "git push",
        description: "Update remote refs and objects",
        requires_git: true,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "cargo check",
        description: "Analyze current package for errors",
        requires_git: false,
        requires_cargo: true,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "cargo test",
        description: "Run workspace unit and integration tests",
        requires_git: false,
        requires_cargo: true,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "cargo build",
        description: "Compile current workspace",
        requires_git: false,
        requires_cargo: true,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "pnpm dev",
        description: "Start local development server",
        requires_git: false,
        requires_cargo: false,
        requires_npm: true,
    },
    KnownCommand {
        pattern: "pnpm build",
        description: "Build production bundle",
        requires_git: false,
        requires_cargo: false,
        requires_npm: true,
    },
    KnownCommand {
        pattern: "npm run dev",
        description: "Run dev script",
        requires_git: false,
        requires_cargo: false,
        requires_npm: true,
    },
    KnownCommand {
        pattern: "npm test",
        description: "Run npm test runner",
        requires_git: false,
        requires_cargo: false,
        requires_npm: true,
    },
    KnownCommand {
        pattern: "ofa remote open",
        description: "Open remote phone pairing",
        requires_git: false,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "ofa remote close",
        description: "Stop remote access",
        requires_git: false,
        requires_cargo: false,
        requires_npm: false,
    },
    KnownCommand {
        pattern: "ofa assist",
        description: "Run assistant prompt",
        requires_git: false,
        requires_cargo: false,
        requires_npm: false,
    },
];

/// Suggests the best command completion for a given partial input line.
pub(crate) fn suggest_command(
    partial: &str,
    has_git: bool,
    has_cargo: bool,
    has_npm: bool,
) -> Option<Suggestion> {
    let trimmed = partial.trim_start();
    if trimmed.is_empty() {
        return None;
    }

    for candidate in COMMAND_CANDIDATES {
        if candidate.requires_git && !has_git {
            continue;
        }
        if candidate.requires_cargo && !has_cargo {
            continue;
        }
        if candidate.requires_npm && !has_npm {
            continue;
        }

        if let Some(rest) = candidate.pattern.strip_prefix(trimmed) {
            if !rest.is_empty() {
                return Some(Suggestion {
                    prefix: partial.to_string(),
                    completion: rest.to_string(),
                    description: candidate.description.to_string(),
                });
            }
        }
    }

    None
}
