//! Sub-agents read from the session's `subagents/` folder: one job per
//! `agent-<id>.jsonl` and `.meta.json` pair, its state from the meta or a
//! teammate's own transcript, merged with what the session's transcript
//! says; and the stamp that tells when to read again. Every file here is
//! made up.
use super::*;
use crate::claude_session::{
    activity::{self, Activity, MAX_JOB_FILES, STALE, State, stamp, unchanged},
    locate::{self, Located},
};
use std::time::{Duration, Instant, SystemTime};

/// The time the tests read at, in Unix seconds.
const NOW: i64 = 1_798_000_000;
const RECENT: i64 = NOW - 60;
const OLD: i64 = NOW - 2 * 3_600;

fn time(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .unwrap()
        .to_rfc3339()
}

fn system(secs: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs as u64)
}

fn touch(path: &Path, secs: i64) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(system(secs))
        .unwrap();
}

/// A session with a `subagents/` folder.
struct Fixture {
    home: Home,
    path: PathBuf,
}

impl Fixture {
    fn new(main: &[Value]) -> Self {
        Self::with_bytes(&lines(main))
    }

    fn with_bytes(bytes: &[u8]) -> Self {
        let home = Home::new();
        let path = home.transcript(bytes);
        fs::create_dir_all(path.with_extension("").join("subagents")).unwrap();
        Self { home, path }
    }

    fn folder(&self) -> PathBuf {
        self.path.with_extension("").join("subagents")
    }

    /// Writes a pair, both files last changed at `mtime`.
    fn pair(&self, id: &str, meta: &Value, own: &[u8], mtime: i64) {
        let jsonl = self.folder().join(format!("agent-{id}.jsonl"));
        let meta_path = self.folder().join(format!("agent-{id}.meta.json"));
        fs::write(&jsonl, own).unwrap();
        fs::write(&meta_path, meta.to_string()).unwrap();
        touch(&jsonl, mtime);
        touch(&meta_path, mtime);
    }

    fn located(&self) -> Located {
        locate::find(&self.home.roots(), &Session::Path(self.path.clone())).unwrap()
    }

    fn read(&self) -> Activity {
        activity::read_at(&self.located(), false, NOW).unwrap()
    }
}

fn teammate(description: &str) -> Value {
    json!({ "agentType": "worker", "description": description, "name": description,
        "taskKind": "in_process_teammate", "teamName": "team", "spawnDepth": 0 })
}

fn agent(description: &str, tool_use_id: &str, finished: bool) -> Value {
    let mut meta = json!({ "agentType": "general-purpose", "description": description,
        "toolUseId": tool_use_id, "spawnDepth": 1 });
    if finished {
        meta["finished"] = json!(true);
    }
    meta
}

fn said(stop: &str, at: i64) -> Value {
    json!({ "type": "assistant", "timestamp": time(at),
        "message": { "stop_reason": stop, "content": [{ "type": "text", "text": "ok" }] } })
}

fn uses(name: &str, input: Value, at: i64) -> Value {
    json!({ "type": "assistant", "timestamp": time(at), "message": { "stop_reason": "tool_use",
        "content": [{ "type": "tool_use", "id": "u1", "name": name, "input": input }] } })
}

fn result(at: i64) -> Value {
    json!({ "type": "user", "timestamp": time(at), "message": { "content": [
        { "type": "tool_result", "tool_use_id": "u1", "content": "r" }] } })
}

fn text(body: &str, at: i64) -> Value {
    json!({ "type": "user", "timestamp": time(at), "message": { "content": body } })
}

fn attachment(at: i64) -> Value {
    json!({ "type": "attachment", "timestamp": time(at), "attachment": { "type": "todo" } })
}

fn shutdown(approve: bool, at: i64) -> Value {
    uses(
        "SendMessage",
        json!({ "to": "team-lead", "message": {
            "type": "shutdown_response", "request_id": "r1", "approve": approve } }),
        at,
    )
}

fn states(activity: &Activity) -> Vec<(&str, State, Option<i64>)> {
    activity
        .sub_agents
        .iter()
        .map(|job| (job.label.as_str(), job.state, job.ended))
        .collect()
}

