use crate::remote::files::{KEEP, clean, keep_in};

#[test]
fn a_sent_name_is_cleaned_so_it_cannot_leave_its_directory() {
    assert_eq!(clean("report.pdf"), "report.pdf");
    assert_eq!(clean("../../etc/passwd"), "_.._etc_passwd");
    assert_eq!(clean("my notes (1).txt"), "my_notes__1_.txt");
    assert_eq!(clean(".hidden"), "hidden");
    assert_eq!(clean(""), "file");
    assert_eq!(clean(&"a".repeat(500)).len(), 80);
}

#[test]
fn a_kept_file_has_its_bytes_and_only_this_user_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = keep_in(dir.path(), "notes.txt", b"hello").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    assert!(path.starts_with(dir.path()));
    assert!(path.to_string_lossy().ends_with("-notes.txt"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn only_the_newest_files_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    for n in 0..KEEP + 5 {
        keep_in(dir.path(), &format!("f{n}"), b"x").unwrap();
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), KEEP);
}
