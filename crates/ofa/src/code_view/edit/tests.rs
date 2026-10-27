#![allow(clippy::unwrap_used)]
use super::keys::{Key, key};
use super::write;
use gpui::Modifiers;

fn with(platform: bool, control: bool, alt: bool, shift: bool) -> Modifiers {
    Modifiers {
        platform,
        control,
        alt,
        shift,
        ..Modifiers::default()
    }
}

#[test]
fn shortcuts_follow_the_platform() {
    let mac = cfg!(target_os = "macos");
    let primary = with(mac, !mac, false, false);
    assert_eq!(key("s", primary), Some(Key::Save));
    assert_eq!(key("z", primary), Some(Key::Undo));
    assert_eq!(key("z", with(mac, !mac, false, true)), Some(Key::Redo));
    assert_eq!(key("y", primary), Some(Key::Redo));
    let word = with(false, !mac, mac, false);
    assert_eq!(
        key("left", word),
        Some(Key::Left {
            extend: false,
            word: true
        })
    );
    assert_eq!(key("backspace", word), Some(Key::Backspace { word: true }));
}

#[test]
fn plain_keys_edit_and_letters_are_left_to_the_input_method() {
    let plain = Modifiers::default();
    assert_eq!(key("enter", plain), Some(Key::Newline));
    assert_eq!(key("tab", plain), Some(Key::Indent));
    assert_eq!(
        key("tab", with(false, false, false, true)),
        Some(Key::Outdent)
    );
    assert_eq!(
        key("down", with(false, false, false, true)),
        Some(Key::Down { extend: true })
    );
    for typed in ["a", "space", "1", "-"] {
        assert_eq!(key(typed, plain), None, "{typed}");
    }
    // A shortcut the editor has no use for reaches the window.
    assert_eq!(key("o", with(true, true, false, false)), None);
}

#[test]
fn writing_replaces_the_file_and_keeps_its_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.sh");
    std::fs::write(&path, "old").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o751)).unwrap();
    }
    write(&path, b"new contents").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new contents");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o751);
    }
    // Nothing is left beside it.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    // A folder that cannot be written to fails without touching the file.
    assert!(write(&dir.path().join("missing/x.rs"), b"x").is_err());
}
