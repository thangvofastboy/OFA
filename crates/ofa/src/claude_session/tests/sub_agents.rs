//! Sub-agents: which of their transcripts are read (the newest, among every
//! entry of their folder, whatever order it lists them in), and named
//! teammates, which end when they go idle and run again when messaged.
//! Every transcript here is made up.
use super::*;
use crate::claude_session::activity::{
    Activity, MAX_SUB_AGENT_ENTRIES, MAX_SUB_AGENT_FILES, State, parse, sub_agent_files,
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

fn at(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text)
        .unwrap()
        .timestamp()
}

/// A background teammate's `Agent` call and its `teammate_spawned` result.
fn spawn(id: &str, name: &str, time: &str) -> [Value; 2] {
    [
        json!({ "type": "assistant", "timestamp": time, "message": { "content": [
            { "type": "tool_use", "id": id, "name": "Agent", "input": {
                "description": format!("work of {name}"), "name": name,
                "run_in_background": true } }] } }),
        json!({ "type": "user", "timestamp": time,
            "message": { "content": [
                { "type": "tool_result", "tool_use_id": id, "content": "spawned" }] },
            "toolUseResult": { "status": "teammate_spawned", "name": name,
                "agentId": format!("{name}@session-1"),
                "teammate_id": format!("{name}@session-1") } }),
    ]
}

/// The message a teammate sends when its turn ends, as Claude Code writes it.
fn idle_text(tag_id: &str, body: &str) -> String {
    format!(
        "Another Claude session sent a message:\n<teammate-message teammate_id=\"{tag_id}\" color=\"blue\">\n{body}\n</teammate-message>"
    )
}

fn idle_body(from: &str, kind: &str, time: &str) -> String {
    json!({ "type": kind, "from": from, "timestamp": time,
        "idleReason": "available", "result": "Đã xong <teammate-message teammate_id=\"x\">" })
    .to_string()
}

fn idle(name: &str, time: &str, line_time: &str) -> Value {
    user_line(
        &idle_text(name, &idle_body(name, "idle_notification", time)),
        line_time,
    )
}

fn user_line(text: &str, time: &str) -> Value {
    json!({ "type": "user", "timestamp": time, "message": { "role": "user", "content": text } })
}

fn send(id: &str, to: &str, time: &str) -> Value {
    json!({ "type": "assistant", "timestamp": time, "message": { "content": [
        { "type": "tool_use", "id": id, "name": "SendMessage",
            "input": { "to": to, "message": "next step" } }] } })
}

fn transcript(parts: &[&[Value]]) -> Vec<u8> {
    lines(&parts.concat())
}

fn states(activity: &Activity) -> Vec<(&str, State, Option<i64>)> {
    activity
        .sub_agents
        .iter()
        .map(|job| (job.label.as_str(), job.state, job.ended))
        .collect()
}

const T0: &str = "2026-12-22T14:00:00Z";
const T1: &str = "2026-12-22T14:00:46.483Z";
const T2: &str = "2026-12-22T14:01:00Z";
const T3: &str = "2026-12-22T14:02:00Z";
const T4: &str = "2026-12-22T14:03:00Z";

#[test]
fn a_teammate_going_idle_is_done_at_the_idle_time() {
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[idle("f1-tabs", T1, T2)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Done, Some(at(T1)))]
    );
    assert_eq!(activity.sub_agents[0].started, Some(at(T0)));
}

#[test]
fn an_idle_without_a_time_ends_at_its_line() {
    let body = json!({ "type": "idle_notification", "from": "f1-tabs" }).to_string();
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[user_line(&idle_text("f1-tabs", &body), T2)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Done, Some(at(T2)))]
    );
}

#[test]
fn a_message_to_an_idle_teammate_runs_it_again() {
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[idle("f1-tabs", T1, T1), send("s1", "f1-tabs", T2)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Running, None)]
    );
    assert_eq!(activity.sub_agents[0].started, Some(at(T0)));
    // Its next turn ends it again.
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[
            idle("f1-tabs", T1, T1),
            send("s1", "f1-tabs", T2),
            idle("f1-tabs", T3, T3),
        ],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Done, Some(at(T3)))]
    );
}

