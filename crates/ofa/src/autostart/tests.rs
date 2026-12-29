#![allow(clippy::unwrap_used)]
use super::linux::{SHIPPED_FOR_TESTS, exec_of, quoted, unit, unit_text};
use super::{Saved, Unit, save, saved};
use std::path::{Path, PathBuf};

#[test]
fn a_program_path_becomes_one_systemd_word_and_reads_back() {
    for path in [
        "/usr/bin/ofa",
        "/home/me/My Apps/OFA.AppImage",
        "/opt/a\"b\\c/100%/$HOME/ofa",
    ] {
        let word = quoted(Path::new(path)).unwrap();
        assert!(word.starts_with('"') && word.ends_with('"'), "{word}");
        // Each `$` and `%` doubled, so systemd expands neither.
        assert!(!word.replace("$$", "").contains('$'), "{word}");
        assert!(!word.replace("%%", "").contains('%'), "{word}");
        let unit = format!("[Service]\nExecStart={word} --headless\n");
        assert_eq!(exec_of(&unit), Some(PathBuf::from(path)), "{word}");
    }
    assert_eq!(quoted(Path::new("relative/ofa")), None);
    assert_eq!(quoted(Path::new("/tmp/a\nExecStartPre=/bin/sh")), None);
}

#[test]
fn a_user_unit_is_the_shipped_one_starting_this_program() {
    let text = unit_text(Path::new("/home/me/OFA.AppImage")).unwrap();
    assert!(text.contains("ExecStart=\"/home/me/OFA.AppImage\" --headless\n"));
    assert!(!text.contains("/usr/bin/ofa"));
    let lines = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| !line.starts_with("ExecStart="))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(lines(&text), lines(SHIPPED_FOR_TESTS));
    assert!(text.contains("KillMode=process"));
}

#[test]
fn the_users_unit_wins_and_a_moved_program_shows() {
    let dir = tempfile::tempdir().unwrap();
    let packaged = dir.path().join("packaged.service");
    let user = dir.path().join("user.service");
    assert_eq!(unit(Some(&user), &packaged), Unit::Missing);
    std::fs::write(&packaged, SHIPPED_FOR_TESTS).unwrap();
    assert_eq!(unit(Some(&user), &packaged), Unit::Packaged);
    let gone = dir.path().join("gone");
    std::fs::write(&user, unit_text(&gone).unwrap()).unwrap();
    assert_eq!(
        unit(Some(&user), &packaged),
        Unit::User {
            exec: gone,
            exists: false
        }
    );
}

#[test]
fn remote_before_login_needs_the_confirm_and_its_switch() {
    let dir = tempfile::tempdir().unwrap();
    // Nothing kept: off, though the switch's default is on.
    assert_eq!(saved(dir.path()), Saved::default());
    assert!(!saved(dir.path()).remote_before_login());
    for (confirmed, switch, allowed) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        let kept = Saved {
            confirmed,
            remote_before_login: switch,
        };
        save(dir.path(), kept).unwrap();
        assert_eq!(saved(dir.path()), kept);
        assert_eq!(kept.remote_before_login(), allowed);
    }
    // A broken file is no confirmation.
    std::fs::write(dir.path().join("autostart.json"), "{\"confirmed\": 1}").unwrap();
    assert!(!saved(dir.path()).confirmed);
}
