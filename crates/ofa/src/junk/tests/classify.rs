//! Each test starts from one world whose `vite` (pid 700) is junk, asserted
//! by `the_baseline_is_junk`, and changes exactly one fact, so a keep can
//! only come from the rule under test.
use super::panes::{api, seen, session};
use crate::junk::{
    Error,
    classify::{Candidate, Candidates, MIN_AGE, Why, classify, intersect},
    facts::{Owner, ProcFacts},
    kinds::Kind,
    panes::PaneSets,
};
use crate::processes::Identity;
use std::path::Path;

const NOW: u64 = 1_800_000_000;
const UID: u32 = 1000;
const JUNK: u32 = 700;
pub(super) const ME: u32 = 500;

fn identity(pid: u32) -> Identity {
    Identity {
        pid,
        started: NOW - 3600,
    }
}

fn process(pid: u32, parent: Option<u32>, line: &str) -> ProcFacts {
    let argv: Vec<String> = line.split(' ').map(str::to_owned).collect();
    let name = Path::new(&argv[0])
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    ProcFacts {
        argv,
        euid: Some(UID),
        exe: None,
        identity: identity(pid),
        memory: 0,
        name,
        owner: Owner::Unmarked,
        pane_id: None,
        parent,
        sighup_ignored: Some(false),
        socket: None,
        ticks: Some(u64::from(pid) * 100),
        tty: Some(false),
        uid: Some(UID),
    }
}

pub(super) struct World {
    facts: Vec<ProcFacts>,
    boot: &'static str,
    pub(super) open: Vec<&'static str>,
}

impl World {
    /// pid 1, a `systemd --user` subreaper (900), this OFA (500) below it,
    /// and pid 700: a `vite` of the closed pane `w1:p9`, reparented to the
    /// subreaper. Daemon `alpha` has only `w1:p1` open.
    pub(super) fn new() -> Self {
        let mut init = process(1, None, "/sbin/init");
        init.uid = Some(0);
        init.euid = Some(0);
        init.name = "systemd".to_owned();
        let mut junk = process(
            JUNK,
            Some(900),
            "/home/u/app/node_modules/.bin/vite --port 5173",
        );
        junk.pane_id = Some("w1:p9".to_owned());
        junk.socket = Some(api(&session("alpha")));
        Self {
            facts: vec![
                init,
                process(900, Some(1), "/usr/lib/systemd/systemd --user"),
                process(ME, Some(900), "/usr/bin/ofa"),
                junk,
            ],
            boot: "b1",
            open: vec!["w1:p1"],
        }
    }

    fn get(&mut self, pid: u32) -> &mut ProcFacts {
        self.facts
            .iter_mut()
            .find(|facts| facts.identity.pid == pid)
            .expect("listed")
    }

    pub(super) fn junk(&mut self) -> &mut ProcFacts {
        self.get(JUNK)
    }

    fn add(&mut self, facts: ProcFacts) -> &mut Self {
        self.facts.push(facts);
        self
    }

    fn panes(&self) -> PaneSets {
        let alpha = session("alpha");
        PaneSets::gather([seen(&alpha, self.boot, &self.open)])
    }

    pub(super) fn classify(&self) -> Result<Candidates, Error> {
        classify(&self.facts, &self.panes(), identity(ME), NOW)
    }

    /// What became of pid 700, whatever its start time.
    fn judge(&self) -> Result<Option<Candidate>, Error> {
        let found = classify(&self.facts, &self.panes(), identity(ME), NOW)?;
        Ok(found
            .into_iter()
            .find(|(key, _)| key.pid == JUNK)
            .map(|(_, candidate)| candidate))
    }

    fn why(&self) -> Option<Why> {
        self.judge()
            .expect("classified")
            .map(|candidate| candidate.why)
    }
}

fn kept(change: impl FnOnce(&mut World)) {
    let mut world = World::new();
    change(&mut world);
    assert_eq!(world.why(), None);
}

#[test]
fn the_baseline_is_junk() {
    let world = World::new();
    let found = classify(&world.facts, &world.panes(), identity(ME), NOW).expect("classified");
    assert_eq!(found.len(), 1, "{found:?}");
    let candidate = world.judge().expect("classified").expect("junk");
    assert_eq!(
        candidate.why,
        Why::ClosedPane {
            kind: Kind::DevServer
        }
    );
    let key = world
        .panes()
        .daemon(&api(&session("alpha")))
        .map(|d| d.key());
    assert_eq!(candidate.daemon, key);
}

