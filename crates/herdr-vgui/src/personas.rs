//! Bundled personas: coding roles, adapted from agency-agents (MIT; see
//! `assets/personas/NOTICE.md`), that a dispatch or a fan-out lane may put
//! ahead of an agent's prompt.
//!
//! A persona's name and description are interface labels, shown through
//! [`tr`](crate::i18n::tr). Its body stays English: agents read it.

use crate::i18n::trk;

/// One bundled persona. Every field is compiled in, so a persona is always
/// complete and its body is bounded by the files shipped.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Persona {
    /// Stable identifier, used by the command line and saved choices.
    pub(crate) id: &'static str,
    /// English label; show it with `tr`.
    pub(crate) name: &'static str,
    pub(crate) emoji: Option<&'static str>,
    /// English one-line summary; show it with `tr`.
    pub(crate) description: &'static str,
    /// The role text an agent reads, in Markdown.
    pub(crate) body: &'static str,
}

/// Declares every persona once; its body is `assets/personas/<id>.md`.
macro_rules! personas {
    ($($id:literal { name: $name:expr, emoji: $emoji:expr, description: $description:expr $(,)? })*) => {
        const PERSONAS: &[Persona] = &[$(
            Persona {
                id: $id,
                name: $name,
                emoji: $emoji,
                description: $description,
                body: include_str!(concat!("../assets/personas/", $id, ".md")),
            },
        )*];
    };
}

personas! {
    // keep-sorted start
    "api-designer" {
        name: trk("API Designer"),
        emoji: Some("🔌"),
        description: trk("Contract-first APIs: consistent, versioned, bounded, and safe to retry"),
    }
    "backend-architect" {
        name: trk("Backend Architect"),
        emoji: Some("🏗️"),
        description: trk("Server-side design: data models, contracts, reliability, and observability"),
    }
    "code-reviewer" {
        name: trk("Code Reviewer"),
        emoji: Some("👁️"),
        description: trk("Specific, prioritized review of correctness, security, and maintainability"),
    }
    "database-optimizer" {
        name: trk("Database Optimizer"),
        emoji: Some("🗄️"),
        description: trk("Schemas, indexes, query plans, and safe reversible migrations"),
    }
    "devops-automator" {
        name: trk("DevOps Automator"),
        emoji: Some("⚙️"),
        description: trk("Reproducible CI/CD, infrastructure as code, and safe deployments"),
    }
    "frontend-developer" {
        name: trk("Frontend Developer"),
        emoji: Some("🖥️"),
        description: trk("Accessible, responsive, fast user interfaces and components"),
    }
    "minimal-change-engineer" {
        name: trk("Minimal Change Engineer"),
        emoji: Some("🪡"),
        description: trk("The smallest diff that solves the task, ideal for legacy code"),
    }
    "mobile-app-builder" {
        name: trk("Mobile App Builder"),
        emoji: Some("📲"),
        description: trk("Native-feeling iOS and Android apps that work offline"),
    }
    "performance-engineer" {
        name: trk("Performance Engineer"),
        emoji: Some("⏱️"),
        description: trk("Measure, profile, fix the bottleneck, and prove the improvement"),
    }
    "security-engineer" {
        name: trk("Security Engineer"),
        emoji: Some("🔐"),
        description: trk("Threat modeling and secure code review with concrete fixes"),
    }
    "technical-writer" {
        name: trk("Technical Writer"),
        emoji: Some("📚"),
        description: trk("Accurate developer docs, guides, and references with tested examples"),
    }
    "test-automation-engineer" {
        name: trk("Test Automation Engineer"),
        emoji: Some("🎭"),
        description: trk("Deterministic, isolated tests that cover failure paths"),
    }
    // keep-sorted end
}

/// Every bundled persona, sorted by id.
pub(crate) fn all() -> &'static [Persona] {
    PERSONAS
}

/// The persona with identifier `id`, if one is bundled.
pub(crate) fn find(id: &str) -> Option<&'static Persona> {
    PERSONAS.iter().find(|persona| persona.id == id)
}

/// `prompt` with `persona`'s role ahead of it, or `prompt` unchanged when
/// there is none. The role never replaces the prompt: the instructions after
/// it, safeguards included, still apply in full.
pub(crate) fn with_role(persona: Option<&Persona>, prompt: &str) -> String {
    let Some(persona) = persona else {
        return prompt.to_owned();
    };
    format!(
        "Your role\n\nWork in the following role. It shapes how you approach the task; every instruction after it still applies in full and takes precedence.\n\n{}\n\n---\n\n{prompt}",
        persona.body.trim()
    )
}

#[cfg(test)]
mod tests;
