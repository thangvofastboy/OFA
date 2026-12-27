//! The phone's live feed, as server-sent events: one long reply that tells the
//! phone of a change as it happens, instead of the phone asking every few
//! seconds. Each part is sent only when it differs from what the phone already
//! holds, a comment line keeps the connection honest so a vanished phone is
//! noticed, and the feed ends after a while so the phone reconnects.
use super::api::{Api, Failure, screen_body};
use super::http::Response;
use serde_json::Value;
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Between terminal samples for a moment after the phone scrolls, types or
/// taps, so history moves smoothly and an echo shows without the idle tick.
const SCROLL_TICK: Duration = Duration::from_millis(16);
const SCROLL_FOR: Duration = Duration::from_millis(2000);

/// Unchanged terminal samples in a row after which the feed samples only
/// every `CALM_FACTOR`-th tick: a still screen costs the UI thread a job each
/// sample, while new output after a quiet spell may wait a little longer.
/// The phone's own input is still noticed on the next tick.
const CALM_AFTER: u32 = 5;
const CALM_FACTOR: u32 = 4;

/// Feeds open at once; each holds a connection thread.
pub(super) const MAX_STREAMS: usize = 12;

const HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n\
Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n";

/// How often the feed samples, and how long it lasts. Tests shorten them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Timing {
    /// Between samples of the terminal, so a change reaches the phone within
    /// it; once the screen has been still, a few ticks pass between samples
    /// until it changes or the phone acts ([`Calm`]).
    pub(super) tick: Duration,
    /// Between samples of the overview, queue and agents, which change slower.
    pub(super) slow_every: Duration,
    /// Between comment lines that keep the connection alive.
    pub(super) beat_every: Duration,
    /// The longest one feed lasts before the phone reconnects.
    pub(super) lifetime: Duration,
}

impl Timing {
    pub(super) const LIVE: Self = Self {
        tick: Duration::from_millis(80),
        slow_every: Duration::from_secs(1),
        beat_every: Duration::from_secs(10),
        lifetime: Duration::from_secs(600),
    };
}

/// Whether the terminal may be shown on this feed: off unless asked, refused
/// with the reason when the settings or the secret say no.
pub(super) enum Terminal {
    Off,
    On { pane_only: bool },
    Refused(Response),
}

/// One of the feeds, or connections, in use; dropping it frees its place.
pub(super) struct Slot(Arc<AtomicUsize>);

impl Slot {
    pub(super) fn take(open: &Arc<AtomicUsize>) -> Option<Self> {
        Self::within(open, MAX_STREAMS)
    }

