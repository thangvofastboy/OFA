//! Git reads the cache check's folders as paths, never as pathspec magic.
use super::*;
use crate::cleanup::caches::git_allows;

#[test]
fn a_folder_named_like_pathspec_magic_is_read_as_a_path() {
    let (_temp, root) = repo();
    // Both are ignored; only the oddly named one tracks a file.
    fs::write(root.join(".gitignore"), "nm/\n:(top)nm/\n").unwrap();
    touch(&root, "nm/a.js");
    touch(&root, ":(top)nm/tracked.js");
    git_in(&root, &["add", "-f", ":(literal):(top)nm/tracked.js"]);
    let root = root.to_str().unwrap();
    assert_eq!(git_allows(root, &[":(top)nm", "nm"]).unwrap(), ["nm"]);
}