/// The lead's background `Agent` call and its launch result naming
/// `agent_id`.
fn launch(tool_use_id: &str, agent_id: &str, label: &str, at: i64) -> [Value; 2] {
    [
        json!({ "type": "assistant", "timestamp": time(at), "message": { "content": [
            { "type": "tool_use", "id": tool_use_id, "name": "Agent", "input": {
                "description": label, "run_in_background": true } }] } }),
        json!({ "type": "user", "timestamp": time(at), "message": { "content": [
            { "type": "tool_result", "tool_use_id": tool_use_id, "content": "launched" }] },
            "toolUseResult": { "status": "async_launched", "agentId": agent_id } }),
    ]
}

#[test]
fn an_idle_teammate_is_done_at_its_idle_time() {
    let session = Fixture::new(&[]);
    let own = lines(&[uses("Bash", json!({}), OLD), said("end_turn", OLD + 5)]);
    session.pair("t1", &teammate("f1-tabs"), &own, RECENT);
    let read = session.read();
    assert_eq!(states(&read), [("f1-tabs", State::Done, Some(OLD + 5))]);
    let own = lines(&[said("stop_sequence", RECENT), attachment(RECENT + 1)]);
    session.pair("t1", &teammate("f1-tabs"), &own, RECENT);
    assert_eq!(
        states(&session.read()),
        [("f1-tabs", State::Done, Some(RECENT))]
    );
}

#[test]
fn an_approved_shutdown_ends_a_teammate_and_a_rejected_one_does_not() {
    let session = Fixture::new(&[]);
    session.pair(
        "t1",
        &teammate("gone"),
        &lines(&[shutdown(true, RECENT)]),
        RECENT,
    );
    session.pair(
        "t2",
        &teammate("stays"),
        &lines(&[shutdown(false, RECENT)]),
        RECENT - 1,
    );
    assert_eq!(
        states(&session.read()),
        [
            ("stays", State::Running, None),
            ("gone", State::Done, Some(RECENT)),
        ]
    );
}

#[test]
fn a_busy_teammate_runs_while_fresh_and_stops_when_stale() {
    let session = Fixture::new(&[]);
    type Last = fn(i64) -> Value;
    let cases: &[(&str, Last)] = &[
        ("tool", |at| uses("Bash", json!({ "command": "x" }), at)),
        ("text", |at| text("go on", at)),
        ("result", result),
    ];
    for (n, (label, last)) in cases.iter().enumerate() {
        let n = n as i64;
        session.pair(
            &format!("r{n}"),
            &teammate(&format!("fresh {label}")),
            &lines(&[said("end_turn", RECENT - 10), last(RECENT + n)]),
            RECENT + n,
        );
        // The meta's own time is old too: nothing says it still works.
        session.pair(
            &format!("s{n}"),
            &teammate(&format!("stale {label}")),
            &lines(&[last(OLD + n)]),
            OLD + n,
        );
    }
    let read = session.read();
    let running: Vec<_> = read
        .sub_agents
        .iter()
        .filter(|job| job.state == State::Running)
        .map(|job| job.label.as_str())
        .collect();
    assert_eq!(running.len(), 3, "{read:?}");
    assert!(running.iter().all(|label| label.starts_with("fresh")));
    for (n, (label, _)) in cases.iter().enumerate() {
        let job = read
            .sub_agents
            .iter()
            .find(|job| job.label == format!("stale {label}"))
            .unwrap();
        assert_eq!(
            (job.state, job.ended),
            (State::Stopped, Some(OLD + n as i64))
        );
    }
}

#[test]
fn a_fresh_file_time_does_not_keep_an_old_teammate_running() {
    let session = Fixture::new(&[]);
    session.pair("t1", &teammate("copied"), &lines(&[result(OLD)]), OLD);
    // A copy or sync touches the transcript; its lines stay old.
    touch(&session.folder().join("agent-t1.jsonl"), RECENT);
    assert_eq!(
        states(&session.read()),
        [("copied", State::Stopped, Some(OLD))]
    );
}

