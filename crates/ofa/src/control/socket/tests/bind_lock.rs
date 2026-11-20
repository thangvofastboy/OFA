use super::*;

fn lock_path(socket: &Path) -> PathBuf {
    socket.with_file_name("control.sock.lock")
}

/// A socket file nobody listens on, as a crashed app leaves behind.
fn stale_socket(path: &Path) {
    drop(UnixListener::bind(path).unwrap());
    // A process a parallel test forks meanwhile holds a copy of the
    // listener until it execs; wait until nothing answers on it.
    let deadline = Instant::now() + Duration::from_secs(5);
    while UnixStream::connect(path).is_ok() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn another_instance_replacing_the_socket_blocks_this_bind_and_leaves_it_alone() {
    let dir = socket_dir();
    let path = dir.path().join("control.sock");
    stale_socket(&path);
    let held = std::fs::File::create(lock_path(&path)).unwrap();
    held.lock().unwrap();
    assert!(matches!(
        Server::bind(&path),
        Err(crate::Error::ControlSocketBinding { .. })
    ));
    assert!(
        path.exists(),
        "the stale socket was not touched under another's lock"
    );
    held.unlock().unwrap();
    Server::bind(&path).unwrap();
}

#[test]
fn bind_releases_its_lock_and_keeps_the_lock_file() {
    let dir = socket_dir();
    let path = dir.path().join("control.sock");
    let server = Server::bind(&path).unwrap();
    let file = std::fs::File::open(lock_path(&path)).unwrap();
    assert!(
        file.try_lock().is_ok(),
        "the lock is held only while binding"
    );
    assert_eq!(
        std::fs::metadata(lock_path(&path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    drop(server);
}
