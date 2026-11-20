use super::*;

/// Sends `bytes` one at a time, `gap` apart, until the peer closes.
fn drip(mut stream: UnixStream, bytes: Vec<u8>, gap: Duration) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for byte in bytes {
            if stream.write_all(&[byte]).is_err() {
                return;
            }
            thread::sleep(gap);
        }
    })
}

#[test]
fn a_client_dripping_bytes_cannot_outlast_the_request_deadline() {
    let (server, client) = UnixStream::pair().unwrap();
    // Never a newline, and each gap is far below the per-read timeout.
    let dripper = drip(client, vec![b'x'; 500], Duration::from_millis(20));
    let started = Instant::now();
    let error = read_request(&server, Duration::from_millis(200)).unwrap_err();
    assert!(
        matches!(error, crate::Error::ControlRequestTimeout),
        "{error:?}"
    );
    assert!(
        started.elapsed() < IO_TIMEOUT,
        "the deadline, not the idle timeout, ended it"
    );
    drop(server);
    dripper.join().unwrap();
}

#[test]
fn a_request_arriving_in_pieces_within_the_deadline_is_read() {
    let (server, client) = UnixStream::pair().unwrap();
    let mut line = serde_json::to_vec(&open("https://a.test/")).unwrap();
    line.push(b'\n');
    let dripper = drip(client, line, Duration::from_millis(2));
    let request = read_request(&server, Duration::from_secs(5)).unwrap();
    assert_eq!(request, open("https://a.test/"));
    dripper.join().unwrap();
}

#[test]
fn a_silent_client_still_times_out_on_the_idle_read() {
    let (server, _client) = UnixStream::pair().unwrap();
    let started = Instant::now();
    let error = read_request(&server, Duration::from_millis(100)).unwrap_err();
    assert!(
        matches!(error, crate::Error::ControlRequestTimeout),
        "{error:?}"
    );
    assert!(started.elapsed() < IO_TIMEOUT);
}
