use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::Response,
    stream::{self, MAX_STREAMS, Slot, Terminal, Timing},
    terminal::{Colors, Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

/// Answers from fixed data; the queue can be made to fail.
#[derive(Default)]
struct Feed {
    queue_down: bool,
}

impl Backend for Feed {
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({ "workspaces": [] }))
    }

    fn decide(&self, _: &[i64], _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn overview(&self) -> Result<Value, Failure> {
        Ok(json!({ "company": "Shop" }))
    }

    fn queue(&self) -> Result<Value, Failure> {
        if self.queue_down {
            return Err(Failure::Unavailable);
        }
        Ok(json!({ "items": [] }))
    }

    fn stop(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn screen(&self, known: Option<&str>, _pane_only: bool) -> Result<Option<Screen>, Failure> {
        if known == Some("r1") {
            return Ok(None);
        }
        Ok(Some(Screen {
            ansi: "hi".into(),
            colors: Colors::default(),
            cols: 2,
            revision: "r1".into(),
            rows: 1,
            scroll_max: 0,
            scroll_offset: 0,
        }))
    }

    fn type_in(&self, _: Input, _pane: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn focus(&self, _: OwnedNavigationTarget) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn run(&self, _: Command) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn scroll(&self, _: i16) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn refresh_usage(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn ports(&self) -> Result<Value, Failure> {
        Ok(json!({ "ports": [] }))
    }

    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn send_image(&self, _: Image) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
}

/// Keeps what the feed writes and fails once it has ended `stop_after` events
/// (or pings), which is how a test ends a feed that would otherwise run on.
struct Sink {
    bytes: Vec<u8>,
    stop_after: usize,
}

impl Sink {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        if self.text().matches("\n\n").count() >= self.stop_after {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Runs a feed with no waiting between samples until the sink stops it.
fn feed(terminal: Terminal, stop_after: usize, backend: Feed) -> String {
    let api = Api::new(
        Settings::default(),
        Arc::new(Store::open(None)),
        Arc::new(backend),
    );
    let timing = Timing {
        tick: Duration::ZERO,
        slow_every: Duration::ZERO,
        beat_every: Duration::ZERO,
        lifetime: Duration::from_secs(60),
    };
    let mut sink = Sink {
        bytes: Vec::new(),
        stop_after,
    };
    let result = stream::run(&api, "Phone", terminal, timing, &mut sink, &mut || true);
    assert!(result.is_err(), "the sink ends the feed");
    sink.text()
}

#[test]
fn the_feed_sends_each_part_once_while_nothing_changes() {
    let text = feed(Terminal::Off, 6, Feed::default());
    assert_eq!(text.matches("event: overview\n").count(), 1);
    assert_eq!(text.matches("event: queue\n").count(), 1);
    assert_eq!(text.matches("event: agents\n").count(), 1);
    assert!(text.contains(": ping\n\n"));
    assert!(!text.contains("event: screen"));
}

#[test]
fn the_terminal_is_sent_once_per_revision() {
    let text = feed(Terminal::On { pane_only: false }, 5, Feed::default());
    assert_eq!(text.matches("event: screen\n").count(), 1);
    assert!(text.contains("\"revision\":\"r1\""));
}

#[test]
fn a_refused_terminal_says_why_once_and_sends_no_screen() {
    let refused = Response {
        body: br#"{"error":"terminal_disabled"}"#.to_vec(),
        headers: Vec::new(),
        status: 403,
    };
    let text = feed(Terminal::Refused(refused), 3, Feed::default());
    assert!(text.contains("event: terminal-error\ndata: {\"error\":\"terminal_disabled\"}\n\n"));
    assert!(!text.contains("event: screen"));
}

#[test]
fn a_part_the_app_cannot_answer_is_reported_once_until_it_recovers() {
    let text = feed(Terminal::Off, 6, Feed { queue_down: true });
    assert_eq!(text.matches("event: unavailable\n").count(), 1);
    assert_eq!(text.matches("event: overview\n").count(), 1);
}

#[test]
fn live_views_are_capped_and_a_closed_one_frees_its_place() {
    let open = Arc::new(AtomicUsize::new(0));
    let held: Vec<Slot> = (0..MAX_STREAMS)
        .map(|_| Slot::take(&open).unwrap())
        .collect();
    assert!(Slot::take(&open).is_none());
    drop(held);
    assert_eq!(open.load(Ordering::Acquire), 0);
    assert!(Slot::take(&open).is_some());
}

#[test]
fn a_feed_whose_phone_left_ends_without_waiting_for_a_write_to_fail() {
    let api = Api::new(
        Settings::default(),
        Arc::new(Store::open(None)),
        Arc::new(Feed::default()),
    );
    let timing = Timing {
        tick: Duration::ZERO,
        slow_every: Duration::ZERO,
        beat_every: Duration::from_secs(3600),
        lifetime: Duration::from_secs(3600),
    };
    let mut sink = Sink {
        bytes: Vec::new(),
        stop_after: usize::MAX,
    };
    let mut checks = 0;
    let ended = stream::run(&api, "Phone", Terminal::Off, timing, &mut sink, &mut || {
        checks += 1;
        checks < 3
    });
    assert!(ended.is_ok());
    assert_eq!(checks, 3);
}

#[test]
fn health_stream_emits_once_when_unchanged_and_omits_when_off() {
    use crate::remote::health::Health;
    use crate::system_load::Sample;

    let api = Api::new(
        Settings::default(),
        Arc::new(Store::open(None)),
        Arc::new(Feed::default()),
    )
    .with_health(Health::new(|| {
        Ok(Sample {
            cpu: Some(42.0),
            ..Sample::default()
        })
    }));
    let timing = Timing {
        tick: Duration::ZERO,
        slow_every: Duration::ZERO,
        beat_every: Duration::ZERO,
        lifetime: Duration::from_secs(60),
    };

    let mut without = Sink {
        bytes: Vec::new(),
        stop_after: 6,
    };
    let _ = stream::run_with(
        &api,
        "Phone",
        Terminal::Off,
        false,
        timing,
        &mut without,
        &mut || true,
    );
    assert!(!without.text().contains("event: health\n"));

    let mut with_health = Sink {
        bytes: Vec::new(),
        stop_after: 8,
    };
    let _ = stream::run_with(
        &api,
        "Phone",
        Terminal::Off,
        true,
        timing,
        &mut with_health,
        &mut || true,
    );
    let text = with_health.text();
    assert_eq!(text.matches("event: health\n").count(), 1);
    assert!(text.contains("\"cpu\":42.0"));
}

#[test]
fn loop_wait_calms_idle_feeds_without_slowing_terminal_or_scrolling() {
    let now = std::time::Instant::now();
    let timing = Timing::LIVE;
    assert_eq!(
        stream::loop_wait(&Terminal::On { pane_only: false }, timing, None, now),
        timing.tick
    );
    assert_eq!(
        stream::loop_wait(
            &Terminal::On { pane_only: false },
            timing,
            Some(now - Duration::from_millis(100)),
            now
        ),
        Duration::from_millis(16)
    );
    assert_eq!(
        stream::loop_wait(&Terminal::Off, timing, None, now),
        Duration::from_millis(500)
    );
    let refused = Response {
        body: br#"{"error":"terminal_disabled"}"#.to_vec(),
        headers: Vec::new(),
        status: 403,
    };
    assert_eq!(
        stream::loop_wait(&Terminal::Refused(refused), timing, None, now),
        Duration::from_millis(500)
    );
    let zero_timing = Timing {
        tick: Duration::ZERO,
        slow_every: Duration::ZERO,
        beat_every: Duration::ZERO,
        lifetime: Duration::from_secs(60),
    };
    assert_eq!(
        stream::loop_wait(&Terminal::Off, zero_timing, None, now),
        Duration::ZERO
    );
}
