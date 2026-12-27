//! A fake `docker` that logs every command it is given, and a sandbox to
//! run the Docker part of the scripts against it with `/bin/sh`.
use super::*;
use docker_mod::DockerPin;
use herdr_client::shell_quote;
use parse_mod::Parser;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const DAEMON: &str = "4HCU:YTFD:7Q3E:QWHN";

pub(super) fn image_id(n: usize) -> String {
    format!("sha256:{n:064x}")
}

/// How the fake `docker` answers.
pub(super) struct Fake<'a> {
    /// The current context's endpoint.
    pub(super) context: &'a str,
    pub(super) daemon: &'a str,
    /// A part of a command line that makes that command hang.
    pub(super) hang: &'a str,
    /// The dangling image ids `image ls` lists.
    pub(super) images: &'a [String],
    /// What `builder prune -f` prints.
    pub(super) pruned: &'a str,
    /// The `Reclaimable` text of the `Build Cache` row of `system df`.
    pub(super) reclaimable: &'a str,
    /// `image rm`'s stderr; empty makes it succeed.
    pub(super) rm_error: &'a str,
    /// What `{{.Size}}` prints.
    pub(super) size: &'a str,
    /// Seconds `image ls` takes.
    pub(super) slow: u32,
    /// What `{{len .RepoTags}}` prints.
    pub(super) tags: &'a str,
    /// The `{{len .RepoTags}}` inspect's stderr; non-empty makes it fail.
    pub(super) tags_error: &'a str,
}

impl Default for Fake<'_> {
    fn default() -> Self {
        Self {
            context: "",
            daemon: DAEMON,
            hang: "",
            images: &[],
            pruned: "Total reclaimed space: 1MB",
            reclaimable: "2.5MB (100%)",
            rm_error: "",
            size: "4096",
            slow: 0,
            tags: "0",
            tags_error: "",
        }
    }
}

/// A temp home with `bin` for the fakes, a runtime dir holding a real
/// socket for the rootless endpoint, and the logs the fake `docker` writes.
pub(super) struct Sandbox {
    _temp: tempfile::TempDir,
    pub(super) bin: PathBuf,
    /// Where the fake writes `DOCKER_CONFIG` and how many entries it held
    /// when `builder prune` ran.
    pub(super) config_log: PathBuf,
    pub(super) home: PathBuf,
    log: PathBuf,
    pub(super) root: PathBuf,
    pub(super) runtime: PathBuf,
}

impl Sandbox {
    pub(super) fn new() -> Self {
        let temp = crate::test_tempdir::private_tempdir().unwrap();
        let root = temp.path().to_owned();
        let (home, bin, runtime) = (root.join("home"), root.join("bin"), root.join("run"));
        for dir in [&home, &bin, &runtime] {
            fs::create_dir_all(dir).unwrap();
        }
        socket(&runtime.join("docker.sock"));
        tool(&bin, "uname", "echo Linux");
        tool(&bin, "ps", "echo bash");
        Self {
            _temp: temp,
            bin,
            config_log: root.join("config.log"),
            home,
            log: root.join("docker.log"),
            root,
            runtime,
        }
    }

    /// The rootless socket's endpoint in the runtime dir.
    pub(super) fn rootless(&self) -> String {
        format!("unix://{}/docker.sock", self.runtime.display())
    }

    pub(super) fn pin(&self) -> DockerPin {
        DockerPin {
            daemon: DAEMON.to_owned(),
            host: self.rootless(),
        }
    }

    pub(super) fn fake(&self, fake: &Fake) {
        let images: String = fake.images.iter().map(|id| format!("{id}\\n")).collect();
        let failing = |error: &str, ok: String| {
            if error.is_empty() {
                ok
            } else {
                format!("echo {} >&2; exit 1", shell_quote(error))
            }
        };
        let hang = if fake.hang.is_empty() {
            String::new()
        } else {
            format!(
                "case \"$*\" in *{}*) exec sleep 30 ;; esac",
                shell_quote(fake.hang)
            )
        };
        tool(
            &self.bin,
            "docker",
            &format!(
                r#"printf '%s\n' "$*" >> {log}
{hang}
case "$*" in
  'context inspect --format {{{{.Endpoints.docker.Host}}}}') echo {context} ;;
  *' info --format {{{{.ID}}}}') echo {daemon} ;;
  *' image ls --quiet --no-trunc --filter dangling=true') sleep {slow}; printf '{images}' ;;
  *' image inspect --format {{{{.Size}}}} -- '*) echo {size} ;;
  *' image inspect --format {{{{len .RepoTags}}}} -- '*) {tags} ;;
  *' image rm -- '*) {rm} ;;
  *' builder prune -f') printf '%s %s\n' "${{DOCKER_CONFIG:-unset}}" "$(ls -A "${{DOCKER_CONFIG:-/nonexistent}}" 2>/dev/null | wc -l)" > {config_log}; echo {pruned} ;;
  *' system df --format {{{{.Type}}}}|{{{{.Reclaimable}}}}') printf 'Images|1GB (10%%)\nBuild Cache|%s\n' {reclaimable} ;;
  *) exit 64 ;;
