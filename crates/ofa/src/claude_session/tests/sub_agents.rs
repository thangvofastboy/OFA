//! Which sub-agent transcripts are read: the newest, among every entry of
//! their folder, whatever order it lists them in.
use super::*;
use crate::claude_session::activity::{
    MAX_SUB_AGENT_ENTRIES, MAX_SUB_AGENT_FILES, sub_agent_files,
};
use std::time::{Duration, SystemTime};

#[test]
fn the_newest_sub_agents_are_found_among_many() {
    let dir = tempfile::tempdir().unwrap();
    let transcript = dir.path().join("session.jsonl");
    fs::write(&transcript, "").unwrap();
    let folder = dir.path().join("session").join("subagents");
    fs::create_dir_all(&folder).unwrap();
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let count = 300.min(MAX_SUB_AGENT_ENTRIES);
    // Names that do not sort by age, so no listing order happens to help.
    for n in 0..count {
        let path = folder.join(format!("agent-{:03}.jsonl", (n * 7919) % 1000));
        let file = fs::File::create(&path).unwrap();
        file.set_modified(base + Duration::from_secs(n as u64))
            .unwrap();
    }
    fs::write(folder.join("notes.jsonl"), "").unwrap();
    let found: Vec<String> = sub_agent_files(&transcript)
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let newest: Vec<String> = (count - MAX_SUB_AGENT_FILES..count)
        .rev()
        .map(|n| format!("agent-{:03}.jsonl", (n * 7919) % 1000))
        .collect();
    assert_eq!(found, newest);
}
