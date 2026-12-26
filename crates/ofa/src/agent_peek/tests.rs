#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;

mod api;
mod cache;
mod clip;
mod due;
#[cfg(unix)]
mod read;

/// A fake daemon's API socket that answers one request.
#[cfg(unix)]
struct Daemon {
    dir: tempfile::TempDir,
    served: std::thread::JoinHandle<serde_json::Value>,
}

#[cfg(unix)]
impl Daemon {
    /// `answer` writes the reply; the client may hang up first, so it ignores
    /// write errors.
    fn new(answer: impl FnOnce(&mut std::os::unix::net::UnixStream) + Send + 'static) -> Self {
        use std::io::BufRead;
        let dir = tempfile::tempdir().unwrap();
        let listener = std::os::unix::net::UnixListener::bind(dir.path().join("h.sock")).unwrap();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut line)
                .unwrap();
            answer(&mut stream);
            serde_json::from_str(&line).unwrap()
        });
        Self { dir, served }
    }

    fn replying(reply: &'static str) -> Self {
        Self::new(move |stream| {
            use std::io::Write;
            let _ = stream.write_all(reply.as_bytes());
        })
    }

    fn socket(&self) -> std::path::PathBuf {
        self.dir.path().join("h.sock")
    }

    /// The request it was sent.
    fn asked(self) -> serde_json::Value {
        self.served.join().unwrap()
    }
}

#[cfg(unix)]
fn within(millis: u64) -> std::time::Instant {
    std::time::Instant::now() + std::time::Duration::from_millis(millis)
}