#[test]
fn a_stale_copy_of_an_idle_does_not_end_a_woken_teammate() {
    // Claude Code queues the message first, then writes it as the user's.
    let queued = json!({ "type": "queue-operation", "timestamp": T1,
        "content": idle_text("f1-tabs", &idle_body("f1-tabs", "idle_notification", T1)) });
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[queued, send("s1", "f1-tabs", T2), idle("f1-tabs", T1, T3)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Running, None)]
    );
    // An idle at the very instant of the wake is not after it either.
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[
            idle("f1-tabs", T1, T1),
            send("s1", "f1-tabs", T2),
            idle("f1-tabs", T2, T4),
        ],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Running, None)]
    );
}

#[test]
fn an_idle_later_in_the_wakes_second_ends_the_turn() {
    let wake = "2026-12-22T14:01:00.200Z";
    let done = "2026-12-22T14:01:00.700Z";
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[
            idle("f1-tabs", T1, T1),
            send("s1", "f1-tabs", wake),
            idle("f1-tabs", done, done),
        ],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Done, Some(at(done)))]
    );
}

#[test]
fn a_teammate_that_shuts_down_is_done() {
    let request = json!({ "type": "assistant", "timestamp": T2, "message": { "content": [
        { "type": "tool_use", "id": "s1", "name": "SendMessage",
            "input": { "to": "f1-tabs", "message": { "type": "shutdown_request" } } }] } });
    let approved = idle_text("f1-tabs", &idle_body("f1-tabs", "shutdown_approved", T3));
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[request, user_line(&approved, T3)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Done, Some(at(T3)))]
    );
    // Asked while idle, it runs to answer, then shuts down.
    let request = send("s1", "f1-tabs", T2);
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[idle("f1-tabs", T1, T1), request, user_line(&approved, T3)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Done, Some(at(T3)))]
    );
    // A stale shutdown, from before the latest wake, does not end it.
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[send("s2", "f1-tabs", T4), user_line(&approved, T4)],
    ]));
    assert_eq!(
        states(&activity),
        [("work of f1-tabs", State::Running, None)]
    );
}