#[test]
fn other_sub_agents_follow_finished_then_their_files_age() {
    let session = Fixture::new(&[]);
    // Their own transcripts end on a tool result either way: never read.
    let own = lines(&[result(OLD)]);
    session.pair("a1", &agent("finished", "toolu_1", true), &own, OLD);
    session.pair("a2", &agent("fresh", "toolu_2", false), &own, RECENT);
    session.pair("a3", &agent("stale", "toolu_3", false), &own, OLD - 5);
    assert_eq!(
        states(&session.read()),
        [
            ("fresh", State::Running, None),
            ("finished", State::Done, Some(OLD)),
            ("stale", State::Stopped, Some(OLD - 5)),
        ]
    );
}

#[test]
fn a_failure_in_the_session_beats_finished() {
    let mut main = launch("toolu_1", "a1", "lead's label", RECENT).to_vec();
    main.push(text(
        "<task-notification><tool-use-id>toolu_1</tool-use-id><status>failed</status></task-notification>",
        RECENT + 30,
    ));
    let session = Fixture::new(&main);
    session.pair(
        "a1",
        &agent("meta's label", "toolu_1", true),
        &lines(&[result(RECENT)]),
        RECENT + 40,
    );
    assert_eq!(
        states(&session.read()),
        [("lead's label", State::Failed, Some(RECENT + 30))]
    );
}

#[test]
fn a_job_in_both_places_is_listed_once_with_the_sessions_label_and_start() {
    let mut main = launch("toolu_1", "by-id", "spawned by id", OLD).to_vec();
    // Only the call: its result, with the id, is not in the transcript yet.
    main.push(launch("toolu_2", "by-call", "spawned by call", OLD + 1)[0].clone());
    let session = Fixture::new(&main);
    let own = lines(&[result(RECENT)]);
    session.pair("by-id", &agent("meta 1", "toolu_1", false), &own, RECENT);
    session.pair("by-call", &agent("meta 2", "toolu_2", true), &own, RECENT);
    let read = session.read();
    assert_eq!(
        states(&read),
        [
            ("spawned by id", State::Running, None),
            ("spawned by call", State::Done, Some(RECENT)),
        ]
    );
    assert_eq!(read.sub_agents[0].started, Some(OLD));
    assert_eq!(read.sub_agents[1].started, Some(OLD + 1));
}

#[test]
fn a_teammates_own_file_overrides_the_sessions_idle_notice() {
    let main = [
        json!({ "type": "assistant", "timestamp": time(OLD), "message": { "content": [
            { "type": "tool_use", "id": "toolu_t", "name": "Agent", "input": {
                "description": "lead label", "name": "mate", "run_in_background": true } }] } }),
        json!({ "type": "user", "timestamp": time(OLD), "message": { "content": [
            { "type": "tool_result", "tool_use_id": "toolu_t", "content": "spawned" }] },
            "toolUseResult": { "status": "teammate_spawned", "name": "mate", "agentId": "mate-1" } }),
        text(
            &format!(
                "<teammate-message teammate_id=\"mate\">\n{}\n</teammate-message>",
                json!({ "type": "idle_notification", "from": "mate", "timestamp": time(OLD + 9) })
            ),
            OLD + 9,
        ),
    ];
    let session = Fixture::new(&main);
    // Woken by another teammate since: its own file says it works.
    session.pair(
        "mate-1",
        &teammate("meta label"),
        &lines(&[said("end_turn", OLD + 9), text("from a peer", RECENT)]),
        RECENT,
    );
    assert_eq!(
        states(&session.read()),
        [("lead label", State::Running, None)]
    );
}

