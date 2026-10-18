//! Transcripts of agents OFA dispatched to SSH hosts. Each tick asks at
//! most [`RemoteLimits::hosts`] hosts, those with runs active lately, for
//! what their Claude Code and Codex transcripts gained, through the same
//! bounded host scripts Teleport runs: one listing, then one read of the
//! changed transcripts from their cursors. Every script has an output bound
//! and a deadline, and the bytes fetched are parsed exactly as a local
//! transcript's are ([`super::scan::parse`]).
//!
//! Cursors are kept per host and remote path (`ssh:HOST:PATH`), and the
//! samples carry their host, so a remote worktree's path never attributes
//! this machine's transcripts or the other way round. Only the worker
//! thread calls this; it blocks on the network.
use super::{
    Error, Result, attribute,
    pricing::Pricing,
    scan::{self, Source, Transcript},
};
use crate::ledger::{CostSample, Store};
use chrono::{DateTime, Utc};
use herdr_client::{ScriptLimits, shell_quote};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

/// The marker starting each transcript's bytes in a read's output.
const CHUNK: &str = "OFA-CHUNK";
/// Unattributed working directories re-checked per host and tick.
const REATTRIBUTE: usize = 64;

/// How much one tick may ask of remote hosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RemoteLimits {
    /// Hosts asked per tick; the others wait their turn.
    pub(crate) hosts: usize,
    /// Transcripts one listing names, newest first.
    pub(crate) listed: usize,
    /// Transcripts read per host and tick.
    pub(crate) files: usize,
    /// Bytes read from one transcript per tick.
    pub(crate) per_file: u64,
    /// Bytes read from one host per tick, all transcripts together.
    pub(crate) per_host: u64,
    /// How long one script may take, from start to end.
    pub(crate) timeout: Duration,
    /// Runs active within this many days make their host worth asking, and
    /// only transcripts modified within it are listed.
    pub(crate) recent_days: u32,
}

pub(crate) const REMOTE_LIMITS: RemoteLimits = RemoteLimits {
    hosts: 4,
    listed: 2000,
    files: 32,
    per_file: 1024 * 1024,
    per_host: 4 * 1024 * 1024,
    timeout: Duration::from_secs(45),
    recent_days: 3,
};

/// What one host's scan did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostScan {
    pub(crate) host: String,
    pub(crate) listed: usize,
    pub(crate) read: usize,
    pub(crate) bytes: u64,
    pub(crate) added: usize,
    pub(crate) skipped: u64,
    pub(crate) reattributed: usize,
    pub(crate) unpriced: BTreeSet<String>,
}

/// Runs a host script: the SSH destination, the script body, its bounds,
/// and the flag that stops it. Production passes [`ssh`]; tests run the
/// same scripts on this machine in a home of their own.
pub(crate) type Runner<'a> =
    dyn FnMut(&str, &str, ScriptLimits, &AtomicBool) -> herdr_client::Result<Vec<u8>> + 'a;

/// Runs `body` on the SSH destination `host` through Teleport's host
/// scripts, which never address its Herdr session here.
pub(crate) fn ssh(
    host: &str,
    body: &str,
    limits: ScriptLimits,
    cancelled: &AtomicBool,
) -> herdr_client::Result<Vec<u8>> {
    let target = herdr_client::ConnectTarget::Ssh {
        target: host.to_owned(),
        session: "default".to_owned(),
    };
    let host =
        crate::teleport::Host::new(&target).map_err(|_| herdr_client::Error::ScriptUnsupported)?;
    host.capture_bounded(body, limits, cancelled)
}

/// The hosts to ask this tick: of those with runs active since `now` less
/// [`RemoteLimits::recent_days`], the next [`RemoteLimits::hosts`] after
/// `rotation`, which moves on so every host gets its turn.
pub(crate) fn due_hosts(
    store: &Store,
    limits: &RemoteLimits,
    now: DateTime<Utc>,
    rotation: &mut usize,
) -> Result<Vec<String>> {
    let since = now - chrono::Duration::days(i64::from(limits.recent_days));
    let mut hosts = store.remote_hosts(since, 256)?;
    if hosts.len() > limits.hosts {
        let start = *rotation % hosts.len();
        hosts.rotate_left(start);
        hosts.truncate(limits.hosts);
        *rotation = start + limits.hosts;
    } else {
        *rotation = 0;
    }
    Ok(hosts)
}

