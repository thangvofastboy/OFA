#![allow(clippy::unwrap_used)]
use super::*;
use crate::test_tempdir::private_tempdir;

fn fake_image(dir: &Path, name: &str) -> PathBuf {
    let image = dir.join(name);
    std::fs::write(&image, b"AppImage").unwrap();
    image
}

#[test]
fn only_an_existing_absolute_appimage_counts() {
    let dir = private_tempdir().unwrap();
    let existing = fake_image(dir.path(), "ofa.appimage");
    let mount = dir.path().join("mount");
    let loaded = mount.join("usr/bin/ofa");
    let found = |appimage: &OsStr| image(Some(appimage), Some(mount.as_os_str()), Some(&loaded));
    assert_eq!(found(OsStr::new("")), None);
    assert_eq!(found(OsStr::new("ofa.appimage")), None);
    assert_eq!(found(dir.path().join("gone").as_os_str()), None);
    assert_eq!(found(existing.as_os_str()), Some(existing.clone()));
    assert_eq!(image(None, Some(mount.as_os_str()), Some(&loaded)), None);
}

/// A build started from a Herdr pane inherits the app's `APPIMAGE` and
/// `APPDIR` but is not the image, and must not name it or write a launcher.
#[test]
fn a_child_of_the_app_is_not_the_image() {
    let dir = private_tempdir().unwrap();
    let existing = fake_image(dir.path(), "ofa.appimage");
    let mount = dir.path().join("mount");
    let elsewhere = dir.path().join("target/debug/ofa");
    let appimage = Some(existing.as_os_str());
    assert_eq!(
        image(appimage, Some(mount.as_os_str()), Some(&elsewhere)),
        None
    );
    assert_eq!(image(appimage, None, Some(&elsewhere)), None);
    assert_eq!(image(appimage, Some(mount.as_os_str()), None), None);
}

#[cfg(unix)]
mod launcher {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_launcher_is_written_executable_and_runs_the_image() {
        let home = private_tempdir().unwrap();
        let image = fake_image(home.path(), "it's ofa.appimage");
        let placed = install(home.path(), &image).unwrap().unwrap();
        assert_eq!(placed, home.path().join(".local/bin/ofa"));
        let contents = std::fs::read_to_string(&placed).unwrap();
        assert!(contents.starts_with("#!/bin/sh\n"));
        assert!(contents.contains(MARKER));
        let quoted = herdr_client::shell_quote(image.to_str().unwrap());
        assert!(contents.ends_with(&format!("exec {quoted} \"$@\"\n")));
        let mode = std::fs::metadata(&placed).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert!(
            !std::fs::read_dir(placed.parent().unwrap())
                .unwrap()
                .any(|entry| entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".ofa.new"))
        );
    }

    #[test]
    fn a_launcher_already_in_place_is_kept_and_a_moved_image_rewrites_it() {
        let home = private_tempdir().unwrap();
        let image = fake_image(home.path(), "ofa.appimage");
        let placed = install(home.path(), &image).unwrap().unwrap();
        let first = std::fs::metadata(&placed).unwrap().modified().unwrap();
        assert_eq!(install(home.path(), &image).unwrap(), Some(placed.clone()));
        assert_eq!(
            std::fs::metadata(&placed).unwrap().modified().unwrap(),
            first
        );
        let moved = fake_image(home.path(), "moved.appimage");
        assert_eq!(install(home.path(), &moved).unwrap(), Some(placed.clone()));
        let contents = std::fs::read_to_string(&placed).unwrap();
        assert!(contents.contains("moved.appimage"));
        assert!(!contents.contains("'ofa.appimage'"));
    }

    #[test]
    fn the_users_own_file_is_left_alone() {
        let home = private_tempdir().unwrap();
        let image = fake_image(home.path(), "ofa.appimage");
        let path = file(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let theirs = "#!/bin/sh\nexec /opt/ofa \"$@\"\n";
        std::fs::write(&path, theirs).unwrap();
        assert_eq!(install(home.path(), &image).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        // A binary, or a symlink to the image, is theirs too.
        std::fs::write(&path, [0xff, 0xfe, 0x00, b'x']).unwrap();
        assert_eq!(install(home.path(), &image).unwrap(), None);
        assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe, 0x00, b'x']);
    }

    #[test]
    fn a_failure_to_write_names_the_launcher() {
        let home = private_tempdir().unwrap();
        let image = fake_image(home.path(), "ofa.appimage");
        // `.local` as a file blocks creating `.local/bin`.
        std::fs::write(home.path().join(".local"), b"").unwrap();
        let error = install(home.path(), &image).unwrap_err();
        let crate::Error::Launcher(Error::Write { path, source }) = error else {
            panic!("unexpected error: {error}");
        };
        assert_eq!(path, file(home.path()));
        assert_ne!(source.kind(), io::ErrorKind::NotFound);
    }
}