#[test]
fn a_process_reparented_to_a_systemd_subreaper_is_still_judged() {
    let world = World::new();
    assert_eq!(world.facts[1].name, "systemd");
    assert!(world.why().is_some());
}

#[test]
fn a_process_of_an_open_pane_is_kept() {
    kept(|world| world.junk().pane_id = Some("w1:p1".to_owned()));
}

#[test]
fn a_process_whose_ancestor_is_in_an_open_pane_is_kept() {
    for line in ["node /home/u/app/scripts/dev.js", "sh -c vite"] {
        kept(|world| {
            let mut parent = process(710, Some(900), line);
            parent.pane_id = Some("w1:p1".to_owned());
            parent.socket = Some(api(&session("alpha")));
            world.add(parent);
            world.junk().parent = Some(710);
        });
    }
}

#[test]
fn a_process_reparented_to_pid_1_with_an_open_pane_is_kept() {
    kept(|world| {
        world.junk().parent = Some(1);
        world.junk().pane_id = Some("w1:p1".to_owned());
    });
    let mut world = World::new();
    world.junk().parent = Some(1);
    assert!(world.why().is_some(), "pid 1 protects nothing below it");
}

#[test]
fn a_process_of_an_unknown_daemon_is_kept() {
    kept(|world| world.junk().socket = Some("/tmp/elsewhere/herdr.sock".into()));
}

#[test]
fn a_process_of_a_daemon_no_window_is_connected_to_is_kept() {
    kept(|world| world.junk().socket = Some(api(&session("beta"))));
}

#[test]
fn a_process_without_both_pane_keys_is_kept() {
    kept(|world| world.junk().pane_id = None);
    kept(|world| world.junk().socket = None);
}

#[test]
fn another_users_process_is_kept() {
    kept(|world| world.junk().uid = Some(1001));
    kept(|world| world.junk().euid = Some(0));
    kept(|world| world.junk().uid = None);
    kept(|world| world.junk().euid = None);
}

#[test]
fn ofa_running_as_root_refuses() {
    for root in [
        (|me: &mut ProcFacts| me.uid = Some(0)) as fn(&mut ProcFacts),
        |me| me.euid = Some(0),
    ] {
        let mut world = World::new();
        root(world.get(ME));
        assert!(matches!(world.judge(), Err(Error::RunsAsRoot)));
    }
}

#[test]
fn ofa_missing_from_its_own_listing_refuses() {
    let mut world = World::new();
    world.facts.retain(|facts| facts.identity.pid != ME);
    assert!(matches!(world.judge(), Err(Error::OwnProcessUnlisted)));
    let mut world = World::new();
    world.get(ME).uid = None;
    assert!(matches!(world.judge(), Err(Error::OwnProcessUnlisted)));
}

#[test]
fn a_process_with_a_terminal_or_an_unknown_one_is_kept() {
    kept(|world| world.junk().tty = Some(true));
    kept(|world| world.junk().tty = None);
}

#[test]
fn a_process_that_ignores_hangups_or_may_is_kept() {
    kept(|world| world.junk().sighup_ignored = Some(true));
    kept(|world| world.junk().sighup_ignored = None);
}

#[test]
fn a_process_younger_than_the_minimum_age_is_kept() {
    let age = MIN_AGE.as_secs();
    kept(|world| world.junk().identity.started = NOW - age + 1);
    kept(|world| world.junk().identity.started = NOW + 5);
    let mut world = World::new();
    world.junk().identity.started = NOW - age;
    assert!(
        world.why().is_some(),
        "exactly the minimum age is old enough"
    );
}

#[test]
fn pid_1_is_kept() {
    let mut world = World::new();
    let mut init = process(1, None, "/home/u/app/node_modules/.bin/vite");
    init.pane_id = Some("w1:p9".to_owned());
    init.socket = Some(api(&session("alpha")));
    world.facts[0] = init;
    let found = classify(&world.facts, &world.panes(), identity(ME), NOW).expect("classified");
    assert!(!found.keys().any(|key| key.pid == 1));
}

#[test]
fn herdr_and_what_runs_below_it_are_kept() {
    for line in ["/home/u/.local/bin/herdr server", "/usr/bin/herdr-daemon"] {
        kept(|world| {
            world.add(process(100, Some(900), line));
            world.add(process(710, Some(100), "node /home/u/app/scripts/dev.js"));
            world.junk().parent = Some(710);
        });
    }
}

