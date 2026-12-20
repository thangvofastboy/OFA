#![allow(clippy::unwrap_used)]

use super::*;

mod context_percent;
mod transcript;

#[test]
fn model_ids_read_as_names_and_versions() {
    assert_eq!(pretty_model("claude-sonnet-5-5"), "Sonnet 5.5");
    assert_eq!(pretty_model("claude-fable-5-1"), "Fable 5.1");
    assert_eq!(pretty_model("fable"), "Fable");
    assert_eq!(pretty_model("claude-opus"), "Opus");
}

#[test]
fn token_counts_round_to_thousands() {
    assert_eq!(tokens(262_123), "262k");
    assert_eq!(tokens(999), "999");
    assert_eq!(tokens(1_500), "2k");
}

#[test]
fn label_joins_only_what_is_known() {
    let empty = Status::default();
    assert_eq!(empty.label(), None);
    let status = Status {
        model: Some("claude-sonnet-5-5".into()),
        effort: Some("medium".into()),
        advisor: Some("fable".into()),
        context: Some(262_123),
        profile: None,
    };
    assert_eq!(
        status.label().as_deref(),
        Some("Sonnet 5.5 · medium · advisor Fable · ctx 262k")
    );
}

#[test]
fn a_main_thread_reply_is_read_and_side_threads_are_skipped() {
    let main = r#"{"type":"assistant","isSidechain":false,"message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":2,"cache_creation_input_tokens":1000,"cache_read_input_tokens":3000}}}"#;
    let side = r#"{"type":"assistant","isSidechain":true,"message":{"model":"claude-haiku-5-5","usage":{"input_tokens":1,"cache_read_input_tokens":1}}}"#;
    let user = r#"{"type":"user","message":{"content":"hi"}}"#;
    let text = format!("{main}\n{side}\n{user}\n");
    let found = text.lines().rev().find_map(reply).unwrap();
    assert_eq!(found.model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(found.context, Some(4002));
}

#[test]
fn a_cut_first_line_is_skipped_not_fatal() {
    let cut = r#"ly"}}"#;
    assert!(reply(cut).is_none());
}

#[test]
fn reads_effort_for_the_model_and_the_advisor_from_settings() {
    let home = std::env::temp_dir().join(format!("ofa-claude-status-{}", std::process::id()));
    let projects = home.join(".claude/projects/demo");
    fs::create_dir_all(&projects).unwrap();
    fs::write(
        projects.join("s.jsonl"),
        r#"{"type":"assistant","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":5}}}"#,
    )
    .unwrap();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"modelSettings":{"claude-sonnet-5-5":{"effortLevel":"high"}},"advisorModel":"fable"}"#,
    )
    .unwrap();
    let status = read(&home);
    fs::remove_dir_all(&home).ok();
    assert_eq!(
        status.label().as_deref(),
        Some("Sonnet 5.5 · high · advisor Fable · ctx 5")
    );
}
