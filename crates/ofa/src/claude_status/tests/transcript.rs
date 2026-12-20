//! Finding the newest transcript without walking every project each poll,
//! and reading its tail when the cut splits a character.
use super::*;
use std::time::Duration;

const REPLY: &str =
    r#"{"type":"assistant","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":7}}}"#;

fn transcript(projects: &Path, project: &str, age: u64) -> PathBuf {
    let dir = projects.join(project);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("session.jsonl");
    fs::write(&path, format!("{REPLY}\n")).unwrap();
    let modified = SystemTime::now() - Duration::from_secs(age);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    path
}

#[test]
fn the_newest_transcript_is_kept_until_the_rescan_or_until_it_vanishes() {
    let home = tempfile::tempdir().unwrap();
    let projects = home.path().join("projects");
    let old = transcript(&projects, "a", 100);
    let mut cache = None;
    let now = Instant::now();
    assert_eq!(newest_cached(&mut cache, &projects, now), Some(old.clone()));

    // A newer one is not walked for until the rescan is due.
    let new = transcript(&projects, "b", 0);
    assert_eq!(newest_cached(&mut cache, &projects, now), Some(old.clone()));
    assert_eq!(
        newest_cached(&mut cache, &projects, now + RESCAN),
        Some(new.clone())
    );

    // A cached one that vanished is looked for again at once.
    let later = now + RESCAN;
    fs::remove_file(&new).unwrap();
    assert_eq!(newest_cached(&mut cache, &projects, later), Some(old));

    // Another projects folder never reuses this one's answer.
    let other = tempfile::tempdir().unwrap();
    assert_eq!(newest_cached(&mut cache, other.path(), later), None);
}

#[test]
fn a_tail_cut_inside_a_character_still_gives_the_last_reply() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    // Filler of three-byte characters, sized so the tail starts mid-character.
    let line = format!("{{\"type\":\"user\",\"text\":\"{}\"}}\n", "ệ".repeat(1000));
    let mut text = String::new();
    while text.len() < TAIL as usize + 10 {
        text.push_str(&line);
    }
    text.push_str(REPLY);
    text.push('\n');
    // Each blank line moves the start of the tail one byte on.
    while text.is_char_boundary(text.len() - TAIL as usize) {
        text.push('\n');
    }
    fs::write(&path, &text).unwrap();
    let found = last_reply(&path).unwrap();
    assert_eq!(found.model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(found.context, Some(7));
}

#[test]
fn a_short_transcript_keeps_its_first_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    fs::write(&path, REPLY).unwrap();
    assert_eq!(last_reply(&path).unwrap().context, Some(7));
}
