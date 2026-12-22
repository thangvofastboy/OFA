//! A Herdr checkout at the home folder or above offers nothing itself:
//! removal never takes the home folder as a repository, so each such row
//! could only fail.
use super::*;
use crate::cleanup::caches::scan_root;
use std::time::{Duration, Instant};

#[test]
fn a_checkout_at_or_above_the_home_folder_offers_nothing() {
    let (_temp, root) = repo();
    fs::write(root.join(".gitignore"), "__pycache__/\n").unwrap();
    touch(&root, "__pycache__/m.pyc");
    let later = Instant::now() + Duration::from_secs(30);
    let found = |home: Option<&Path>| {
        scan_root(&root, home, later, &|| false)
            .unwrap()
            .caches
            .len()
    };
    assert_eq!(found(None), 1);
    assert_eq!(found(Some(Path::new("/nonexistent/ofa-test/home"))), 1);
    assert_eq!(found(Some(&root)), 0);
    assert_eq!(found(Some(&root.join("u"))), 0);
}