#[test]
fn teammates_spawned_long_ago_are_listed_the_newest_first() {
    let mut main: Vec<Value> = Vec::new();
    for n in 0..20 {
        main.push(launch(&format!("toolu_{n}"), &format!("t{n}"), "x", OLD)[0].clone());
    }
    let mut bytes = lines(&main);
    // A long session: the spawns fall outside the tail read.
    let end = bytes.len() as u64 + activity::TAIL + 4096;
    let filler = lines(&[text(&"f".repeat(1000), OLD)]);
    while (bytes.len() as u64) < end {
        bytes.extend_from_slice(&filler);
    }
    let session = Fixture::with_bytes(&bytes);
    for n in 0..20 {
        session.pair(
            &format!("t{n}"),
            &teammate(&format!("mate {n:02}")),
            &lines(&[said("end_turn", RECENT - 100 + n)]),
            RECENT - 100 + n,
        );
    }
    let read = session.read();
    assert_eq!(read.sub_agents.len(), MAX_JOB_FILES);
    let labels: Vec<_> = read
        .sub_agents
        .iter()
        .map(|job| job.label.clone())
        .collect();
    let newest: Vec<_> = (20 - MAX_JOB_FILES as i64..20)
        .rev()
        .map(|n| format!("mate {n:02}"))
        .collect();
    assert_eq!(labels, newest);
}

#[test]
fn a_running_job_of_the_session_is_read_however_old_its_file() {
    let session = Fixture::new(&launch("toolu_old", "old", "old one", OLD));
    for n in 0..20 {
        session.pair(
            &format!("n{n}"),
            &agent(&format!("new {n}"), &format!("toolu_n{n}"), true),
            &lines(&[result(RECENT)]),
            RECENT - 100 + n,
        );
    }
    session.pair(
        "old",
        &agent("old meta", "toolu_old", true),
        &lines(&[result(OLD)]),
        OLD,
    );
    let read = session.read();
    assert_eq!(read.sub_agents.len(), MAX_JOB_FILES + 1);
    let old = read
        .sub_agents
        .iter()
        .find(|job| job.label == "old one")
        .unwrap();
    assert_eq!((old.state, old.ended), (State::Done, Some(OLD)));
}

#[test]
fn a_bad_or_missing_meta_means_no_job() {
    let session = Fixture::new(&[]);
    let own = lines(&[said("end_turn", RECENT)]);
    session.pair("ok", &teammate("good"), &own, RECENT);
    session.pair("bad", &json!("not an object"), &own, RECENT);
    session.pair(
        "big",
        &json!({ "description": "big", "padding": "p".repeat(20 * 1024) }),
        &own,
        RECENT,
    );
    fs::write(session.folder().join("agent-lone.jsonl"), &own).unwrap();
    fs::write(session.folder().join("agent-meta-only.meta.json"), "{}").unwrap();
    assert_eq!(
        states(&session.read()),
        [("good", State::Done, Some(RECENT))]
    );
}

#[test]
fn a_forked_skill_is_one_job_and_its_sidecars_none() {
    let session = Fixture::new(&[]);
    session.pair(
        "skill",
        &json!({ "agentType": "general-purpose", "name": "code-review",
            "description": "Review the diff", "finished": true }),
        &lines(&[result(RECENT)]),
        RECENT,
    );
    for sidecar in ["forked-skill.json", "forked-skill.marker.json"] {
        fs::write(
            session.folder().join(format!("agent-skill.{sidecar}")),
            "{}",
        )
        .unwrap();
    }
    assert_eq!(
        states(&session.read()),
        [("Review the diff", State::Done, Some(RECENT))]
    );
}

#[test]
fn labels_fall_back_to_the_name_then_the_type() {
    let session = Fixture::new(&[]);
    let own = lines(&[said("end_turn", RECENT)]);
    session.pair(
        "a",
        &json!({ "name": "named", "agentType": "t", "taskKind": "in_process_teammate" }),
        &own,
        RECENT,
    );
    session.pair(
        "b",
        &json!({ "agentType": "typed", "taskKind": "in_process_teammate" }),
        &lines(&[said("end_turn", RECENT - 1)]),
        RECENT - 1,
    );
    let read = session.read();
    let labels: Vec<_> = read
        .sub_agents
        .iter()
        .map(|job| job.label.as_str())
        .collect();
    assert_eq!(labels, ["named", "typed"]);
}

