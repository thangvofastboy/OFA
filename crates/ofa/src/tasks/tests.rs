use super::*;
use crate::company::Company;
use crate::ledger::{Limits, Query, ReportStatus, TaskState, TimelineKind};
use crate::teleport::AgentKind;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

mod approve;
mod cancel;
mod cancelled_launch;
mod controls;
mod ended;
mod gaps;
mod handoff;
mod in_flight;
mod launch_failure;
mod lost_race;
mod message;
mod notices;
mod observe;
mod policy;
mod presence;
mod profile;
mod profiles;
mod prompt;
mod report;
mod retry;
mod roles;
mod roots;
mod session;
mod sleep;
mod spawn;
mod stalls;
mod start;
mod stop;
mod superseded;
mod switch;
mod tidy;
mod usage;
mod watch;
mod watcher;

/// A repository, a ledger, and a fake `herdr` in a private home. The fake
/// logs each call to `$HOME/calls`, one per line with `~` for newlines; a call whose arguments contain `fail`
/// exits 1. Installing a push guard logs `guard <company> task-<id>` there
/// too. A call starting with the text in `$HOME/gate` waits, once
/// logged, until `$HOME/gate.go` exists (see [`Fixture::gated`]). `agent get <pane>`
/// answers with the kind in `$HOME/kind.<pane>`, which `agent start` writes
/// (`claude` when there is none), failing as Herdr does for a pane with no
/// agent when it holds `none`, and the terminal id in `$HOME/term.<pane>`
/// (`term<n>` for pane `p<n>`, as `worktree create` made it, when there is
/// none), and the Claude session id in `$HOME/session.<pane>` when there
/// is one. While `$HOME/exits` exists, `agent send-keys <pane> ctrl+c` ends
/// the pane's agent.
/// `worktree create` makes a real Git worktree on the requested
/// branch from the requested base, numbered `n` from 1: workspace `w1<n>`,
/// pane `p<n>`. The snapshot lists `w1` as the repository's main checkout
/// and `w11`..`w19` as its linked worktrees.
struct Fixture {
    _dir: tempfile::TempDir,
    config: crate::config::Tasks,
    home: PathBuf,
    host: Host,
    ledger: PathBuf,
    /// The home `~` stands for in repository rules; `None` by default.
    policy_home: Option<PathBuf>,
    /// The claude-swap home the engine reads profiles from; `None` by
    /// default, so nothing outside the fixture is read or changed.
    profiles: Option<PathBuf>,
    repo: PathBuf,
}

impl Fixture {
    fn new(fail: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("app");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let home = dir.path().join("home");
        let bin = home.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = format!(
            r#"#!/bin/sh
{{ printf '%s' "$*" | tr '\n' '~'; printf '\n'; }} >> "$HOME/calls"
if [ -n "{fail}" ]; then case "$*" in *"{fail}"*) exit 1 ;; esac; fi
gate=$(cat "$HOME/gate" 2>/dev/null)
if [ -n "$gate" ]; then
  case "$*" in
    "$gate"*)
      : > "$HOME/gate.hit"
      i=0
      while [ ! -f "$HOME/gate.go" ] && [ "$i" -lt 200 ]; do sleep 0.05; i=$((i + 1)); done ;;
  esac
fi
case "$1 $2" in
  "agent start")
    kind=claude; pane=
    while [ $# -gt 0 ]; do
      case "$1" in --kind) kind=$2 ;; --pane) pane=$2 ;; esac
      shift
    done
    [ -z "$pane" ] || printf '%s' "$kind" > "$HOME/kind.$pane" ;;
  "agent get")
    kind=$(cat "$HOME/kind.$3" 2>/dev/null || echo claude)
    if [ "$kind" = none ]; then
      printf '{{"error":{{"code":"agent_not_found","message":"agent target %s not found"}}}}\n' "$3" >&2
      exit 1
    fi
    term=$(cat "$HOME/term.$3" 2>/dev/null || echo "term${{3#p}}")
    session=$(cat "$HOME/session.$3" 2>/dev/null)
    extra=
    [ -z "$session" ] || extra=",\"agent_session\":{{\"agent\":\"claude\",\"kind\":\"id\",\"value\":\"$session\"}}"
    printf '{{"result":{{"agent":{{"agent":"%s","pane_id":"%s","terminal_id":"%s"%s}}}}}}' "$kind" "$3" "$term" "$extra" ;;
  "agent send-keys")
    if [ -f "$HOME/exits" ] && [ "$4" = ctrl+c ]; then printf none > "$HOME/kind.$3"; fi ;;
  "api snapshot") printf '%s' '{snapshot}' ;;
  "workspace create") printf '%s' '{{"result":{{"workspace":{{"workspace_id":"w0"}}}}}}' ;;
  "worktree create")
    n=$(( $(cat "$HOME/count" 2>/dev/null || echo 0) + 1 ))
    printf '%s\n' "$n" > "$HOME/count"
    wt="$HOME/wt$n"
    git -C '{repo}' worktree add -q -b "$6" "$wt" "$8" >/dev/null 2>&1 || exit 1
    printf '{{"result":{{"workspace":{{"workspace_id":"w1%s"}},"tab":{{"tab_id":"t%s"}},"root_pane":{{"pane_id":"p%s","terminal_id":"term%s"}},"worktree":{{"path":"%s"}}}}}}' "$n" "$n" "$n" "$n" "$wt" ;;