/// Reads what `host`'s transcripts gained and records it in `store`.
pub(crate) fn scan_host(
    store: &mut Store,
    host: &str,
    pricing: &Pricing,
    limits: &RemoteLimits,
    run: &mut Runner<'_>,
) -> Result<HostScan> {
    let mut done = HostScan {
        host: host.to_owned(),
        ..HostScan::default()
    };
    let remote = |source| Error::Remote {
        host: host.to_owned(),
        source,
    };
    let listing_limits = ScriptLimits {
        output: (limits.listed as u64).saturating_mul(4096),
        idle: limits.timeout,
    };
    let listing = within(limits.timeout, |cancelled| {
        run(
            host,
            &listing_script(limits.recent_days, limits.listed),
            listing_limits,
            cancelled,
        )
    })
    .map_err(remote)?;
    let transcripts = parse_listing(&listing, limits.listed);
    done.listed = transcripts.len();
    let cursors = store.cursors()?;
    let mut wanted = Vec::new();
    let mut budget = limits.per_host;
    for transcript in transcripts {
        if wanted.len() >= limits.files || budget == 0 {
            break;
        }
        let key = cursor_key(host, &transcript);
        let cursor = cursors.get(&key);
        if !transcript.changed_since(cursor) {
            continue;
        }
        let (start, state) = scan::resume(&transcript, cursor);
        let limit = limits.per_file.min(budget);
        budget -= limit;
        wanted.push(Wanted {
            transcript,
            key,
            start,
            state,
            limit,
        });
    }
    if !wanted.is_empty() {
        let read_limits = ScriptLimits {
            output: (limits.per_host - budget)
                .saturating_add(wanted.len() as u64 * 64)
                .saturating_add(1024),
            idle: limits.timeout,
        };
        let output = within(limits.timeout, |cancelled| {
            run(host, &read_script(&wanted), read_limits, cancelled)
        })
        .map_err(remote)?;
        let chunks = parse_chunks(&output, &wanted).ok_or_else(|| Error::RemoteOutput {
            host: host.to_owned(),
        })?;
        let worktrees = store.worktrees_on(Some(host))?;
        for (wanted, bytes) in wanted.into_iter().zip(chunks) {
            let chunk = scan::parse(
                &wanted.transcript,
                &format!("ssh:{host}:"),
                wanted.start,
                wanted.state,
                bytes,
                wanted.limit,
            )?;
            done.read += 1;
            done.bytes += chunk.bytes;
            done.skipped += chunk.skipped;
            let samples: Vec<CostSample> = chunk
                .usage
                .into_iter()
                .map(|usage| {
                    let run = usage
                        .cwd
                        .as_deref()
                        .and_then(|cwd| attribute::run_for(cwd, &worktrees));
                    let cost = pricing.micro_usd(&usage.model, &usage.tokens);
                    if cost.is_none() {
                        done.unpriced.insert(usage.model.clone());
                    }
                    CostSample {
                        source: wanted.transcript.source.name(),
                        dedupe_key: usage.dedupe_key,
                        at: usage.at.unwrap_or_else(Utc::now),
                        model: usage.model,
                        cwd: usage.cwd,
                        host: Some(host.to_owned()),
                        repo: run.map(|run| run.repo),
                        run: run.map(|run| run.run.clone()),
                        tokens: usage.tokens,
                        cost_micro_usd: cost.unwrap_or(0),
                    }
                })
                .collect();
            done.added += store.record_scan(&samples, &[(wanted.key, chunk.cursor)])?;
        }
    }
    let worktrees = store.worktrees_on(Some(host))?;
    if !worktrees.is_empty() {
        for cwd in store.unattributed_cwds(Some(host), REATTRIBUTE)? {
            if let Some(worktree) = attribute::run_for(&cwd, &worktrees) {
                done.reattributed += store.attribute_cwd(Some(host), &cwd, worktree)?;
            }
        }
    }
    Ok(done)
}

/// The cursor of `transcript` on `host`, apart from this machine's paths.
pub(crate) fn cursor_key(host: &str, transcript: &Transcript) -> String {
    format!("ssh:{host}:{}", transcript.path.display())
}

/// One transcript to read: where from, how much, and its carried state.
pub(crate) struct Wanted {
    pub(crate) transcript: Transcript,
    pub(crate) key: String,
    pub(crate) start: u64,
    pub(crate) state: scan::LineState,
    pub(crate) limit: u64,
}

/// Runs `work` with a flag set once `timeout` passes, which stops a host
/// script however much output it still trickles.
fn within<T>(timeout: Duration, work: impl FnOnce(&AtomicBool) -> T) -> T {
    let cancelled = AtomicBool::new(false);
    let (done, finished) = mpsc::channel::<()>();
    let flag = &cancelled;
    thread::scope(|scope| {
        scope.spawn(move || {
            if let Err(mpsc::RecvTimeoutError::Timeout) = finished.recv_timeout(timeout) {
                flag.store(true, Ordering::Release);
            }
        });
        let result = work(&cancelled);
        drop(done);
        result
    })
}