#[test]
fn a_teammates_last_line_is_found_further_back_when_needed() {
    let session = Fixture::new(&[]);
    let mut own = lines(&[said("end_turn", OLD)]);
    // 100 KiB of lines that are neither the assistant's nor the user's.
    let noise = lines(&[json!({ "type": "attachment", "padding": "n".repeat(1000) })]);
    while own.len() < 100 * 1024 {
        own.extend_from_slice(&noise);
    }
    session.pair("t1", &teammate("far"), &own, OLD);
    let mut lost = lines(&[said("end_turn", OLD)]);
    while lost.len() < 300 * 1024 {
        lost.extend_from_slice(&noise);
    }
    session.pair("t2", &teammate("lost"), &lost, OLD - 1);
    assert_eq!(
        states(&session.read()),
        [
            ("far", State::Done, Some(OLD)),
            // Nothing within reach says it is idle: busy, and old.
            ("lost", State::Stopped, Some(OLD - 1)),
        ]
    );
}

#[test]
fn a_teammate_with_no_conversation_runs_until_stale() {
    let session = Fixture::new(&[]);
    session.pair(
        "t1",
        &teammate("starting"),
        &lines(&[attachment(RECENT)]),
        RECENT,
    );
    assert_eq!(
        states(&session.read()),
        [("starting", State::Running, None)]
    );
    let later = activity::read_at(&session.located(), false, RECENT + STALE).unwrap();
    assert_eq!(states(&later), [("starting", State::Stopped, Some(RECENT))]);
}

#[test]
fn the_start_comes_from_the_files_first_time_when_the_session_has_none() {
    let session = Fixture::new(&[]);
    let own = lines(&[
        json!({ "type": "user", "timestamp": time(OLD), "message": {
            "content": "brief with \"timestamp\":\"2000-01-01T00:00:00Z\" inside" } }),
        uses("Bash", json!({}), RECENT),
    ]);
    session.pair("t1", &teammate("mate"), &own, RECENT);
    assert_eq!(session.read().sub_agents[0].started, Some(OLD));
}

#[test]
fn running_jobs_are_ordered_by_start_with_unknown_starts_last() {
    let session = Fixture::new(&[]);
    let first = lines(&[uses("Bash", json!({}), OLD)]);
    let second = lines(&[uses("Bash", json!({}), OLD + 10)]);
    session.pair("b", &agent("second", "toolu_b", false), &second, RECENT);
    session.pair("a", &agent("first", "toolu_a", false), &first, RECENT - 1);
    // No time in its lines: no start.
    session.pair(
        "c",
        &agent("unknown", "toolu_c", false),
        b"{}\n",
        RECENT - 2,
    );
    let read = session.read();
    let labels: Vec<_> = read
        .sub_agents
        .iter()
        .map(|job| job.label.as_str())
        .collect();
    assert_eq!(labels, ["first", "second", "unknown"]);
}

#[test]
fn running_jobs_without_a_start_keep_their_order() {
    let session = Fixture::new(&[]);
    for (n, label) in ["one", "two", "three"].iter().enumerate() {
        session.pair(
            label,
            &agent(label, &format!("toolu_{label}"), false),
            b"{}\n",
            RECENT - n as i64,
        );
    }
    let read = session.read();
    let labels: Vec<_> = read
        .sub_agents
        .iter()
        .map(|job| job.label.as_str())
        .collect();
    assert_eq!(labels, ["one", "two", "three"]);
}

#[cfg(unix)]
#[test]
fn links_and_special_files_are_skipped_without_blocking() {
    let session = Fixture::new(&[]);
    let own = lines(&[said("end_turn", RECENT)]);
    session.pair("ok", &teammate("good"), &own, RECENT);
    let elsewhere = session.home.path().join("elsewhere.jsonl");
    fs::write(&elsewhere, &own).unwrap();
    std::os::unix::fs::symlink(&elsewhere, session.folder().join("agent-link.jsonl")).unwrap();
    fs::write(
        session.folder().join("agent-link.meta.json"),
        teammate("link").to_string(),
    )
    .unwrap();
    fs::write(session.folder().join("agent-fifo.jsonl"), &own).unwrap();
    let fifo = session.folder().join("agent-fifo.meta.json");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    let located = session.located();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(activity::read_at(&located, false, NOW).map(|read| read.sub_agents));
    });
    let jobs = receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    let labels: Vec<_> = jobs.iter().map(|job| job.label.as_str()).collect();
    assert_eq!(labels, ["good"]);
}

