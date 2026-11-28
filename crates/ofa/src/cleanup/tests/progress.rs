use super::*;
use crate::cleanup::{
    Unavailable,
    remove::{Item, Message, Progress, command_line},
};

fn item(path: &str) -> Item {
    let mut report = Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    report.worktrees.prune.push(fixtures::Prune {
        entries: vec!["gone".into()],
        repo: path.into(),
    });
    report.items().remove(0)
}

fn next(done: usize, item: &Item) -> Message {
    Message::Next {
        done,
        item: item.clone(),
        total: 2,
    }
}

fn running(command: Option<&str>, item: &Item) -> Message {
    Message::Running {
        command: command.map(str::to_owned),
        item: item.clone(),
    }
}

#[test]
fn a_command_is_kept_for_the_item_it_runs_for_until_it_returns() {
    let (first, second) = (item("/r/one"), item("/r/two"));
    let mut latest = None;
    Progress::follow(&mut latest, running(Some("git early"), &first));
    assert_eq!(latest, None, "a command before its item is dropped");

    Progress::follow(&mut latest, next(0, &first));
    Progress::follow(&mut latest, running(Some("git prune one"), &first));
    let step = latest.clone().unwrap();
    assert_eq!((step.done, step.total), (0, 2));
    assert_eq!(step.item, first);
    assert_eq!(step.command.as_deref(), Some("git prune one"));

    let command = |latest: &Option<Progress>| latest.as_ref().and_then(|step| step.command.clone());
    Progress::follow(&mut latest, running(Some("git prune two"), &second));
    Progress::follow(&mut latest, running(None, &second));
    assert_eq!(
        command(&latest).as_deref(),
        Some("git prune one"),
        "another item's command, or its end, is not this item's"
    );

    Progress::follow(&mut latest, running(None, &first));
    assert_eq!(command(&latest), None, "a returned program is not shown");
    assert_eq!(latest.as_ref().map(|step| step.done), Some(0));

    Progress::follow(&mut latest, running(Some("git prune one"), &first));
    Progress::follow(&mut latest, next(1, &second));
    let step = latest.unwrap();
    assert_eq!(step.item, second);
    assert_eq!(step.command, None, "the next item starts with no command");
}

#[test]
fn a_command_line_quotes_only_what_a_shell_would_split() {
    assert_eq!(
        command_line(
            "docker",
            ["--host", "unix:///run/d.sock", "image", "rm", "sha256:aa"]
        ),
        "docker --host unix:///run/d.sock image rm sha256:aa"
    );
    assert_eq!(
        command_line("git", ["-C", "/w/my app", "worktree", "prune"]),
        "git -C '/w/my app' worktree prune"
    );
    assert_eq!(command_line("x", ["it's", ""]), r"x 'it'\''s' ''");
    assert_eq!(command_line("x", ["$HOME", "a;b"]), "x '$HOME' 'a;b'");
}

#[cfg(unix)]
#[test]
fn each_docker_removal_says_its_command_while_it_runs() {
    use super::remove::{HOST, docker_report, fake_docker, tools};
    use crate::{
        cleanup::remove::{Selection, Target},
        pull_request::PullRequest,
    };
    use std::sync::atomic::AtomicBool;

    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path());
    fs::write(temp.path().join("images"), "sha256:aa\nsha256:bb\n").unwrap();
    fs::write(temp.path().join("containers"), "").unwrap();
    fs::write(temp.path().join("volumes"), "").unwrap();
    let report = docker_report();
    let images: Vec<Item> = report
        .items()
        .into_iter()
        .filter(|item| matches!(item.target(), Target::Image { .. }))
        .collect();
    let selection = Selection::new(
        images.clone(),
        &crate::sidebar::layout_tests::snapshot(0),
        |_| None::<&PullRequest>,
    );
    let mut said = Vec::new();
    let outcome = crate::cleanup::remove::remove_with(
        selection,
        tools(&docker),
        &AtomicBool::new(false),
        |message| said.push(message),
    );
    assert_eq!(outcome.done, images);
    let mut latest = None;
    for message in said.iter().cloned() {
        Progress::follow(&mut latest, message);
    }
    assert_eq!(
        latest.map(|step| step.command),
        Some(None),
        "the last command returned, so none is shown"
    );
    let running: Vec<(Option<String>, Item)> = said
        .into_iter()
        .filter_map(|message| match message {
            Message::Running { command, item } => Some((command, item)),
            Message::Next { .. } => None,
        })
        .collect();
    let expected: Vec<(Option<String>, Item)> = images
        .iter()
        .flat_map(|image| {
            let Target::Image { image: found, .. } = image.target() else {
                unreachable!()
            };
            let line = format!("docker --host {HOST} image rm {}", found.id);
            [(Some(line), image.clone()), (None, image.clone())]
        })
        .collect();
    assert_eq!(running, expected);
}
