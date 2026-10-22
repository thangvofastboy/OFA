#![allow(clippy::unwrap_used)]
use super::*;
use crate::notebook::Library;

fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::at(dir.path().join("notebook"));
    (dir, library)
}

fn run(library: &Library, command: NotebookCommand) -> Output {
    notebook_in(library, command).unwrap()
}

fn add(library: &Library, kind: &str, title: &str, text: &str) -> String {
    let output = run(
        library,
        NotebookCommand::Add {
            kind: Some(kind.into()),
            title: Some(title.into()),
            text: Some(text.into()),
        },
    );
    output.json["id"].as_str().unwrap().to_owned()
}

fn list(library: &Library, kind: Option<&str>, find: Option<&str>, all: bool) -> Output {
    run(
        library,
        NotebookCommand::List {
            kind: kind.map(str::to_owned),
            find: find.map(str::to_owned),
            all,
        },
    )
}

#[test]
fn an_empty_notebook_lists_nothing_yet() {
    let (_dir, library) = library();
    let output = list(&library, None, None, false);
    assert_eq!(output.status, crate::control::client::exit::NOTHING);
    assert_eq!(output.json, serde_json::json!([]));
}

#[test]
fn done_tasks_hide_unless_asked_and_filters_narrow() {
    let (_dir, library) = library();
    let task = add(&library, "task", "Ship release", "tag it");
    let prompt = add(&library, "prompt", "Review", "check the diff");
    run(
        &library,
        NotebookCommand::Done {
            id: task.clone(),
            done: true,
        },
    );
    let ids = |output: &Output| -> Vec<String> {
        output
            .json
            .as_array()
            .unwrap()
            .iter()
            .map(|note| note["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        ids(&list(&library, None, None, false)),
        [prompt.clone()].as_slice()
    );
    assert_eq!(ids(&list(&library, None, None, true)).len(), 2);
    assert_eq!(ids(&list(&library, Some("task"), None, true)), [task]);
    assert_eq!(ids(&list(&library, None, Some("diff"), false)), [prompt]);
}

#[test]
fn show_pin_path_and_remove_work_on_the_same_id() {
    let (_dir, library) = library();
    let id = add(&library, "note", "Idea", "first\nsecond");
    let shown = run(&library, NotebookCommand::Show { id: id.clone() });
    assert!(shown.text.contains("first\nsecond"));
    assert_eq!(shown.json["text"], "first\nsecond\n");
    run(
        &library,
        NotebookCommand::Pin {
            id: id.clone(),
            pinned: true,
        },
    );
    assert!(library.get(&id).unwrap().pinned);
    let path = run(
        &library,
        NotebookCommand::Path {
            id: Some(id.clone()),
        },
    );
    assert!(path.text.ends_with(&format!("{id}.md")));
    assert_eq!(
        run(&library, NotebookCommand::Path { id: None }).text,
        library.dir().display().to_string()
    );
    run(&library, NotebookCommand::Remove { id: id.clone() });
    assert!(notebook_in(&library, NotebookCommand::Show { id }).is_err());
}

#[test]
fn a_bad_kind_is_refused() {
    let (_dir, library) = library();
    let refused = notebook_in(
        &library,
        NotebookCommand::List {
            kind: Some("memo".into()),
            find: None,
            all: false,
        },
    );
    assert!(refused.is_err());
}