esac
"#,
            snapshot = snapshot(),
            repo = repo.display(),
        );
        std::fs::write(bin.join("herdr"), script).unwrap();
        std::fs::set_permissions(bin.join("herdr"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        let mut host = Host::new(&ConnectTarget::Local).unwrap();
        host.env = vec![("HOME".into(), home.to_string_lossy().into_owned())];
        Self {
            config: crate::config::Tasks::default(),
            home,
            host,
            ledger: dir.path().join("ledger.sqlite3"),
            policy_home: None,
            profiles: None,
            repo,
            _dir: dir,
        }
    }

    /// Runs `run` with this fixture's environment.
    fn with<T>(&self, run: impl FnOnce(&Env<'_>) -> T) -> T {
        self.with_cancel(&AtomicBool::new(false), run)
    }

    /// Runs `run` with this fixture's environment and `cancelled`.
    fn with_cancel<T>(&self, cancelled: &AtomicBool, run: impl FnOnce(&Env<'_>) -> T) -> T {
        let connect = |_: &ConnectTarget| Some(self.host.clone());
        let guard = |run: &crate::guard::RunRef, _: &Path| {
            self.log(&format!(
                "guard {} {}",
                run.company.as_deref().unwrap_or("-"),
                run.run
            ));
        };
        run(&Env {
            cancelled,
            config: &self.config,
            connect: &connect,
            guard: &guard,
            home: self.profiles.as_deref(),
            ledger: &self.ledger,
            policy_home: self.policy_home.as_deref(),
        })
    }

    fn start_request(&self, limits: Limits) -> StartRequest {
        StartRequest {
            company: Arc::new(Company::implicit()),
            effort: None,
            goal: "Add CSV export to the reports page".into(),
            kind: AgentKind::Claude,
            limits,
            model: Some("opus".into()),
            profile: None,
            repo_key: self.repo.join(".git").to_string_lossy().into_owned(),
            repo_remote: None,
            spend: None,
            target: ConnectTarget::Local,
            workspace_id: "w1".into(),
        }
    }

    /// A root started with `limits`; its supervisor runs in pane `p1`.
    fn root(&self, limits: Limits) -> Started {
        self.with(|env| start(env, &self.start_request(limits)))
            .unwrap()
    }

    fn spawn(&self, pane: &str, request: SpawnRequest) -> Result<Spawned> {
        self.with(|env| spawn(env, &caller(pane), &request))
    }

    fn report(&self, pane: &str, request: ReportRequest) -> Result<Reported> {
        self.with(|env| report(env, &caller(pane), &request))
    }

    /// Runs `run` on another thread while the first `herdr` call starting
    /// with `prefix` is held, calls `during` there, then lets it go on.
    fn gated<T: Send>(
        &self,
        prefix: &str,
        run: impl FnOnce() -> T + Send,
        during: impl FnOnce(),
    ) -> T {
        std::fs::write(self.home.join("gate"), prefix).unwrap();
        let hit = self.home.join("gate.hit");
        std::thread::scope(|scope| {
            let worker = scope.spawn(run);
            for _ in 0..400 {
                if hit.exists() || worker.is_finished() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert!(hit.exists(), "no call reached the gate {prefix:?}");
            during();
            std::fs::write(self.home.join("gate.go"), "").unwrap();
            worker.join().unwrap()
        })
    }

    /// Appends `line` to the calls the fake `herdr` logs.
    fn log(&self, line: &str) {
        use std::io::Write;
        let mut calls = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.home.join("calls"))
            .unwrap();
        writeln!(calls, "{line}").unwrap();
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.home.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn store(&self) -> Store {
        Store::open(&self.ledger).unwrap()
    }

    fn task(&self, id: i64) -> Task {
        self.store().task(id).unwrap().unwrap()
    }

    /// The kinds recorded in task `id`'s timeline, oldest first.
    fn timeline(&self, id: i64) -> Vec<TimelineKind> {
        let query = Query {
            repo: None,
            run: run_key(id),
            after: None,
            limit: 50,
        };
        self.store()
            .timeline(&query)
            .unwrap()
            .into_iter()
            .map(|entry| entry.kind)
            .collect()
    }

    /// One watcher pass at `now` with `observed`, any gap between passes
    /// counting as continuous sighting, then the launch of the task it
    /// started, if any, as the app's worker would hand it off.
    fn tick(
        &self,
        watcher: &mut super::watch::Watcher,
        observed: &super::watch::Observed,
        now: Instant,
    ) {
        let started = self
            .with(|env| {
                watcher.tick(
                    env,
                    &mut self.store(),
                    observed,
                    (now, std::time::SystemTime::now()),
                    std::time::Duration::MAX,
                    true,
                )
            })
            .unwrap();
        if let Some(id) = started {
            self.with(|env| super::watch::launch(env, &mut self.store(), id));
        }
    }

    /// The notices typed into panes, as `pane line`.
    fn notices(&self) -> Vec<String> {
        self.calls()
            .iter()
            .filter_map(|call| call.strip_prefix("agent prompt "))
            .filter(|call| call.contains("[ofa task "))
            .map(str::to_owned)
            .collect()
    }

    /// The commit `reference` names in the repository.
    fn commit(&self, reference: &str) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(["rev-parse", reference])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// `herdr api snapshot` output: `w1` is the repository's main checkout,
/// `w11`..`w19` its linked worktrees.
fn snapshot() -> String {
    let workspace = |id: String, linked: bool| {
        serde_json::json!({
            "workspace_id": id,
            "worktree": {
                "repo_key": "/r/.git",
                "repo_name": "r",
                "repo_root": "/r",
                "checkout_path": format!("/r/{id}"),
                "is_linked_worktree": linked,
            },
        })
    };
    let mut workspaces = vec![workspace("w1".into(), false)];
    workspaces.extend((11..20).map(|n| workspace(format!("w{n}"), true)));
    serde_json::json!({
        "id": "cli:api:snapshot",
        "result": {"snapshot": {"workspaces": workspaces, "tabs": [], "panes": []}},
    })
    .to_string()
}

/// This machine's default session, running a Claude agent in each of
/// `agents`' panes.
fn agents(agents: &[(&str, herdr_client::protocol::AgentStatus)]) -> super::watch::Observed {
    let mut observed = super::watch::Observed::default();
    observed.connected(
        None,
        None,
        agents
            .iter()
            .map(|(pane, status)| ((*pane).to_owned(), Some(AgentKind::Claude), *status)),
    );
    observed
}

/// Makes the fake `herdr agent get` say `pane` runs a `kind` agent, or none
/// for `"none"`.
fn pane_runs(fixture: &Fixture, pane: &str, kind: &str) {
    std::fs::write(fixture.home.join(format!("kind.{pane}")), kind).unwrap();
}

fn caller(pane: &str) -> Caller {
    Caller {
        host: None,
        pane: pane.into(),
        session: None,
    }
}

fn limits(max_running: u32, max_total: u32, max_depth: u32) -> Limits {
    Limits {
        max_running,
        max_total,
        max_depth,
        allowed_kinds: vec!["claude".into(), "codex".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    }
}

fn role(role: &str, prompt: &str) -> SpawnRequest {
    SpawnRequest {
        prompt: prompt.into(),
        role: Some(role.into()),
        ..SpawnRequest::default()
    }
}

fn kind(kind: &str, prompt: &str) -> SpawnRequest {
    SpawnRequest {
        kind: Some(kind.into()),
        prompt: prompt.into(),
        ..SpawnRequest::default()
    }
}

fn done(text: &str) -> ReportRequest {
    ReportRequest {
        allow_dirty: false,
        cancel_children: false,
        status: ReportStatus::Done,
        text: text.into(),
    }
}

/// The calls that created a worktree.
fn creates(calls: &[String]) -> Vec<&String> {
    calls
        .iter()
        .filter(|call| call.starts_with("worktree create"))
        .collect()
}

fn state(fixture: &Fixture, id: i64) -> TaskState {
    fixture.task(id).state
}
