use super::*;
use crate::claude_session::locate::ConfigDir;

fn target(pane: &str, focused: bool) -> Target {
    Target {
        boot_id: "boot".into(),
        cwd_shared: false,
        focused,
        home: PathBuf::from("/home/me"),
        pane_id: pane.into(),
        socket: PathBuf::from("/run/herdr.sock"),
    }
}

fn located(origin: ConfigOrigin, ambiguous: bool) -> Located {
    Located {
        ambiguous,
        config: ConfigDir {
            dir: PathBuf::from("/home/me/.claude"),
            origin,
        },
        transcript: PathBuf::from("/home/me/.claude/projects/p/s.jsonl"),
    }
}

#[test]
fn a_session_names_its_own_profile_or_the_default_pointer() {
    let current = || Some("main".to_owned());
    let own = located(ConfigOrigin::Profile("work".into()), false);
    assert_eq!(profile_of(&own, current).as_deref(), Some("work"));
    let default = located(ConfigOrigin::Default, false);
    assert_eq!(profile_of(&default, current).as_deref(), Some("main"));
    assert_eq!(profile_of(&default, || None), None, "no claude-swap");
    assert_eq!(
        profile_of(&located(ConfigOrigin::Dir, false), current),
        None
    );
}

#[test]
fn an_ambiguous_session_has_no_profile() {
    let ambiguous = located(ConfigOrigin::Profile("work".into()), true);
    assert_eq!(profile_of(&ambiguous, || Some("main".to_owned())), None);
}

fn ok(profile: Option<&str>) -> Result<Option<String>, Failure> {
    Ok(profile.map(str::to_owned))
}

#[test]
fn profiles_are_reused_until_stale_and_dropped_with_their_pane() {
    let mut cache = Cache::default();
    let now = Instant::now();
    let targets = [target("p1", true), target("p2", false)];
    let all = |_: &Target| true;
    let (generation, stale) = cache.stale(&targets, now, all);
    assert_eq!(stale.len(), 2, "nothing read yet");
    cache.store(
        generation,
        vec![
            (targets[0].clone(), ok(Some("work"))),
            (targets[1].clone(), ok(None)),
        ],
        now,
    );
    assert_eq!(cache.known(&targets), [Some("work".to_owned()), None]);
    let soon = now + Duration::from_secs(1);
    assert!(
        cache.stale(&targets, soon, all).1.is_empty(),
        "a fresh answer, unknown included, stands"
    );
    let (generation, stale) = cache.stale(&targets, now + FRESH_FOR, all);
    assert_eq!(stale.len(), 2, "a stale one is read again");
    cache.store(generation, Vec::new(), now);
    cache.stale(&targets[..1], soon, all);
    assert_eq!(cache.panes.len(), 1, "a pane no target names is dropped");
}

#[test]
fn a_running_resolve_is_not_started_again() {
    let mut cache = Cache::default();
    let now = Instant::now();
    let targets = [target("p1", true)];
    let (generation, first) = cache.stale(&targets, now, |_| true);
    assert_eq!(first.len(), 1);
    assert!(
        cache.stale(&targets, now, |_| true).1.is_empty(),
        "single flight"
    );
    cache.store(
        generation,
        vec![(targets[0].clone(), ok(Some("work")))],
        now,
    );
    let (_, again) = cache.stale(&targets, now + FRESH_FOR, |_| true);
    assert_eq!(
        again.len(),
        1,
        "it ran to its end, so a stale one reads again"
    );
}

#[test]
fn a_failed_read_keeps_the_held_profile() {
    let mut cache = Cache::default();
    let now = Instant::now();
    let targets = [target("p1", true)];
    let (generation, _) = cache.stale(&targets, now, |_| true);
    cache.store(
        generation,
        vec![(targets[0].clone(), ok(Some("work")))],
        now,
    );
    let later = now + FRESH_FOR;
    let (generation, _) = cache.stale(&targets, later, |_| true);
    cache.store(
        generation,
        vec![(targets[0].clone(), Err(Failure::Unavailable))],
        later,
    );
    assert_eq!(cache.known(&targets), [Some("work".to_owned())]);
    assert!(
        cache.stale(&targets, later, |_| true).1.is_empty(),
        "its time restarted"
    );
}

#[test]
fn a_resolve_begun_before_a_switch_is_dropped() {
    let mut cache = Cache::default();
    let now = Instant::now();
    let targets = [target("p1", true)];
    let (before, _) = cache.stale(&targets, now, |_| true);
    cache.clear();
    cache.store(before, vec![(targets[0].clone(), ok(Some("old")))], now);
    assert_eq!(cache.known(&targets), [None]);
    let (after, stale) = cache.stale(&targets, now, |_| true);
    assert_eq!(stale.len(), 1, "the switch let a new resolve start");
    cache.store(after, vec![(targets[0].clone(), ok(Some("new")))], now);
    assert_eq!(cache.known(&targets), [Some("new".to_owned())]);
}