    /// A place among at most `max` counted by `open`, freed when dropped, so a
    /// panicking holder cannot leak it.
    pub(super) fn within(open: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        if open.fetch_add(1, Ordering::AcqRel) >= max {
            open.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self(open.clone()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What the phone was last sent for one part, and whether the app was down for it.
#[derive(Default)]
struct Part {
    last: Option<String>,
    down: bool,
}

/// Writes the feed to `out` until it ends, `out` fails, or the lifetime passes.
#[cfg(test)]
pub(super) fn run(
    api: &Api,
    device: &str,
    terminal: Terminal,
    timing: Timing,
    out: &mut dyn Write,
    present: &mut dyn FnMut() -> bool,
) -> io::Result<()> {
    run_with(api, device, terminal, false, timing, out, present)
}

/// Writes the feed to `out`, optionally including `event: health` updates.
pub(super) fn run_with(
    api: &Api,
    device: &str,
    terminal: Terminal,
    include_health: bool,
    timing: Timing,
    out: &mut dyn Write,
    present: &mut dyn FnMut() -> bool,
) -> io::Result<()> {
    out.write_all(HEAD.as_bytes())?;
    if let Terminal::Refused(refused) = &terminal {
        // The body is compact JSON, so it fits on one `data:` line.
        send(
            out,
            "terminal-error",
            &String::from_utf8_lossy(&refused.body),
        )?;
    }
    let started = Instant::now();
    let mut beat = Instant::now();
    let mut slow_at: Option<Instant> = None;
    let (mut overview, mut queue, mut agents, mut screen, mut notices) = (
        Part::default(),
        Part::default(),
        Part::default(),
        Part::default(),
        Part::default(),
    );
    let mut last_health: Option<String> = None;
    let mut last_notice_seq: Option<u64> = None;
    let mut revision: Option<String> = None;
    let mut calm = Calm::default();
    loop {
        // A phone that left (a tab switch reopens the feed) frees its place
        // now, not at the next heartbeat, so quick switching never finds the
        // feeds all taken.
        if started.elapsed() >= timing.lifetime || !present() {
            return Ok(());
        }
        if slow_at.is_none_or(|at| at.elapsed() >= timing.slow_every) {
            slow_at = Some(Instant::now());
            let backend = api.backend();
            publish(out, "overview", api.overview_for(device), &mut overview)?;
            publish(out, "queue", backend.queue(), &mut queue)?;
            publish(out, "agents", backend.agents(), &mut agents)?;
            super::tasks::scan(api.allows_terminal());
            let current_notice_seq = super::notices::seq();
            if last_notice_seq != Some(current_notice_seq) {
                publish(
                    out,
                    "notifications",
                    Ok(super::notices::snapshot()),
                    &mut notices,
                )?;
                last_notice_seq = Some(current_notice_seq);
            }
            if include_health && let Some(reading) = api.health_read(Instant::now()) {
                let text = reading.to_string();
                if last_health.as_deref() != Some(text.as_str()) {
                    send(out, "health", &text)?;
                    last_health = Some(text);
                }
            }
        }
        let input = api.last_input();
        if let Terminal::On { pane_only } = &terminal
            && calm.due(input)
        {
            match api.backend().screen(revision.as_deref(), *pane_only) {
                Ok(Some(next)) => {
                    screen.down = false;
                    calm.changed();
                    revision = Some(next.revision.clone());
                    send(out, "screen", &screen_body(&next).to_string())?;
                }
                Ok(None) => {
                    screen.down = false;
                    calm.unchanged();
                }
                Err(_) => {
                    calm.changed();
                    revision = None;
                    unavailable(out, &mut screen)?;
                }
            }
        }
        if beat.elapsed() >= timing.beat_every {
            out.write_all(b": ping\n\n")?;
            out.flush()?;
            beat = Instant::now();
        }
        thread::sleep(loop_wait(
            &terminal,
            timing,
            api.last_input(),
            Instant::now(),
        ));
    }
}

/// How long the feed waits before its next iteration: calms idle wakeups
/// when no live terminal surface is attached while staying responsive to
/// scrolling and disconnect checks.
pub(super) fn loop_wait(
    terminal: &Terminal,
    timing: Timing,
    scrolled: Option<Instant>,
    now: Instant,
) -> Duration {
    match terminal {
        Terminal::On { .. } => pause(timing.tick, scrolled, now),
        Terminal::Off | Terminal::Refused(_) => timing.slow_every.min(Duration::from_millis(500)),
    }
}

/// How long the terminal has looked the same, so a still screen is sampled
/// less often until it changes or the phone acts.
#[derive(Debug, Default)]
pub(super) struct Calm {
    unchanged: u32,
    /// Ticks passed without a sample since the last one, while calm.
    skipped: u32,
    input: Option<Instant>,
}

impl Calm {
    pub(super) fn changed(&mut self) {
        self.unchanged = 0;
        self.skipped = 0;
    }

    pub(super) fn unchanged(&mut self) {
        self.unchanged = self.unchanged.saturating_add(1);
    }

    /// Whether this tick samples the screen: every tick until it has stayed
    /// the same for a while, then every `CALM_FACTOR`-th, and every tick
    /// again from the first one after the phone types, taps or scrolls.
    pub(super) fn due(&mut self, input: Option<Instant>) -> bool {
        if input != self.input {
            self.input = input;
            self.changed();
        }
        if self.unchanged < CALM_AFTER {
            return true;
        }
        self.skipped += 1;
        if self.skipped < CALM_FACTOR {
            return false;
        }
        self.skipped = 0;
        true
    }
}

/// The wait before the next sample: shorter while the phone is scrolling.
pub(super) fn pause(tick: Duration, scrolled: Option<Instant>, now: Instant) -> Duration {
    match scrolled {
        Some(at) if now.saturating_duration_since(at) < SCROLL_FOR => tick.min(SCROLL_TICK),
        _ => tick,
    }
}

/// Sends `result` as `name` when it differs from the last one sent; otherwise
/// the app's silence is reported once, and its answer again on recovery.
fn publish(
    out: &mut dyn Write,
    name: &str,
    result: Result<Value, Failure>,
    part: &mut Part,
) -> io::Result<()> {
    match result {
        Ok(value) => {
            part.down = false;
            let text = value.to_string();
            if part.last.as_deref() != Some(text.as_str()) {
                send(out, name, &text)?;
                part.last = Some(text);
            }
            Ok(())
        }
        Err(_) => {
            part.last = None;
            unavailable(out, part)
        }
    }
}

fn unavailable(out: &mut dyn Write, part: &mut Part) -> io::Result<()> {
    if !part.down {
        send(out, "unavailable", "{}")?;
    }
    part.down = true;
    Ok(())
}

fn send(out: &mut dyn Write, name: &str, data: &str) -> io::Result<()> {
    write!(out, "event: {name}\ndata: {data}\n\n")?;
    out.flush()
}