#[test]
fn every_ofa_and_what_runs_below_it_are_kept() {
    // An OFA started from a pane that later closed: its children carry the
    // closed pane's id, have no terminal, and are of a recognised kind.
    for line in [
        "claude --print",
        "npx -y @modelcontextprotocol/server-memory",
        "cargo test -p ofa",
    ] {
        let mut world = World::new();
        world.add(process(600, Some(900), "/opt/ofa/ofa"));
        let mut child = process(610, Some(600), line);
        child.pane_id = Some("w1:p9".to_owned());
        child.socket = Some(api(&session("alpha")));
        world.add(child);
        let found = classify(&world.facts, &world.panes(), identity(ME), NOW).expect("classified");
        assert!(!found.keys().any(|key| key.pid == 610), "{line}");
        assert!(found.keys().any(|key| key.pid == JUNK), "{line}");
    }
    kept(|world| world.junk().parent = Some(ME));
}

#[test]
fn an_ofa_known_only_by_its_executable_still_protects() {
    kept(|world| {
        let mut other = process(600, Some(900), "ofa-dev-build");
        other.exe = Some("ofa".to_owned());
        other.name = "ofa-dev-build".to_owned();
        world.add(other);
        world.junk().parent = Some(600);
    });
}

#[test]
fn a_session_holder_or_a_terminal_holder_protects_what_runs_below_it() {
    for (line, name) in [
        ("tmux", "tmux"),
        ("/usr/share/code/code --type=renderer", "code"),
        ("nvim", "nvim"),
        // sshd rewrites its command line; the kernel's name stays.
        ("sshd: u@pts/0", "sshd"),
    ] {
        kept(|world| {
            let mut holder = process(710, Some(900), line);
            holder.name = name.to_owned();
            world.add(holder);
            world.junk().parent = Some(710);
        });
    }
    kept(|world| {
        let mut holder = process(710, Some(900), "node /home/u/app/scripts/dev.js");
        holder.tty = Some(true);
        world.add(holder);
        world.junk().parent = Some(710);
    });
}

#[test]
fn a_self_only_name_keeps_the_process_but_not_its_children() {
    kept(|world| world.junk().exe = Some("bash".to_owned()));
    let mut world = World::new();
    world.add(process(710, Some(900), "/usr/bin/zsh"));
    world.junk().parent = Some(710);
    assert!(world.why().is_some());
}

#[test]
fn a_parent_missing_from_the_listing_or_a_loop_keeps_the_process() {
    kept(|world| world.junk().parent = Some(4444));
    kept(|world| {
        world.add(process(710, Some(JUNK), "node /home/u/app/scripts/dev.js"));
        world.junk().parent = Some(710);
    });
}

/// A marked tool: `rust-analyzer-proc-macro-srv`, no pane variables.
fn marked(world: &mut World, owner: Owner) {
    let junk = world.junk();
    junk.argv =
        vec!["/home/u/.rustup/toolchains/stable/libexec/rust-analyzer-proc-macro-srv".to_owned()];
    junk.name = "rust-analyzer-p".to_owned();
    junk.pane_id = None;
    junk.socket = None;
    junk.owner = owner;
}

#[test]
fn a_tool_of_an_ofa_that_exited_is_left_by_ofa() {
    for gone in [
        Identity {
            pid: 4242,
            started: NOW - 7200,
        },
        // The pid now belongs to a newer process, not an OFA.
        Identity {
            pid: 900,
            started: NOW - 7200,
        },
    ] {
        let mut world = World::new();
        marked(&mut world, Owner::By(gone));
        assert_eq!(world.why(), Some(Why::LeftByOfa), "{gone:?}");
        assert_eq!(
            world.judge().expect("classified").expect("junk").daemon,
            None
        );
    }
}

#[test]
fn a_tool_of_another_live_ofa_is_kept() {
    kept(|world| {
        world.add(process(600, Some(900), "/opt/ofa/ofa"));
        marked(world, Owner::By(identity(600)));
    });
}

#[test]
fn a_bad_mark_is_kept_even_in_a_closed_pane() {
    kept(|world| world.junk().owner = Owner::Unknown);
}

#[test]
fn a_tool_of_this_ofa_outside_its_tree_is_a_stray() {
    let mut world = World::new();
    marked(&mut world, Owner::By(identity(ME)));
    assert_eq!(world.why(), Some(Why::Stray));
}

#[test]
fn a_live_grandchild_of_this_ofa_is_kept() {
    kept(|world| {
        world.add(process(510, Some(ME), "rust-analyzer"));
        marked(world, Owner::By(identity(ME)));
        world.junk().parent = Some(510);
    });
}