esac"#,
                log = shell_quote(&self.log.to_string_lossy()),
                config_log = shell_quote(&self.config_log.to_string_lossy()),
                context = shell_quote(fake.context),
                daemon = shell_quote(fake.daemon),
                slow = fake.slow,
                size = shell_quote(fake.size),
                tags = failing(fake.tags_error, format!("echo {}", shell_quote(fake.tags))),
                rm = failing(fake.rm_error, ":".to_owned()),
                pruned = shell_quote(fake.pruned),
                reclaimable = shell_quote(fake.reclaimable),
            ),
        );
    }

    /// The prefix with `XDG_RUNTIME_DIR` at the runtime dir, then `env`.
    pub(super) fn prefix(&self, env: &str) -> String {
        format!(
            "{}XDG_RUNTIME_DIR={}\nexport XDG_RUNTIME_DIR\n{env}",
            sandbox_prefix(&self.home, &self.bin),
            shell_quote(&self.runtime.to_string_lossy()),
        )
    }

    pub(super) fn scan(&self, env: &str, image_cap: usize) -> (Vec<u8>, parse_mod::Parsed) {
        self.scan_idle(env, image_cap, Duration::from_secs(10))
    }

    pub(super) fn scan_idle(
        &self,
        env: &str,
        image_cap: usize,
        idle: Duration,
    ) -> (Vec<u8>, parse_mod::Parsed) {
        self.scan_edited(env, image_cap, idle, |body| body)
    }

    /// [`Sandbox::scan_idle`] with Docker's query budget at `secs`.
    pub(super) fn scan_budget(&self, secs: u32) -> parse_mod::Parsed {
        let (_, parsed) = self.scan_edited("", 200, Duration::from_secs(10), |body| {
            body.replace("docker_budget=30\n", &format!("docker_budget={secs}\n"))
        });
        parsed
    }

    fn scan_edited(
        &self,
        env: &str,
        image_cap: usize,
        idle: Duration,
        edit: impl FnOnce(String) -> String,
    ) -> (Vec<u8>, parse_mod::Parsed) {
        let rows = table_mod::rows();
        let body = edit(script_mod::scan_body(&rows, 1).replace(
            &format!("image_cap={}\n", docker_mod::MAX_REMOTE_IMAGES),
            &format!("image_cap={image_cap}\n"),
        ));
        let mut raw = Vec::new();
        run_bounded(&(self.prefix(env) + &body), &[], &mut raw, idle);
        let mut parser = Parser::new(&rows, 1024 * 1024);
        std::io::Write::write_all(&mut parser, &raw).unwrap();
        (raw, parser.finish().unwrap())
    }

    /// Runs `driver` after the removal's Docker functions, with `env`
    /// first; its `E` records as (item, reason, KiB).
    pub(super) fn run_removal(&self, env: &str, driver: &str) -> Vec<(String, String, String)> {
        let script = format!(
            "{}heartbeat=1\n{}{}{}{driver}",
            self.prefix(env),
            script_mod::HEARTBEAT,
            docker_mod::ENDPOINT,
            docker_mod::REMOVE,
        );
        let mut raw = Vec::new();
        run_bounded(&script, &[], &mut raw, Duration::from_secs(10));
        let text = String::from_utf8(raw).unwrap();
        let fields: Vec<&str> = text
            .split('\0')
            .filter(|field| !field.is_empty() && *field != "H")
            .collect();
        fields
            .chunks(4)
            .map(|chunk| {
                assert_eq!(chunk[0], "E", "{text:?}");
                (
                    chunk[1].to_owned(),
                    chunk[2].to_owned(),
                    chunk[3].to_owned(),
                )
            })
            .collect()
    }

    /// Removes image `id` (item 0, 4 KiB) and the build cache (item 1,
    /// 7 KiB) pinned to `pin`, as the batch will, with `env` first.
    pub(super) fn remove_with(
        &self,
        pin: &DockerPin,
        id: &str,
        env: &str,
    ) -> Vec<(String, String, String)> {
        self.run_removal(
            env,
            &format!(
                "if docker_pinned {host} {daemon}; then\n  remove_image 0 {id} 4 || :\n  prune_build_cache 1 7 || :\nelse\n  emit E 0 endpoint 0\n  emit E 1 endpoint 0\nfi\n",
                host = shell_quote(&pin.host),
                daemon = shell_quote(&pin.daemon),
                id = shell_quote(id),
            ),
        )
    }

    pub(super) fn remove(&self, pin: &DockerPin, id: &str) -> Vec<(String, String, String)> {
        self.remove_with(pin, id, "")
    }

    pub(super) fn log(&self) -> Vec<String> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Every command the fake ran is one the Docker part may run.
    pub(super) fn assert_allowed(&self, host: &str) {
        let pinned = format!("--host {host} ");
        for line in self.log() {
            let allowed = line == "context inspect --format {{.Endpoints.docker.Host}}"
                || line.strip_prefix(&pinned).is_some_and(|rest| {
                    [
                        "info --format {{.ID}}",
                        "image ls --quiet --no-trunc --filter dangling=true",
                        "builder prune -f",
                        "system df --format {{.Type}}|{{.Reclaimable}}",
                    ]
                    .contains(&rest)
                        || [
                            "image inspect --format {{.Size}} -- sha256:",
                            "image inspect --format {{len .RepoTags}} -- sha256:",
                            "image rm -- sha256:",
                        ]
                        .iter()
                        .any(|start| {
                            rest.strip_prefix(start).is_some_and(|hex| {
                                hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
                            })
                        })
                });
            assert!(allowed, "docker ran {line:?}");
        }
    }
}

/// A real Unix socket file at `path`; it stays after the listener closes.
pub(super) fn socket(path: &Path) {
    drop(std::os::unix::net::UnixListener::bind(path).unwrap());
}

/// Two removal results: item 0 and item 1, each with its reason and KiB.
pub(super) fn results(first: (&str, &str), second: (&str, &str)) -> Vec<(String, String, String)> {
    vec![
        ("0".into(), first.0.into(), first.1.into()),
        ("1".into(), second.0.into(), second.1.into()),
    ]
}