/// Lists the transcripts modified in the last `days` days, newest first,
/// at most `max`: `SOURCE SIZE MTIME PATH` per line, the time in seconds.
/// `stat` is tried in its GNU and then its BSD form.
pub(crate) fn listing_script(days: u32, max: usize) -> String {
    format!(
        r#"list() {{
    [ -d "$2" ] || return 0
    find "$2" -maxdepth 6 -type f -name '*.jsonl' -mtime -{days} 2>/dev/null | while IFS= read -r f; do
        st=$(stat -c '%s %Y' "$f" 2>/dev/null || stat -f '%z %m' "$f" 2>/dev/null) || continue
        printf '%s %s %s\n' "$1" "$st" "$f"
    done
}}
{{
    if [ -n "${{CLAUDE_CONFIG_DIR:-}}" ]; then
        rest=$CLAUDE_CONFIG_DIR
        while [ -n "$rest" ]; do
            d=${{rest%%,*}}
            case $rest in *,*) rest=${{rest#*,}} ;; *) rest= ;; esac
            d=$(printf '%s' "$d" | sed 's/^ *//; s/ *$//')
            [ -z "$d" ] || list claude "$d/projects"
        done
    else
        list claude "$HOME/.claude/projects"
        list claude "$HOME/.config/claude/projects"
    fi
    list codex "${{CODEX_HOME:-$HOME/.codex}}/sessions"
}} | sort -k3,3nr | head -n {max}
"#
    )
}

/// The transcripts a listing names, at most `max`; malformed lines are
/// skipped.
pub(crate) fn parse_listing(output: &[u8], max: usize) -> Vec<Transcript> {
    String::from_utf8_lossy(output)
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, ' ');
            let source = match fields.next()? {
                "claude" => Source::Claude,
                "codex" => Source::Codex,
                _ => return None,
            };
            let len = fields.next()?.parse().ok()?;
            let seconds: i64 = fields.next()?.parse().ok()?;
            let path = fields.next().filter(|path| path.starts_with('/'))?;
            Some(Transcript {
                source,
                path: PathBuf::from(path),
                len,
                modified: seconds.checked_mul(1000),
            })
        })
        .take(max)
        .collect()
}

/// Reads each of `wanted` from its start, at most its limit, each after a
/// `OFA-CHUNK INDEX LENGTH` line; a transcript gone meanwhile reads empty.
pub(crate) fn read_script(wanted: &[Wanted]) -> String {
    let mut script = String::from(
        r#"t=$(mktemp "${TMPDIR:-/tmp}/ofa-cost.XXXXXXXXXX")
trap 'rm -f "$t"' EXIT
chunk() {
    if [ -f "$1" ]; then
        tail -c +"$2" "$1" 2>/dev/null | head -c "$3" >"$t" || :
    else
        : >"$t"
    fi
    n=$(wc -c <"$t" | tr -d ' ')
    printf 'OFA-CHUNK %s %s\n' "$4" "$n"
    cat "$t"
}
"#,
    );
    for (index, wanted) in wanted.iter().enumerate() {
        script.push_str(&format!(
            "chunk {} {} {} {index}\n",
            shell_quote(&wanted.transcript.path.to_string_lossy()),
            wanted.start + 1,
            wanted.limit,
        ));
    }
    script
}

/// The bytes read for each of `wanted`, in order, or `None` when the
/// output is not what [`read_script`] prints.
pub(crate) fn parse_chunks<'a>(output: &'a [u8], wanted: &[Wanted]) -> Option<Vec<&'a [u8]>> {
    let mut chunks = Vec::with_capacity(wanted.len());
    let mut rest = output;
    for (index, wanted) in wanted.iter().enumerate() {
        let end = rest.iter().position(|byte| *byte == b'\n')?;
        let header = std::str::from_utf8(&rest[..end]).ok()?;
        let mut words = header.split(' ');
        let (Some(CHUNK), Some(found), Some(length), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return None;
        };
        if found.parse::<usize>().ok()? != index {
            return None;
        }
        let length: usize = length.parse().ok()?;
        if length as u64 > wanted.limit {
            return None;
        }
        let body = rest.get(end + 1..end + 1 + length)?;
        chunks.push(body);
        rest = &rest[end + 1 + length..];
    }
    rest.is_empty().then_some(chunks)
}
