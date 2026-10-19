use super::*;
use control::{ControlCommand, LessonPick, LessonsCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => invocation,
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
