#![allow(clippy::expect_used)]

use crate::{
    orchestrator::{
        actions::Action,
        linear::{self, IssueEdit},
    },
    policy::Intent,
};
use secrecy::SecretString;

fn key() -> SecretString {
    linear::valid("lin_api_test").expect("a valid key")
}

#[test]
fn an_edit_sends_only_the_fields_it_changes() {
    let edit = IssueEdit {
        title: Some("  New title ".into()),
        priority: Some(2),
        ..IssueEdit::default()
    };
    let input = edit.input().expect("a valid edit");
    assert_eq!(input["title"], "New title");
    assert_eq!(input["priority"], 2);
    assert!(input.get("description").is_none());
}

#[test]
fn an_empty_description_clears_it() {
    let edit = IssueEdit {
        description: Some("   ".into()),
        ..IssueEdit::default()
    };
    assert_eq!(edit.input().expect("an edit")["description"], "");
}

#[test]
fn an_edit_with_nothing_in_it_or_a_blank_title_is_refused_before_any_request() {
    assert!(matches!(
        IssueEdit::default().input(),
        Err(linear::Error::Empty)
    ));
    let blank = IssueEdit {
        title: Some("  ".into()),
        ..IssueEdit::default()
    };
    assert!(matches!(blank.input(), Err(linear::Error::Empty)));
    assert!(matches!(
        linear::update_issue(&key(), "id", &blank),
        Err(linear::Error::Empty)
    ));
}

#[test]
fn limits_are_counted_in_characters_and_the_priority_scale_ends_at_four() {
    let long = IssueEdit {
        title: Some("é".repeat(linear::MAX_TITLE + 1)),
        ..IssueEdit::default()
    };
    assert!(matches!(long.input(), Err(linear::Error::TooLong("title"))));
    let fits = IssueEdit {
        title: Some("é".repeat(linear::MAX_TITLE)),
        ..IssueEdit::default()
    };
    assert!(fits.input().is_ok());
    let long_text = IssueEdit {
        description: Some("x".repeat(linear::MAX_TEXT + 1)),
        ..IssueEdit::default()
    };
    assert!(matches!(
        long_text.input(),
        Err(linear::Error::TooLong("description"))
    ));
    let priority = IssueEdit {
        priority: Some(5),
        ..IssueEdit::default()
    };
    assert!(matches!(priority.input(), Err(linear::Error::Priority(5))));
}

#[test]
fn a_comment_is_trimmed_and_must_have_text_within_the_limit() {
    assert_eq!(linear::comment_text("  hello \n").expect("text"), "hello");
    for blank in ["", "  ", "\n\t"] {
        assert!(matches!(
            linear::comment_text(blank),
            Err(linear::Error::Empty)
        ));
        assert!(matches!(
            linear::add_comment(&key(), "id", blank),
            Err(linear::Error::Empty)
        ));
    }
    assert!(matches!(
        linear::comment_text(&"x".repeat(linear::MAX_TEXT + 1)),
        Err(linear::Error::TooLong("comment"))
    ));
}

#[test]
fn each_mutation_is_read_by_its_own_field_and_success_flag() {
    let ok = br#"{"data":{"issueArchive":{"success":true}}}"#;
    assert!(linear::parse_success(ok, 200, "issueArchive", "archive the issue").is_ok());
    let refused = br#"{"data":{"issueArchive":{"success":false}}}"#;
    assert!(linear::parse_success(refused, 200, "issueArchive", "archive the issue").is_err());
    // Another mutation's answer is no answer to this one.
    assert!(linear::parse_success(ok, 200, "commentCreate", "add the comment").is_err());
    let graphql = br#"{"errors":[{"message":"not allowed"}]}"#;
    assert!(matches!(
        linear::parse_success(graphql, 200, "issueArchive", "archive the issue"),
        Err(linear::Error::Graphql(ref text)) if text == "not allowed"
    ));
}

#[test]
fn editing_commenting_and_archiving_are_user_only_writes_on_no_run() {
    let actions = [
        Action::LinearEdit {
            id: "ENG-12".into(),
            edit: IssueEdit::default(),
        },
        Action::LinearComment {
            id: "ENG-12".into(),
            text: "looking".into(),
        },
        Action::LinearArchive {
            id: "ENG-12".into(),
        },
    ];
    for action in actions {
        assert_eq!(action.intent(), Intent::LinearWrite);
        assert_eq!(action.run(), None);
    }
}