#[test]
fn other_messages_leave_the_teammate_running() {
    let running = [("work of f1-tabs", State::Running, None)];
    let cases = [
        // Another name, which no spawn indexed.
        idle_text("f2-impl", &idle_body("f2-impl", "idle_notification", T1)),
        // A tag that names one teammate carrying another's idle.
        idle_text("f1-tabs", &idle_body("f2-impl", "idle_notification", T1)),
        idle_text("f2-impl", &idle_body("f1-tabs", "idle_notification", T1)),
        // Another kind of message.
        idle_text("f1-tabs", &idle_body("f1-tabs", "shutdown_request", T1)),
        // Plain text, and JSON cut short.
        idle_text("f1-tabs", "Xong rồi, idle_notification"),
        idle_text("f1-tabs", r#"{"type":"idle_notification","from":"f1-tabs""#),
        // The attribute only in the body, or quoted wrongly in the tag.
        format!(
            "<teammate-message color=\"blue\">\n{}\n teammate_id=\"f1-tabs\">",
            idle_body("f1-tabs", "idle_notification", T1)
        ),
        format!(
            "<teammate-message teammate_id=f1-tabs>\n{}",
            idle_body("f1-tabs", "idle_notification", T1)
        ),
    ];
    for text in &cases {
        let activity = parse(&transcript(&[
            &spawn("t1", "f1-tabs", T0),
            &[user_line(text, T2)],
        ]));
        assert_eq!(states(&activity), running, "{text}");
    }
    // A sub-agent's own line is not the lead's conversation.
    let mut side = idle("f1-tabs", T1, T2);
    side["isSidechain"] = json!(true);
    let activity = parse(&transcript(&[&spawn("t1", "f1-tabs", T0), &[side]]));
    assert_eq!(states(&activity), running);
}

#[test]
fn only_names_of_spawned_teammates_count() {
    // A shell and a background sub-agent, whose ids and task ids are
    // indexed for their notifications, are not teammates' names.
    let shell = json!({ "type": "assistant", "timestamp": T0, "message": { "content": [
        { "type": "tool_use", "id": "b1", "name": "Bash",
            "input": { "command": "sleep 9", "run_in_background": true } }] } });
    let shell_result = json!({ "type": "user", "timestamp": T0,
        "message": { "content": [{ "type": "tool_result", "tool_use_id": "b1", "content": "r" }] },
        "toolUseResult": { "backgroundTaskId": "bg1" } });
    let task = json!({ "type": "assistant", "timestamp": T0, "message": { "content": [
        { "type": "tool_use", "id": "a1", "name": "Agent",
            "input": { "description": "survey", "run_in_background": true } }] } });
    let task_result = json!({ "type": "user", "timestamp": T0,
        "message": { "content": [{ "type": "tool_result", "tool_use_id": "a1", "content": "r" }] },
        "toolUseResult": { "status": "async_launched", "agentId": "ag1" } });
    // A foreground sub-agent, done when its result came.
    let done = json!({ "type": "assistant", "timestamp": T0, "message": { "content": [
        { "type": "tool_use", "id": "f1", "name": "Agent", "input": { "description": "lookup" } }] } });
    let done_result = json!({ "type": "user", "timestamp": T0,
        "message": { "content": [{ "type": "tool_result", "tool_use_id": "f1", "content": "r" }] },
        "toolUseResult": { "status": "completed", "agentId": "agf" } });
    let mut parts = vec![shell, shell_result, task, task_result, done, done_result];
    for id in ["b1", "bg1", "a1", "ag1"] {
        parts.push(idle(id, T1, T1));
    }
    for id in ["f1", "agf"] {
        parts.push(send(&format!("s-{id}"), id, T2));
    }
    let activity = parse(&lines(&parts));
    assert_eq!(
        states(&activity),
        [
            ("survey", State::Running, None),
            ("lookup", State::Done, Some(at(T0))),
        ]
    );
    assert_eq!(activity.shells[0].state, State::Running);
}

#[test]
fn a_name_spawned_again_ends_the_older_and_points_at_the_newer() {
    let mut second = spawn("t2", "f1-tabs", T2);
    second[0]["message"]["content"][0]["input"]["description"] = json!("second turn");
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &second,
        &[idle("f1-tabs", T3, T3)],
    ]));
    // The earlier one hears nothing more, so it ends at the new spawn.
    assert_eq!(
        states(&activity),
        [
            ("second turn", State::Done, Some(at(T3))),
            ("work of f1-tabs", State::Done, Some(at(T2))),
        ]
    );
}

#[test]
fn an_overlong_or_quoted_name_is_refused() {
    let long = "n".repeat(129);
    let activity = parse(&transcript(&[
        &spawn("t1", &long, T0),
        &[idle(&long, T1, T2)],
    ]));
    assert_eq!(activity.sub_agents[0].state, State::Running);
    // Multi-byte text around the tag and at the limit does not panic.
    let wide = "é".repeat(128);
    let text = format!(
        "Tin nhắn ✓ {}",
        idle_text(&wide, &idle_body(&wide, "idle_notification", T1))
    );
    let activity = parse(&transcript(&[
        &spawn("t1", &wide, T0),
        &[user_line(&text, T2)],
    ]));
    assert_eq!(activity.sub_agents[0].state, State::Done);
}

#[test]
fn the_activity_json_keeps_its_shape() {
    let activity = parse(&transcript(&[
        &spawn("t1", "f1-tabs", T0),
        &[idle("f1-tabs", T1, T2)],
    ]));
    let value = serde_json::to_value(&activity).unwrap();
    assert_eq!(
        value["sub_agents"],
        json!([{ "ended": at(T1), "label": "work of f1-tabs", "started": at(T0), "state": "done" }])
    );
    let back: Activity = serde_json::from_value(value).unwrap();
    assert_eq!(back, activity);
}
