//! Runs the removal script with `/bin/sh` against a sandbox home: the
//! request as raw stdin lines, the answer as plain records. Every path a
//! test sends is inside the sandbox, so even a check broken by a mutation
//! can only delete there.
use super::docker_fake::Sandbox;
use super::*;
use std::{fs, os::unix::fs::MetadataExt, path::Path, time::Duration};

/// What the script printed, in order.
#[derive(Debug, Default)]
pub(super) struct Answer {
    /// `(n, word, KiB)` per `E`.
    /// The items whose `rm` started (`X`).
    pub(super) cuts: Vec<String>,
    pub(super) ends: Vec<(String, String, String)>,
    pub(super) free: bool,
    pub(super) starts: Vec<String>,
    pub(super) warning: Option<String>,
}

impl Answer {
    /// The words of the `E` records, in order.
    pub(super) fn words(&self) -> Vec<&str> {
        self.ends.iter().map(|(_, word, _)| word.as_str()).collect()
    }
}

/// How to run it: extra shell lines first, and fragments to swap in.
#[derive(Default)]
pub(super) struct Options<'a> {
    pub(super) env: &'a str,
    /// Replaces the tools fragment.
    pub(super) tools: Option<String>,
    /// A mount table to read instead of `/proc/self/mountinfo`.
    pub(super) mountinfo: Option<&'a Path>,
    /// Keeps the `ps` the tools give: this machine's, unless `tools` set
    /// another. Otherwise a fake lists none of a row's programs, so one
    /// someone runs while the tests do cannot make a test fail.
    pub(super) real_ps: bool,
}

pub(super) fn body(sandbox: &Sandbox, options: &Options) -> String {
    let rows = table_mod::rows();
    let mut body = removal_mod::script::removal_body(&rows, 1);
    let mut tools = options
        .tools
        .clone()
        .unwrap_or_else(|| removal_mod::script::TOOLS.to_owned());
    if !options.real_ps {
        tools.push_str(&quiet_ps(sandbox));
    }
    body = body.replace(removal_mod::script::TOOLS, &tools);
    body = body.replace(script_mod::ID_FILES, &test_id_files(&sandbox.root));
    if let Some(mountinfo) = options.mountinfo {
        body = body.replace(
            "mountinfo=/proc/self/mountinfo\n",
            &format!(
                "mountinfo={}\n",
                herdr_client::shell_quote(&mountinfo.to_string_lossy())
            ),
        );
    }
    body
}

/// The tools line making `ps` a fake that lists no row's program.
pub(super) fn quiet_ps(sandbox: &Sandbox) -> String {
    let fake = sandbox.root.join("system");
    fs::create_dir_all(&fake).unwrap();
    tool(&fake, "ps", "echo init");
    format!(
        "ps_cmd={}\n",
        herdr_client::shell_quote(&fake.join("ps").to_string_lossy())
    )
}

/// The tools line making `rm` a slow one for any path holding `slow`.
pub(super) fn slow_rm(sandbox: &Sandbox, slow: &str) -> String {
    tool(
        &sandbox.root,
        "slow-rm",
        &format!("case \"$*\" in *{slow}*) sleep 4 ;; esac; exec /bin/rm \"$@\""),
    );
    format!(
        "rm_cmd={}\n",
        herdr_client::shell_quote(&sandbox.root.join("slow-rm").to_string_lossy())
    )
}

/// A runner for `remove_with` that runs its script on this machine in
/// `sandbox`, with the quiet `ps` and `tools` after the trusted tools.
pub(super) fn local_runner<'a>(
    sandbox: &'a Sandbox,
    tools: &'a str,
) -> impl FnMut(
    &str,
    &[u8],
    &mut (dyn std::io::Write + Send),
    herdr_client::ScriptLimits,
    &AtomicBool,
) -> herdr_client::Result<u64>
+ 'a {
    let prefix = sandbox.prefix("");
    let tools = format!("{}{}{tools}", removal_mod::script::TOOLS, quiet_ps(sandbox));
    let id_files = test_id_files(&sandbox.root);
    move |body, input, output, limits, stop| {
        let script = prefix.clone()
            + &body
                .replace(removal_mod::script::TOOLS, &tools)
                .replace(script_mod::ID_FILES, &id_files);
        herdr_client::run_script(
            herdr_client::ScriptHost::Local,
            &script,
            input,
            output,
            limits,
            stop,
        )
    }
}

/// The item a scan would offer for `path` as row `row`, `kib` large.
pub(super) fn item(path: &Path, row: &'static str, kib: u64) -> RemoteItem {
    let meta = fs::metadata(path).unwrap();
    RemoteItem::DevCache {
        busy: false,
        file: FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        },
        kib,
        path: fs::canonicalize(path)
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        row,
    }
}

/// Runs the removal with the item lines in `input`, the device's id and
/// the closing `Z`.
pub(super) fn run(sandbox: &Sandbox, input: &str, options: &Options) -> Answer {
    run_raw(sandbox, &format!("{input}N {TEST_ID}\nZ\n"), options)
}

/// Runs the removal with `input` as its whole stdin.
pub(super) fn run_raw(sandbox: &Sandbox, input: &str, options: &Options) -> Answer {
    let script = sandbox.prefix(options.env) + &body(sandbox, options);
    let mut raw = Vec::new();
    run_bounded(&script, input.as_bytes(), &mut raw, Duration::from_secs(10));
    read(&raw)
}

/// The records in `raw`, loosely: the tests check what the parser takes
/// elsewhere.
pub(super) fn read(raw: &[u8]) -> Answer {
    let text = String::from_utf8_lossy(raw).into_owned();
    let mut fields = text.split('\0').filter(|field| !field.is_empty());
    let mut answer = Answer::default();
    while let Some(tag) = fields.next() {
        let mut next = || fields.next().unwrap_or_default().to_owned();
        match tag {
            "H" => {}
            "U" => assert_eq!(next(), "Linux"),
            "S" => answer.starts.push(next()),
            "X" => answer.cuts.push(next()),
            "E" => {
                let (n, word, kib) = (next(), next(), next());
                answer.ends.push((n, word, kib));
            }
            "W" => answer.warning = Some(next()),
            "F" => {
                next();
                answer.free = true;
            }
            other => panic!("unexpected record {other:?} in {text:?}"),
        }
    }
    answer
}

/// The number of the row named `name` in the script's table.
pub(super) fn row_index(name: &str) -> usize {
    row(name).0
}

/// The `D` line removing `path` as row `name`'s item `n`, with the dev and
/// inode it has now, and 4 KiB.
pub(super) fn dev_line(n: usize, name: &str, path: &Path) -> String {
    let meta = fs::metadata(path).unwrap();
    let real = fs::canonicalize(path).unwrap();
    format!(
        "D {n} {} {} {} 4 {}\n",
        row_index(name),
        meta.dev(),
        meta.ino(),
        real.display()
    )
}

/// A cache folder at `path` holding a file, and a canary beside it.
pub(super) fn cache(path: &Path) {
    fs::create_dir_all(path.join("sub")).unwrap();
    fs::write(path.join("sub/blob"), b"cached").unwrap();
    let parent = path.parent().unwrap();
    fs::write(parent.join("canary"), b"keep").unwrap();
}

/// Whether the canary beside `path` is still there.
pub(super) fn canary_kept(path: &Path) -> bool {
    path.parent().unwrap().join("canary").exists()
}
