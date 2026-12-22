//! The walk skips every root the home groups protect, read from the same
//! list, so none is walked and offered twice.
use super::*;

#[test]
fn every_protected_root_but_home_is_skipped() {
    let (_temp, home) = home();
    let env = |name: &str| (name == "HOME").then(|| home.clone().into_os_string());
    let dirs = Dirs::from_env(env).unwrap();
    for root in dirs.protected() {
        if root.starts_with(&home) {
            fs::create_dir_all(root).unwrap();
        }
    }
    let skip = skip_top(&dirs, &home, None);
    for root in dirs.protected() {
        let Ok(root) = root.canonicalize() else {
            continue;
        };
        assert_eq!(skip.contains(&root), root != home, "{root:?}: {skip:?}");
    }
}