#[test]
fn the_full_read_and_the_light_one_agree_on_sub_agents() {
    let session = Fixture::new(&launch("toolu_1", "a1", "lead", RECENT));
    session.pair(
        "a1",
        &agent("meta", "toolu_1", false),
        &lines(&[result(RECENT)]),
        RECENT,
    );
    let located = session.located();
    let full = activity::read(&located).unwrap().sub_agents;
    let light = activity::read_sub_agents(&located).unwrap();
    assert_eq!(full, light);
    assert_eq!(light.len(), 1);
}

#[test]
fn the_stamp_moves_on_each_change_and_only_then() {
    let session = Fixture::new(&[]);
    let own = lines(&[said("end_turn", RECENT)]);
    session.pair("t1", &teammate("mate"), &own, RECENT);
    let first = stamp(&session.path).unwrap();
    assert_eq!(stamp(&session.path), Some(first));
    let jsonl = session.folder().join("agent-t1.jsonl");
    let mut longer = own.clone();
    longer.extend_from_slice(&lines(&[text("more", RECENT)]));
    fs::write(&jsonl, &longer).unwrap();
    touch(&jsonl, RECENT);
    let appended = stamp(&session.path).unwrap();
    assert_ne!(appended, first);
    // `finished` written into the meta, its time kept.
    let meta = session.folder().join("agent-t1.meta.json");
    let mut rewritten = teammate("mate");
    rewritten["finished"] = json!(true);
    fs::write(&meta, rewritten.to_string()).unwrap();
    touch(&meta, RECENT);
    let marked = stamp(&session.path).unwrap();
    assert_ne!(marked, appended);
    session.pair("t2", &teammate("new"), &own, OLD);
    assert_ne!(stamp(&session.path).unwrap(), marked);
    fs::write(&session.path, lines(&[text("lead", RECENT)])).unwrap();
    assert_ne!(stamp(&session.path).unwrap(), marked);
}

#[test]
fn unchanged_needs_the_same_transcript_and_stamp_within_a_minute() {
    let session = Fixture::new(&[]);
    let held = stamp(&session.path).unwrap();
    let parsed = Instant::now();
    let other = session.path.with_file_name("other.jsonl");
    assert!(unchanged(
        Some((&session.path, held, parsed)),
        &session.path,
        held,
        parsed + Duration::from_secs(59),
    ));
    assert!(!unchanged(
        Some((&session.path, held, parsed)),
        &session.path,
        held,
        parsed + Duration::from_secs(60),
    ));
    assert!(!unchanged(
        Some((&other, held, parsed)),
        &session.path,
        held,
        parsed,
    ));
    assert!(!unchanged(None, &session.path, held, parsed));
    session.pair("t1", &teammate("mate"), b"{}\n", RECENT);
    let moved = stamp(&session.path).unwrap();
    assert!(!unchanged(
        Some((&session.path, held, parsed)),
        &session.path,
        moved,
        parsed,
    ));
}

#[test]
fn a_time_ahead_of_the_clock_runs_only_within_stale_of_it() {
    let session = Fixture::new(&[]);
    let ahead = lines(&[uses("Bash", json!({}), NOW + 60)]);
    session.pair("t1", &teammate("skewed a little"), &ahead, NOW + 60);
    let far = lines(&[uses("Bash", json!({}), NOW + 2 * 3_600)]);
    session.pair("t2", &teammate("skewed far"), &far, NOW + 2 * 3_600);
    assert_eq!(
        states(&session.read()),
        [
            ("skewed a little", State::Running, None),
            ("skewed far", State::Stopped, None),
        ]
    );
}

#[cfg(unix)]
#[test]
fn opening_a_fifo_fails_without_waiting_for_a_writer() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("agent-x.jsonl");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(locate::tail(&fifo, 1024).is_err());
    });
    assert!(receiver.recv_timeout(Duration::from_secs(5)).unwrap());
}
