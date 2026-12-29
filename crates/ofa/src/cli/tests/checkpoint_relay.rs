use super::*;
use crate::control::{Action, Class, Reason, classify, repo_of};

fn parse(args: &[&str]) -> control::ControlCommand {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

#[test]
fn review_open_requires_repo_and_passes_scope() {
    let against = parse(&["review", "open", "--against", "main", "--repo", "/src/app"]);
    assert_eq!(classify(&against), Class::Act);
    assert_eq!(repo_of(&against), Some(std::path::Path::new("/src/app")));

    let commit = parse(&["review", "open", "--commit", "HEAD~1", "--repo", "/src/app"]);
    assert_eq!(classify(&commit), Class::Act);
    assert_eq!(repo_of(&commit), Some(std::path::Path::new("/src/app")));

    let no_repo = parse(&["review", "open", "--against", "main"]);
    assert_eq!(classify(&no_repo), Class::Refused(Reason::NeedsRepo));
    assert_eq!(repo_of(&no_repo), None);
}

#[test]
fn lessons_edit_requires_repo() {
    let with_repo = parse(&["lessons", "edit", "1", "updated", "--repo", "/src/app"]);
    assert_eq!(classify(&with_repo), Class::Act);
    assert_eq!(repo_of(&with_repo), Some(std::path::Path::new("/src/app")));

    let without_repo = parse(&["lessons", "edit", "1", "updated"]);
    assert_eq!(classify(&without_repo), Class::Refused(Reason::NeedsRepo));
}

#[test]
fn checkpoint_restore_with_id_is_remote_confirm_and_without_is_computer_confirm() {
    let with_id = parse(&["checkpoint", "restore", "0001700000000000"]);
    assert_eq!(
        classify(&with_id),
        Class::RemoteConfirm(Action::RestoreCheckpoint {
            id: "0001700000000000".into(),
        })
    );
    let without_id = parse(&["checkpoint", "restore"]);
    assert_eq!(classify(&without_id), Class::ComputerConfirm);
}
