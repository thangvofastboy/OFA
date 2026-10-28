#![allow(clippy::unwrap_used)]
use super::*;
use crate::dap::adapters;
use std::{
    io::Write,
    time::{Duration, Instant},
};

fn framed(message: Value) -> Vec<u8> {
    let body = serde_json::to_vec(&message).unwrap();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend(body);
    out
}

fn response(seq: u64, body: Value) -> Vec<u8> {
    framed(json!({"type": "response", "request_seq": seq, "success": true, "body": body}))
}

fn event(name: &str, body: Value) -> Vec<u8> {
    framed(json!({"type": "event", "event": name, "body": body}))
}

#[test]
fn a_session_launches_stops_and_reads_the_top_frame() {
    let (client_reads, mut adapter_writes) = std::io::pipe().unwrap();
    let (_adapter_reads, client_writes) = std::io::pipe().unwrap();
    let launch = Launch {
        adapter: adapters::for_type("python").unwrap(),
        arguments: json!({"program": "/p/main.py"}),
        name: "main.py".into(),
    };
    let session =
        Session::start(Connection::over(client_reads, client_writes, None), launch).unwrap();
    let mut debugger = Debugger {
        session: Some(session),
        ..Debugger::default()
    };
    debugger.toggle(Path::new("/p/main.py"), 3);
    // initialize 1, setBreakpoints 2 (sent by the toggle), launch 3, then
    // setBreakpoints 4 and configurationDone 5 after `initialized`,
    // stackTrace 6, scopes 7, variables 8.
    let mut script = response(1, json!({}));
    script.extend(event("initialized", json!({})));
    script.extend(event(
        "output",
        json!({"category": "stdout", "output": "hello\nworld\n"}),
    ));
    script.extend(event(
        "stopped",
        json!({"reason": "breakpoint", "threadId": 7}),
    ));
    adapter_writes.write_all(&script).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut effects = Vec::new();
    let mut answered = false;
    while Instant::now() < deadline {
        effects.extend(debugger.poll());
        let phase = debugger
            .session
            .as_ref()
            .map(|session| session.phase.clone());
        if !answered && matches!(phase, Some(Phase::Stopped { .. })) {
            let mut more = response(
                6,
                json!({"stackFrames": [{"id": 11, "name": "main", "line": 3, "source": {"path": "/p/main.py"}}]}),
            );
            more.extend(response(
                7,
                json!({"scopes": [{"name": "Locals", "variablesReference": 21}]}),
            ));
            more.extend(response(
                8,
                json!({"variables": [{"name": "x", "value": "42"}]}),
            ));
            adapter_writes.write_all(&more).unwrap();
            answered = true;
        }
        let read = debugger
            .session
            .as_ref()
            .is_some_and(|session| !session.variables.is_empty());
        if read {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let session = debugger.session.as_ref().unwrap();
    assert_eq!(
        session.phase,
        Phase::Stopped {
            thread: 7,
            reason: "breakpoint".into()
        }
    );
    assert_eq!(session.frames[0].line, 3);
    assert_eq!(
        session.variables,
        [Variable {
            name: "x".into(),
            value: "42".into()
        }]
    );
    assert!(effects.contains(&Effect::Show {
        path: PathBuf::from("/p/main.py"),
        line: 3
    }));
    assert_eq!(debugger.output, ["hello", "world"]);

    adapter_writes
        .write_all(&event("terminated", json!({})))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while debugger.session.is_some() && Instant::now() < deadline {
        debugger.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(debugger.session.is_none(), "a terminated session ends");
    assert_eq!(debugger.lines_of(Path::new("/p/main.py")), [3].into());
}