#[test]
fn a_marked_process_outside_the_tool_table_is_kept() {
    let gone = Owner::By(Identity {
        pid: 4242,
        started: NOW - 7200,
    });
    // What a debug adapter ran, and what that started in a closed pane.
    kept(|world| {
        marked(world, gone);
        world.junk().argv = vec!["python3".to_owned(), "app.py".to_owned()];
    });
    kept(|world| world.junk().owner = gone);
}

#[test]
fn an_unmarked_child_of_this_ofa_is_kept() {
    kept(|world| {
        marked(world, Owner::Unmarked);
        world.junk().parent = Some(ME);
    });
}

#[test]
fn junk_is_what_both_looks_found_alike() {
    let world = World::new();
    let first = classify(&world.facts, &world.panes(), identity(ME), NOW).expect("classified");
    let second =
        classify(&world.facts, &world.panes(), identity(ME), NOW + 60).expect("classified");
    assert_eq!(intersect(first.clone(), &second), first);

    let mut reopened = World::new();
    reopened.open.push("w1:p9");
    let second =
        classify(&reopened.facts, &reopened.panes(), identity(ME), NOW + 60).expect("classified");
    assert!(intersect(first.clone(), &second).is_empty());

    let mut marked_world = World::new();
    marked(&mut marked_world, Owner::By(identity(ME)));
    let other = classify(
        &marked_world.facts,
        &marked_world.panes(),
        identity(ME),
        NOW,
    )
    .expect("classified");
    assert!(
        intersect(first, &other).is_empty(),
        "the same process with another reason"
    );
}

#[test]
fn a_daemon_that_restarted_between_looks_drops_its_candidates() {
    let world = World::new();
    let first = classify(&world.facts, &world.panes(), identity(ME), NOW).expect("classified");
    let mut restarted = World::new();
    restarted.boot = "b2";
    let second =
        classify(&restarted.facts, &restarted.panes(), identity(ME), NOW + 60).expect("classified");
    assert_eq!(second.len(), 1, "the new boot alone would call it junk");
    assert!(intersect(first, &second).is_empty());
}

#[test]
fn an_open_pane_id_protects_even_without_its_socket() {
    kept(|world| {
        let mut parent = process(710, Some(900), "node /home/u/app/scripts/dev.js");
        parent.pane_id = Some("w1:p1".to_owned());
        world.add(parent);
        world.junk().parent = Some(710);
    });
}

#[test]
fn this_ofa_protects_its_children_whatever_its_name() {
    kept(|world| {
        let me = world.get(ME);
        me.argv = vec!["/home/u/ofa/target/release/ofa-dev".to_owned()];
        me.name = "ofa-dev".to_owned();
        world.junk().parent = Some(ME);
    });
}

/// Herdr gives a pane moved to another workspace a new id, while its
/// processes keep the old one: a pane id still held by a process below a
/// Herdr daemon is a live pane's, whatever the snapshot calls it now.
#[test]
fn a_pane_id_still_held_below_herdr_is_open() {
    kept(|world| {
        world.add(process(100, Some(900), "/home/u/.local/bin/herdr server"));
        let mut shell = process(110, Some(100), "-zsh");
        shell.pane_id = Some("w1:p9".to_owned());
        shell.socket = Some(api(&session("alpha")));
        world.add(shell);
    });
}

#[test]
fn a_pane_id_held_only_by_other_orphans_stays_closed() {
    let mut world = World::new();
    let mut sibling = process(720, Some(900), "node /home/u/app/scripts/watch.js");
    sibling.pane_id = Some("w1:p9".to_owned());
    sibling.socket = Some(api(&session("alpha")));
    world.add(sibling);
    assert!(world.why().is_some());
}

#[test]
fn start_times_a_second_apart_are_the_same_process() {
    // This OFA, with its start time read a second off.
    let world = World::new();
    let off = Identity {
        pid: ME,
        started: NOW - 3600 + 1,
    };
    let found = classify(&world.facts, &world.panes(), off, NOW).expect("found by pid");
    assert_eq!(found.len(), 1);
    // A mark a second off still names this OFA.
    let mut world = World::new();
    marked(&mut world, Owner::By(off));
    assert_eq!(world.why(), Some(Why::Stray));
}

