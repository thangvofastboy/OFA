//! An idle worker sleeps until its next deadline or a wake, not on a fixed
//! short poll, and still sends commands, stops, and reads frames promptly.
use super::*;
use crate::limits::{LIVENESS_TIMEOUT, PING_AFTER, PING_TIMEOUT};
use std::sync::mpsc;

/// Far longer than any assertion below waits: only a wake can end it in time.
const LONG: Duration = Duration::from_secs(60);
/// The most a woken worker may take in these tests.
const PROMPT: Duration = Duration::from_secs(5);

#[test]
fn an_idle_wait_runs_to_the_earliest_deadline_within_the_cap() {
    let fresh = Session::new(true, false);
    let now = fresh.started;
    assert_eq!(
        fresh.idle_wait(now, LONG),
        TIMEOUT,
        "the handshake deadline"
    );
    assert_eq!(fresh.idle_wait(now, IDLE_WAIT), IDLE_WAIT);

    let mut session = ready_session();
    let now = Instant::now();
    assert_eq!(session.idle_wait(now, LONG), LONG, "nothing is due");

    session.pending = Some(Pending {
        id: "1".into(),
        bytes: Vec::new(),
        started: now - COMMAND_TIMEOUT + Duration::from_secs(2),
    });
    assert_eq!(session.idle_wait(now, LONG), Duration::from_secs(2));

    session.health = Some(Health::new(now));
    assert_eq!(session.idle_wait(now, LONG), Duration::from_secs(2));
    session.pending = None;
    assert_eq!(session.idle_wait(now, LONG), PING_AFTER, "the next ping");
    if let Some(health) = &mut session.health {
        health.ping = Some((now, now + Duration::from_secs(1)));
    }
    assert_eq!(session.idle_wait(now, LONG), Duration::from_secs(1));
    // A deadline already passed is looked at again at once.
    assert_eq!(session.idle_wait(now + PING_TIMEOUT, LONG), Duration::ZERO);
}

/// The worker's result, or `None` if it is still running after `PROMPT`.
fn ended(worker: thread::JoinHandle<Result<()>>) -> Option<Result<()>> {
    let (done, result) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(worker.join().unwrap());
    });
    result.recv_timeout(PROMPT).ok()
}

/// A connected client whose worker has gone idle with a long cap.
#[cfg(unix)]
fn idle_client() -> (Client, Stream, thread::JoinHandle<Result<()>>) {
    let (client, mut server, worker) = test_client_idle(true, false, LONG);
    handshake(&mut server);
    event(&client);
    event(&client);
    // Let the worker settle into its idle wait before anything wakes it.
    thread::sleep(Duration::from_millis(50));
    (client, server, worker)
}

#[cfg(unix)]
#[test]
fn a_queued_command_wakes_an_idle_worker() {
    let (client, mut server, worker) = idle_client();
    let start = Instant::now();
    client.handle.set_focus("boot-v1", false).unwrap();
    assert_eq!(
        receive(&mut server),
        ClientMessage::ClientShellFocus { focused: false }
    );
    assert!(start.elapsed() < PROMPT, "{:?}", start.elapsed());
    client.handle.disconnect();
    assert!(matches!(ended(worker), Some(Ok(()))));
}

#[cfg(unix)]
#[test]
fn disconnect_wakes_an_idle_worker() {
    let (client, _server, worker) = idle_client();
    client.handle.disconnect();
    assert!(matches!(ended(worker), Some(Ok(()))), "the worker slept on");
}

#[cfg(unix)]
#[test]
fn dropping_the_last_handle_wakes_an_idle_worker() {
    let (client, _server, worker) = idle_client();
    drop(client);
    // Stopped, not failed: nothing is flushed or reported.
    assert!(ended(worker).is_some(), "the worker slept on");
}

#[test]
fn a_partial_frame_survives_read_timeouts_and_completes() {
    let (client, mut server, worker) = test_client_idle(true, false, IDLE_WAIT);
    handshake(&mut server);
    event(&client);
    event(&client);
    let expected = ServerMessage::TerminalBell { count: 3 };
    let frame = encode_message(&expected, MAX_FRAME_SIZE).unwrap();
    let (head, tail) = frame.split_at(frame.len() / 2);
    server.write_all(head).unwrap();
    server.flush().unwrap();
    // Many read timeouts pass with half a frame buffered.
    thread::sleep(POLL * 20);
    assert!(
        client.events.try_recv().is_err(),
        "half a frame was decoded"
    );
    server.write_all(tail).unwrap();
    server.flush().unwrap();
    assert!(matches!(
        event(&client),
        ClientEvent::Message(message) if message == expected
    ));
    client.handle.disconnect();
    assert!(matches!(ended(worker), Some(Ok(()))));
}

#[cfg(unix)]
#[test]
fn an_idle_worker_wakes_for_its_health_deadline_not_the_cap() {
    let (client, mut server, worker) = test_client_idle(false, true, LONG);
    server
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    receive(&mut server);
    let mut welcome: Value = serde_json::from_str(WELCOME).unwrap();
    welcome["methods"] = json!(["client_shell.surface.set"]);
    welcome["capabilities"] = json!([
        "surface_interest",
        "presentation_effects_fence",
        "health_check"
    ]);
    for (kind, data) in [
        (ENDPOINT_WELCOME_KIND, welcome.to_string()),
        (ENDPOINT_SNAPSHOT_KIND, SNAPSHOT.into()),
    ] {
        send(
            &mut server,
            ServerMessage::EndpointControl {
                kind: kind.into(),
                data,
            },
        );
    }
    event(&client);
    event(&client);
    let asked = Instant::now();
    client.handle.check_liveness();
    assert!(matches!(
        receive(&mut server),
        ClientMessage::EndpointControl { kind, .. } if kind == "endpoint.health.ping.v1"
    ));
    // Nothing wakes the worker after the ping: only its own deadline can fail
    // the silent link, long before the cap would end its wait.
    assert!(matches!(ended(worker), Some(Err(Error::HealthTimeout))));
    let waited = asked.elapsed();
    assert!(waited >= LIVENESS_TIMEOUT && waited < PROMPT, "{waited:?}");
}
