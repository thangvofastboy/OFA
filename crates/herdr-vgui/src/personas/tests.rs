#![allow(clippy::unwrap_used)]
use super::*;
use std::collections::HashSet;

/// Bodies go to agents on every dispatch, so each stays small.
const MAX_BODY: usize = 6 * 1024;

#[test]
fn ids_are_unique_sorted_and_kebab_case() {
    let ids: Vec<&str> = all().iter().map(|persona| persona.id).collect();
    let unique: HashSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "duplicate persona id");
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted, "the table keeps ids sorted");
    for id in ids {
        assert!(
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{id} is not kebab case"
        );
    }
}

#[test]
fn every_persona_is_complete_and_bounded() {
    assert!(!all().is_empty());
    for persona in all() {
        assert!(!persona.name.trim().is_empty(), "{}", persona.id);
        assert!(!persona.description.trim().is_empty(), "{}", persona.id);
        assert!(
            persona.body.trim_start().starts_with("# "),
            "{} body starts with its heading",
            persona.id
        );
        assert!(
            persona.body.len() <= MAX_BODY,
            "{} body is {} bytes",
            persona.id,
            persona.body.len()
        );
        assert!(
            !persona.body.contains("```"),
            "{} body carries no example code",
            persona.id
        );
    }
}

#[test]
fn find_returns_the_persona_or_nothing() {
    for persona in all() {
        assert_eq!(find(persona.id), Some(persona));
    }
    assert_eq!(find("no-such-persona"), None);
    assert_eq!(find(""), None);
    assert_eq!(find("Code-Reviewer"), None, "ids are exact");
}

#[test]
fn a_role_goes_ahead_of_the_prompt_and_never_replaces_it() {
    let prompt = "Implement this issue.\nKeep the safeguards.";
    assert_eq!(with_role(None, prompt), prompt);
    let persona = find("code-reviewer").unwrap();
    let text = with_role(Some(persona), prompt);
    assert!(text.starts_with("Your role\n"));
    assert!(text.ends_with(prompt), "the prompt follows whole");
    let role = text.find("# Code Reviewer").unwrap();
    let rest = text.find(prompt).unwrap();
    assert!(role < rest);
    assert!(text.contains("takes precedence"));
}
