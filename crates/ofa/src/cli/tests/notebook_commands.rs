use super::*;
use control::{ControlCommand, NotebookCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> ControlCommand {
    parse(args).unwrap().command
}

#[test]
fn notebook_lists_by_default_and_takes_filters() {
    let list = |kind: Option<&str>, find: Option<&str>, all| {
        ControlCommand::Notebook(NotebookCommand::List {
            kind: kind.map(str::to_owned),
            find: find.map(str::to_owned),
            all,
        })
    };
    assert_eq!(command(&["notebook"]), list(None, None, false));
    assert_eq!(
        command(&[
            "notebook", "list", "--kind", "task", "--find", "release", "--all"
        ]),
        list(Some("task"), Some("release"), true)
    );
}

#[test]
fn notebook_add_takes_unquoted_words_and_options() {
    assert_eq!(
        command(&[
            "notebook", "add", "--kind", "prompt", "--title", "Review", "check", "the", "diff"
        ]),
        ControlCommand::Notebook(NotebookCommand::Add {
            kind: Some("prompt".into()),
            title: Some("Review".into()),
            text: Some("check the diff".into()),
        })
    );
    // No words: the text is read from standard input.
    assert_eq!(
        command(&["notebook", "add"]),
        ControlCommand::Notebook(NotebookCommand::Add {
            kind: None,
            title: None,
            text: None,
        })
    );
}

#[test]
fn notebook_verbs_that_name_a_note_need_its_id() {
    let id = || "ship-it-abc123".to_owned();
    for (verb, expected) in [
        (
            "done",
            NotebookCommand::Done {
                id: id(),
                done: true,
            },
        ),
        (
            "reopen",
            NotebookCommand::Done {
                id: id(),
                done: false,
            },
        ),
        (
            "pin",
            NotebookCommand::Pin {
                id: id(),
                pinned: true,
            },
        ),
        (
            "unpin",
            NotebookCommand::Pin {
                id: id(),
                pinned: false,
            },
        ),
        ("rm", NotebookCommand::Remove { id: id() }),
        ("show", NotebookCommand::Show { id: id() }),
    ] {
        assert_eq!(
            command(&["notebook", verb, "ship-it-abc123"]),
            ControlCommand::Notebook(expected),
            "{verb}"
        );
        assert!(
            matches!(
                parse(&["notebook", verb]),
                Err(CliError::MissingArgument { .. })
            ),
            "{verb}"
        );
    }
    assert_eq!(
        command(&["notebook", "path"]),
        ControlCommand::Notebook(NotebookCommand::Path { id: None })
    );
    assert!(matches!(
        parse(&["notebook", "send"]),
        Err(CliError::UnknownCommand {
            family: "notebook",
            ..
        })
    ));
}
