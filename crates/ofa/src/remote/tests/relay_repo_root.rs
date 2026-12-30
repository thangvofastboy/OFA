//! `--repo` of a relayed command names the Git top-level of a folder a pane
//! is in, never a parent repository holding it, and never the home folder;
//! a checkout's secrets stay unread.
use super::control_relay::{Phone, refused};
use std::path::Path;

fn git_dir(path: &Path) {
    std::fs::create_dir_all(path.join(".git")).unwrap();
}

#[test]
fn a_parent_repository_of_the_open_checkout_is_refused() {
    let phone = Phone::new(false);
    let outer = tempfile::tempdir().unwrap();
    git_dir(outer.path());
    let inner = outer.path().join("projects/app");
    git_dir(&inner);
    std::fs::create_dir_all(inner.join("src")).unwrap();
    phone.stub.open.lock().unwrap().push(inner.join("src"));
    let outer_repo = outer.path().to_str().unwrap();
    assert!(refused(
        &phone.run(&["lessons", "list", "--repo", outer_repo]),
        "not_open_checkout"
    ));
    let inner_repo = inner.to_str().unwrap();
    assert_eq!(phone.run(&["lessons", "list", "--repo", inner_repo]).0, 200);
}

#[test]
fn a_secret_file_is_refused_before_anything_runs() {
    let phone = Phone::new(true);
    let checkout = tempfile::tempdir().unwrap();
    git_dir(checkout.path());
    phone
        .stub
        .open
        .lock()
        .unwrap()
        .push(checkout.path().to_owned());
    let repo = checkout.path().to_str().unwrap();
    for path in [".env", ".git/config", ".ssh/id_ed25519"] {
        assert!(
            refused(
                &phone.run(&["code", "read", path, "--repo", repo]),
                "secret_path"
            ),
            "{path}"
        );
    }
    assert_eq!(phone.stub.controls.lock().unwrap().len(), 0);
}

#[test]
fn code_read_needs_the_terminal_gate() {
    let phone = Phone::new(false);
    let checkout = tempfile::tempdir().unwrap();
    git_dir(checkout.path());
    phone
        .stub
        .open
        .lock()
        .unwrap()
        .push(checkout.path().to_owned());
    let repo = checkout.path().to_str().unwrap();
    assert!(refused(
        &phone.run(&["code", "read", "README.md", "--repo", repo]),
        "terminal_disabled"
    ));
}

#[test]
fn the_top_level_is_found_from_the_open_folder_and_stops_at_home() {
    use crate::remote::api::control_relay::open_checkout;
    let home = tempfile::tempdir().unwrap();
    git_dir(home.path());
    let notes = home.path().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let home_path = home.path().canonicalize().unwrap();
    // A pane in a plain folder under a home that is itself a repository
    // does not open the home folder.
    assert_eq!(
        open_checkout(&home_path, std::slice::from_ref(&notes), Some(&home_path)),
        None
    );
    let app = home.path().join("app");
    git_dir(&app);
    let deep = app.join("src/bin");
    std::fs::create_dir_all(&deep).unwrap();
    assert_eq!(
        open_checkout(&app, &[deep], Some(&home_path)),
        Some(app.canonicalize().unwrap())
    );
    assert_eq!(
        open_checkout(Path::new("app"), &[notes], Some(&home_path)),
        None
    );
}
