use super::*;
use crate::lessons::Kind;
use control::{ControlCommand, LessonPick, LessonsCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn lessons_lists_by_default_adds_and_forgets() {
    assert_eq!(
        parse(&["lessons"]).unwrap().command,
        ControlCommand::Lessons(LessonsCommand::List { repo: None })
    );
    assert_eq!(
        parse(&["lessons", "add", "run fmt first"]).unwrap().command,
        ControlCommand::Lessons(LessonsCommand::Add {
            kind: Kind::Fact,
            repo: None,
            text: "run fmt first".into()
        })
    );
    assert_eq!(
        parse(&["lessons", "forget", "2", "--repo", "/r"])
            .unwrap()
            .command,
        ControlCommand::Lessons(LessonsCommand::Forget {
            repo: Some("/r".into()),
            which: LessonPick::Number(2)
        })
    );
    assert_eq!(
        parse(&["lessons", "forget", "--all"]).unwrap().command,
        ControlCommand::Lessons(LessonsCommand::Forget {
            repo: None,
            which: LessonPick::All
        })
    );
}

#[test]
fn lessons_refuses_a_missing_text_or_number() {
    assert!(parse(&["lessons", "add"]).is_err());
    assert!(parse(&["lessons", "forget", "x"]).is_err());
    assert!(parse(&["lessons", "wipe"]).is_err());
}

#[test]
fn lessons_search_takes_the_words() {
    assert_eq!(
        parse(&["lessons", "search", "cargo", "fmt"])
            .unwrap()
            .command,
        ControlCommand::Lessons(LessonsCommand::Search {
            repo: None,
            query: "cargo fmt".into(),
        })
    );
    assert!(parse(&["lessons", "search"]).is_err());
}

#[test]
fn lessons_add_takes_a_kind_and_refuses_an_unknown_one() {
    assert_eq!(
        parse(&[
            "lessons",
            "add",
            "--kind",
            "gotcha",
            "cargo test needs --locked in CI"
        ])
        .unwrap()
        .command,
        ControlCommand::Lessons(LessonsCommand::Add {
            kind: Kind::Gotcha,
            repo: None,
            text: "cargo test needs --locked in CI".into(),
        })
    );
    assert!(parse(&["lessons", "add", "--kind", "rule", "x"]).is_err());
    assert!(parse(&["lessons", "add", "--kind"]).is_err());
}

#[test]
fn lessons_edit_takes_a_number_and_the_words() {
    assert_eq!(
        parse(&["lessons", "edit", "3", "run", "just", "ci"])
            .unwrap()
            .command,
        ControlCommand::Lessons(LessonsCommand::Edit {
            number: 3,
            repo: None,
            text: "run just ci".into(),
        })
    );
    assert!(parse(&["lessons", "edit", "3"]).is_err());
    assert!(parse(&["lessons", "edit", "x", "text"]).is_err());
}