static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn asked() -> MutexGuard<'static, Vec<String>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn record(target: &Target) -> Result<Option<String>, Failure> {
    asked().push(target.pane_id.clone());
    ok(Some("work"))
}

#[test]
fn the_overview_resolves_only_the_focused_agent() {
    let cache = Arc::new(Mutex::new(Cache::default()));
    let targets = [target("q2", false), target("q1", true)];
    let budget = Duration::from_secs(5);
    refresh(&cache, &targets, |target| target.focused, record, budget);
    assert_eq!(lock(&cache).focused(&targets), json!("work"));
    assert_eq!(
        lock(&cache).known(&targets),
        [None, Some("work".to_owned())]
    );
    assert_eq!(
        lock(&cache).focused(&[target("q2", false)]),
        Value::Null,
        "nothing focused"
    );
    refresh(&cache, &targets, |_| true, record, budget);
    let mine: Vec<String> = asked()
        .iter()
        .filter(|p| p.starts_with('q'))
        .cloned()
        .collect();
    assert_eq!(mine, ["q1", "q2"], "the fresh one was not read again");
}

static RELEASED: Mutex<Option<Arc<Mutex<Cache>>>> = Mutex::new(None);

fn check_released(_: &Target) -> Result<Option<String>, Failure> {
    let shared = RELEASED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let free = shared.is_some_and(|cache| cache.try_lock().is_ok());
    ok(Some(if free { "free" } else { "held" }))
}

#[test]
fn the_cache_is_not_held_while_a_resolve_runs() {
    let cache = Arc::new(Mutex::new(Cache::default()));
    *RELEASED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&cache));
    let targets = [target("p1", true)];
    refresh(
        &cache,
        &targets,
        |_| true,
        check_released,
        Duration::from_secs(5),
    );
    assert_eq!(lock(&cache).known(&targets), [Some("free".to_owned())]);
}

static GATE: Mutex<Option<mpsc::Receiver<()>>> = Mutex::new(None);

fn gated(_: &Target) -> Result<Option<String>, Failure> {
    let gate = GATE.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(gate) = gate {
        let _ = gate.recv_timeout(Duration::from_secs(5));
    }
    ok(Some("late"))
}

fn eventually(cache: &Mutex<Cache>, targets: &[Target], want: Option<&str>) -> Vec<Option<String>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let known = lock(cache).known(targets);
        if known == [want.map(str::to_owned)] || Instant::now() >= deadline {
            return known;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_slow_resolve_lands_after_the_budget() {
    let (release, gate) = mpsc::channel();
    *GATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(gate);
    let cache = Arc::new(Mutex::new(Cache::default()));
    let targets = [target("p1", true)];
    let started = Instant::now();
    refresh(&cache, &targets, |_| true, gated, Duration::from_millis(20));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "waited for the resolve"
    );
    assert_eq!(
        lock(&cache).known(&targets),
        [None],
        "not landed before release"
    );
    let _ = release.send(());
    assert_eq!(
        eventually(&cache, &targets, Some("late")),
        [Some("late".to_owned())]
    );
}

fn panics(_: &Target) -> Result<Option<String>, Failure> {
    panic!("resolver failed");
}

#[test]
fn a_panicking_resolve_still_leaves_the_in_flight_set() {
    let cache = Arc::new(Mutex::new(Cache::default()));
    let targets = [target("p1", true)];
    refresh(&cache, &targets, |_| true, panics, Duration::from_secs(5));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !lock(&cache).in_flight.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut cache = lock(&cache);
    assert!(cache.in_flight.is_empty(), "the pane stayed in flight");
    assert_eq!(cache.known(&targets), [None]);
    let later = Instant::now() + FRESH_FOR;
    assert_eq!(
        cache.stale(&targets, later, |_| true).1,
        targets,
        "read again later"
    );
}

#[test]
fn clearing_reads_again() {
    let mut cache = Cache::default();
    let now = Instant::now();
    let targets = [target("p1", true)];
    let (generation, _) = cache.stale(&targets, now, |_| true);
    cache.store(
        generation,
        vec![(targets[0].clone(), ok(Some("work")))],
        now,
    );
    cache.clear();
    assert_eq!(cache.stale(&targets, now, |_| true).1, targets);
    assert_eq!(cache.known(&targets), [None]);
}

#[test]
fn only_the_selected_hosts_known_agents_get_a_profile() {
    let mut agents = json!({
        "selected_host_id": "local",
        "agents": [
            { "pane_id": "p1", "host_id": "local" },
            { "pane_id": "p2", "host_id": "local" },
            { "pane_id": "p1", "host_id": "ssh" },
            { "pane_id": "p9", "host_id": "local" },
        ],
    });
    let targets = [target("p1", true), target("p2", false)];
    mark_agents(&mut agents, &targets, &[Some("work".to_owned()), None]);
    let list = &agents["agents"];
    assert_eq!(list[0]["profile"], "work");
    assert!(list[1].get("profile").is_none(), "unknown stays absent");
    assert!(list[2].get("profile").is_none(), "another host's pane");
    assert!(list[3].get("profile").is_none(), "not a target");
}