#[test]
fn a_mark_names_another_live_ofa_within_the_slack_or_at_its_pid() {
    let other = |line: &str, started_off: u64| {
        let mut world = World::new();
        world.add(process(600, Some(900), line));
        marked(
            &mut world,
            Owner::By(Identity {
                pid: 600,
                started: NOW - 3600 + started_off,
            }),
        );
        world.why()
    };
    // Not named `ofa`: only its start time ties the mark to it.
    assert_eq!(other("/home/u/ofa/target/release/ofa-dev", 2), None);
    assert_eq!(
        other("/home/u/ofa/target/release/ofa-dev", 3),
        Some(Why::LeftByOfa)
    );
    // An OFA at the mark's pid keeps it, whatever its start time reads.
    assert_eq!(other("/opt/ofa/ofa", 100), None);
}

#[test]
fn a_kind_below_a_live_process_of_the_same_pane_is_kept() {
    // A GUI app or a supervisor not in the never-list that outlived the
    // pane, and still runs what it started.
    for line in [
        "node /home/u/app/scripts/dev.js",
        "/opt/SomeEditor/someeditor --no-sandbox",
    ] {
        kept(|world| {
            let mut parent = process(710, Some(900), line);
            parent.pane_id = Some("w1:p9".to_owned());
            parent.socket = Some(api(&session("alpha")));
            world.add(parent);
            world.junk().parent = Some(710);
        });
    }
}

#[test]
fn a_kind_below_junk_or_a_shell_of_the_same_pane_is_still_judged() {
    for line in ["npm run dev", "sh -c vite"] {
        let mut world = World::new();
        let mut parent = process(710, Some(900), line);
        parent.pane_id = Some("w1:p9".to_owned());
        parent.socket = Some(api(&session("alpha")));
        world.add(parent);
        world.junk().parent = Some(710);
        assert!(world.why().is_some(), "{line}");
    }
}

#[test]
fn a_live_process_of_another_pane_protects_what_it_runs() {
    // A wrapper of another pane, and a pm2 daemon a command in another pane
    // started: both may run this closed pane's processes now.
    for (line, name) in [
        ("node /home/u/app/scripts/dev.js", "node"),
        ("PM2 v5.3.0: God Daemon (/home/u/.pm2)", "PM2 v5.3.0: God"),
    ] {
        kept(|world| {
            let mut parent = process(710, Some(900), line);
            parent.name = name.to_owned();
            parent.pane_id = Some("w1:p8".to_owned());
            world.add(parent);
            world.junk().parent = Some(710);
        });
    }
}

#[test]
fn a_subreaper_without_pane_variables_protects_nothing() {
    let mut world = World::new();
    world.add(process(710, Some(900), "node /home/u/app/scripts/dev.js"));
    world.junk().parent = Some(710);
    assert!(world.why().is_some());
}

#[test]
fn a_gui_editor_or_a_supervisor_protects_what_it_runs() {
    for (line, name) in [
        ("/usr/share/cursor/cursor --type=renderer", "cursor"),
        ("/opt/windsurf/windsurf", "windsurf"),
        ("/opt/idea/bin/idea", "idea"),
        ("/opt/pycharm/bin/pycharm", "pycharm"),
        ("/opt/RustRover/bin/rustrover", "rustrover"),
        ("PM2 v5.3.0: God Daemon (/home/u/.pm2)", "PM2 v5.3.0: God"),
        ("/usr/bin/python3 /usr/bin/supervisord", "supervisord"),
        ("overmind start", "overmind"),
    ] {
        kept(|world| {
            let mut holder = process(710, Some(900), line);
            holder.name = name.to_owned();
            world.add(holder);
            world.junk().parent = Some(710);
        });
    }
}

#[test]
fn a_process_without_a_parent_other_than_pid_1_is_kept() {
    kept(|world| world.junk().parent = None);
}

#[test]
fn a_process_without_start_ticks_is_kept() {
    kept(|world| world.junk().ticks = None);
}

#[test]
fn a_start_time_that_moved_between_looks_is_the_same_candidate() {
    let world = World::new();
    let first = classify(&world.facts, &world.panes(), identity(ME), NOW).expect("classified");
    // The second listing read the boot time a second later.
    let mut moved = World::new();
    for facts in &mut moved.facts {
        facts.identity.started += 1;
    }
    let second =
        classify(&moved.facts, &moved.panes(), identity(ME), NOW + 60).expect("classified");
    assert_eq!(intersect(first.clone(), &second), first);
    // Other ticks are another process at the same pid.
    let mut reused = World::new();
    reused.junk().ticks = Some(999_999);
    let second =
        classify(&reused.facts, &reused.panes(), identity(ME), NOW + 60).expect("classified");
    assert!(intersect(first, &second).is_empty());
}
