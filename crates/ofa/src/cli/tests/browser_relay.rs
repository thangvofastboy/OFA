//! Parsing and relay classification for `browser` commands, including inline
//! bounded base64 screenshots (no path on disk).
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::{Class, Reason, classify},
};

fn class(words: &[&str]) -> Class {
    match LaunchOptions::parse(words.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => classify(&invocation.command),
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn browser_commands_classify_with_inline_screenshot_as_read() {
    for words in [
        &["browser", "list"][..],
        &["browser", "text", "3"][..],
        &["browser", "screenshot", "3"][..],
    ] {
        assert_eq!(class(words), Class::Read, "{words:?}");
    }

    for words in [
        &["browser", "navigate", "3", "https://example.com"][..],
        &["browser", "back", "3"][..],
        &["browser", "forward", "3"][..],
        &["browser", "close", "3"][..],
        &["browser", "reload"][..],
    ] {
        assert_eq!(class(words), Class::Act, "{words:?}");
    }

    assert_eq!(
        class(&["browser", "screenshot", "3", "/tmp/page.png"]),
        Class::Refused(Reason::WritesPath)
    );
    assert_eq!(
        class(&["browser", "feedback"]),
        Class::Refused(Reason::CallerPane)
    );
}
