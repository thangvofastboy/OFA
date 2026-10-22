#![allow(clippy::expect_used)]

use super::*;
use crate::orchestrator::linear::{self, AiError, Consent};

fn linear_source() -> SourceKey {
    SourceKey {
        provider: Provider::Linear,
        host: "linear.app".into(),
        repository: "ENG".into(),
    }
}

fn candidates() -> Vec<Item> {
    let source = linear_source();
    // The shared helper names an item `#<native id>`; Linear's own identifier
    // is the native id itself, as `Node::into_item` sets it.
    ["ENG-1", "ENG-2", "ENG-3"]
        .iter()
        .map(|id| Item {
            identifier: (*id).into(),
            ..item(&source, id, "Title")
        })
        .collect()
}

#[test]
fn related_keeps_only_known_identifiers_in_the_order_given() {
    let found = linear::parse_related(r#"["ENG-3","ENG-9","ENG-1","ENG-3"]"#, &candidates())
        .expect("an answer");
    assert_eq!(found, ["ENG-3", "ENG-1"]);
}

#[test]
fn related_accepts_a_fenced_json_answer() {
    let found = linear::parse_related("```json\n[\"ENG-2\"]\n```", &candidates()).expect("answer");
    assert_eq!(found, ["ENG-2"]);
}

#[test]
fn an_answer_that_is_not_a_json_array_is_no_answer() {
    for text in [
        "",
        "Sure! ENG-1 is related.",
        "{\"ids\":[\"ENG-1\"]}",
        "[1,2]",
    ] {
        let error = linear::parse_related(text, &candidates()).expect_err("no answer");
        assert!(matches!(error, AiError::NoAnswer), "{text:?}");
    }
}

#[test]
fn nothing_is_sent_before_the_user_agrees() {
    let focus = item(&linear_source(), "ENG-1", "Title");
    let consent = Consent::default();
    assert!(!consent.granted());
    let error = linear::related(&consent, &candidates(), &focus).expect_err("needs consent");
    assert!(matches!(error, AiError::NeedsConsent));
    let error = linear::brief(&consent, &focus).expect_err("needs consent");
    assert!(matches!(error, AiError::NeedsConsent));
}

#[test]
fn a_missing_program_is_a_spawn_error() {
    let error = linear::run("ofa-no-such-program-for-tests", "hello").expect_err("no program");
    assert!(matches!(error, AiError::Spawn(_)));
}

#[cfg(unix)]
#[test]
fn a_program_that_prints_json_is_read_and_one_that_fails_is_no_answer() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().expect("a temp dir");
    let write = |name: &str, body: &str| {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\ncat >/dev/null\n{body}\n")).expect("write script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make executable");
        path
    };
    let good = write("good", r#"printf '["ENG-1"]'"#);
    let text = linear::run(good.to_str().expect("utf-8 path"), "prompt").expect("an answer");
    assert_eq!(text, r#"["ENG-1"]"#);
    let bad = write("bad", "exit 3");
    let error = linear::run(bad.to_str().expect("utf-8 path"), "prompt").expect_err("a failure");
    assert!(matches!(error, AiError::NoAnswer));
}

#[test]
fn claude_runs_without_the_users_tools_mcp_servers_or_settings() {
    let args = linear::ARGS;
    assert!(args.contains(&"-p"));
    assert!(args.contains(&"--strict-mcp-config"));
    assert!(args.windows(2).any(|pair| pair == ["--tools", ""]));
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--setting-sources", ""])
    );
}

#[test]
fn analysis_and_comment_drafts_need_the_users_agreement_first() {
    let focus = item(&linear_source(), "ENG-7", "Fix login");
    let none = Consent::default();
    assert!(matches!(
        linear::analyze(&none, &focus),
        Err(AiError::NeedsConsent)
    ));
    assert!(matches!(
        linear::draft_comment(&none, &focus),
        Err(AiError::NeedsConsent)
    ));
}

#[test]
fn a_draft_is_a_json_title_and_description_trimmed_and_bounded() {
    let draft = linear::parse_draft(
        "```json\n{\"title\": \"  Fix login  \", \"description\": \"Steps\"}\n```",
    )
    .expect("a draft");
    assert_eq!(draft.title, "Fix login");
    assert_eq!(draft.description, "Steps");
    let long = format!("{{\"title\": \"{}\"}}", "t".repeat(400));
    let draft = linear::parse_draft(&long).expect("a draft");
    assert_eq!(draft.title.chars().count(), 255);
    assert!(draft.description.is_empty());
}

#[test]
fn an_answer_without_a_title_or_as_plain_text_is_no_draft() {
    for answer in [
        "",
        "not json",
        "{\"title\": \"  \"}",
        "{\"description\": \"x\"}",
    ] {
        assert!(
            matches!(linear::parse_draft(answer), Err(AiError::NoAnswer)),
            "{answer:?}"
        );
    }
}

#[test]
fn drafting_an_issue_needs_the_users_agreement_first() {
    assert!(matches!(
        linear::draft_issue(&Consent::default(), "ENG", "fix the login button"),
        Err(AiError::NeedsConsent)
    ));
}
