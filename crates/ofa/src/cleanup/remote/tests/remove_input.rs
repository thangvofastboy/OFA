//! The removal script's request and its end: a request it does not expect
//! removes nothing, Docker's items go to the pinned daemon only, and once
//! the reader is gone nothing more is removed.
use super::docker_fake::{Fake, Sandbox, image_id};
use super::remove_fake::{
    Options, body, cache, canary_kept, dev_line, item, local_runner, row_index, run, run_raw,
};
use super::*;
use herdr_client::shell_quote;
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// Two yarn-like caches the tests send: yarn and npm.
fn two(sandbox: &Sandbox) -> (std::path::PathBuf, std::path::PathBuf) {
    let yarn = sandbox.home.join(".cache/yarn");
    let npm = sandbox.home.join(".npm/_cacache");
    cache(&yarn);
    cache(&npm);
    (yarn, npm)
}

#[test]
fn two_items_are_removed_in_order_with_the_free_space() {
    let sandbox = Sandbox::new();
    let (yarn, npm) = two(&sandbox);
    let input = format!(
        "O {}\n{}{}",
        sandbox.home.display(),
        dev_line(0, "yarn", &yarn),
        dev_line(3, "npm", &npm)
    );
    let answer = run(&sandbox, &input, &Options::default());
    assert_eq!(answer.starts, ["0", "3"]);
    assert_eq!(answer.words(), ["done", "done"]);
    assert!(answer.free);
    assert!(!yarn.exists() && !npm.exists());
}

/// Every line it does not expect refuses the whole batch, even when the
/// first item was whole.
#[test]
fn a_request_it_does_not_expect_removes_nothing() {
    let sandbox = Sandbox::new();
    let (yarn, npm) = two(&sandbox);
    let first = dev_line(0, "yarn", &yarn);
    let second = dev_line(1, "npm", &npm);
    let npm_row = row_index("npm");
    let real = fs::canonicalize(&npm).unwrap();
    let bad = [
        second.replace("D 1 ", "D 0 "),
        second.replace(&format!("D 1 {npm_row} "), "D 1 999 "),
        second.replace(&format!(" {}", real.display()), " relative/path"),
        second.replace(
            &format!(" {}", real.display()),
            &format!(" {}\\x", real.display()),
        ),
        second.replace(" 4 ", " 4 extra "),
        second.replace(" 4 ", " -4 "),
        format!("M 1 4 {}\n", "f".repeat(64)),
        "M 1 4 sha256:abc def\n".to_owned(),
        "C 1\n".to_owned(),
        "X 1 2\n".to_owned(),
        format!("O {}\n", sandbox.home.display()),
        "P a b\nP a b\n".to_owned(),
        "P a b c\n".to_owned(),
        "P $(touch) x\n".to_owned(),
        "\n".to_owned(),
        // Lines too short for their tag.
        "D \n".to_owned(),
        "D 1\n".to_owned(),
        "M 1\n".to_owned(),
        "C \n".to_owned(),
        "P \n".to_owned(),
        // A second id.
        format!("N {TEST_ID}\n"),
        // Anything after the closing line.
        format!("Z\n{second}"),
    ];
    for line in bad {
        let answer = run(&sandbox, &format!("{first}{line}"), &Options::default());
        assert_eq!(answer.warning.as_deref(), Some("input"), "{line:?}");
        assert!(answer.starts.is_empty(), "{line:?}");
        assert!(yarn.join("sub/blob").exists(), "{line:?}");
    }
    // An id that is not one, as the request's only id line.
    let ids = [
        "0123".to_owned(),
        TEST_ID.to_uppercase(),
        String::new(),
        // A machine and boot id pair with a part missing, or a third.
        format!("{TEST_ID}:"),
        format!(":{TEST_ID}"),
        format!("{TEST_ID}:{TEST_ID}:{TEST_ID}"),
        format!("{TEST_ID}:0123"),
    ];
    for id in ids {
        let input = format!("{first}N {id}\nZ\n");
        let answer = run_raw(&sandbox, &input, &Options::default());
        assert_eq!(answer.warning.as_deref(), Some("input"), "{id:?}");
        assert!(answer.starts.is_empty(), "{id:?}");
        assert!(yarn.join("sub/blob").exists(), "{id:?}");
    }
    // A whole pair is read as an id, and is not this device's.
    let pair = format!("{TEST_ID}:{TEST_ID}");
    let answer = run_raw(
        &sandbox,
        &format!("{first}N {pair}\nZ\n"),
        &Options::default(),
    );
    assert_eq!(answer.warning.as_deref(), Some("device"), "{answer:?}");
    assert!(yarn.join("sub/blob").exists());
    // 257 items are one too many; 256 are taken.
    let many: String = (1..=256).map(|n| format!("C {n} 1\n")).collect();
    let answer = run(&sandbox, &format!("{first}{many}"), &Options::default());
    assert_eq!(answer.warning.as_deref(), Some("input"));
    assert!(yarn.join("sub/blob").exists());
    let many: String = (1..256).map(|n| format!("C {n} 1\n")).collect();
    let answer = run(&sandbox, &format!("{first}{many}"), &Options::default());
    assert_eq!(answer.warning, None);
    assert_eq!(answer.starts.len(), 256);
    assert!(!yarn.exists());
}

/// A request cut short, without its closing line, removes nothing, even
/// when every line it holds is whole.
#[test]
fn a_request_cut_short_removes_nothing() {
    let sandbox = Sandbox::new();
    let (yarn, npm) = two(&sandbox);
    let whole = dev_line(0, "yarn", &yarn) + &dev_line(1, "npm", &npm);
    for input in [whole.clone(), format!("{whole}Z")] {
        let answer = run_raw(&sandbox, &input, &Options::default());
        assert_eq!(answer.warning.as_deref(), Some("input"), "{input:?}");
        assert!(answer.starts.is_empty());
        assert!(yarn.join("sub/blob").exists() && npm.join("sub/blob").exists());
    }
}

#[test]
fn docker_items_go_to_the_pinned_daemon_once() {
    let sandbox = Sandbox::new();
    let (yarn, _) = two(&sandbox);
    let images = [image_id(1)];
    let rootless = sandbox.rootless();
    sandbox.fake(&Fake {
        context: &rootless,
        images: &images,
        ..Fake::default()
    });
    let pin = sandbox.pin();
    let input = format!(
        "P {} {}\n{}M 1 8 {}\nC 2 9\n",
        pin.host,
        pin.daemon,
        dev_line(0, "yarn", &yarn),
        images[0]
    );
    let answer = run(&sandbox, &input, &Options::default());
    assert_eq!(answer.words(), ["done", "done", "done"]);
    assert_eq!(answer.ends[1].2, "8");
    let log = sandbox.log();
    assert_eq!(
        log.iter()
            .filter(|line| line.ends_with("info --format {{.ID}}"))
            .count(),
        1,
        "{log:?}"
    );
    // With no pin, Docker is never asked.
    let answer = run(
        &sandbox,
        &format!("M 0 8 {}\nC 1 9\n", images[0]),
        &Options::default(),
    );
    assert_eq!(answer.words(), ["endpoint", "endpoint"]);
    assert_eq!(sandbox.log(), log);
}

/// Runs the removal with `input`, reads up to item 0's start, then hangs
/// up, and waits a bounded time for the script to end. `ignore_pipe` starts
/// it with SIGPIPE ignored, so only a failed write can stop it.
fn hang_up_after_first_start(sandbox: &Sandbox, input: &str, options: &Options, ignore_pipe: bool) {
    let script = sandbox.prefix(options.env) + &body(sandbox, options);
    let mut command = if ignore_pipe {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "trap '' PIPE; exec /bin/sh -c \"$1\"", "sh", &script]);
        command
    } else {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &script]);
        command
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut seen = Vec::new();
    let mut byte = [0];
    while !seen.ends_with(b"S\x000\x00") {
        assert_eq!(stdout.read(&mut byte).unwrap(), 1, "{seen:?}");
        seen.push(byte[0]);
    }
    drop(stdout);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.is_some(), "the script kept going without a reader");
}

#[test]
fn nothing_more_is_removed_once_the_reader_is_gone() {
    for ignore_pipe in [false, true] {
        let sandbox = Sandbox::new();
        let (yarn, npm) = two(&sandbox);
        // Item 0's rm is slow, so the hang-up lands while it runs; item
        // 1's is quick, so only the failed write can save it.
        tool(
            &sandbox.root,
            "slow-rm",
            "case \"$*\" in *yarn*) sleep 3 ;; esac; exec /bin/rm \"$@\"",
        );
        let tools = removal_mod::script::TOOLS.to_owned()
            + &format!(
                "rm_cmd={}\n",
                shell_quote(&sandbox.root.join("slow-rm").to_string_lossy())
            );
        let options = Options {
            tools: Some(tools),
            ..Options::default()
        };
        let input =
            dev_line(0, "yarn", &yarn) + &dev_line(1, "npm", &npm) + &format!("N {TEST_ID}\nZ\n");
        hang_up_after_first_start(&sandbox, &input, &options, ignore_pipe);
        assert!(npm.join("sub/blob").exists(), "ignore_pipe {ignore_pipe}");
        assert!(canary_kept(&yarn));
    }
}

/// The batch runner and its parser against the real script: what the
/// script prints is what the parser takes.
#[test]
fn the_runner_reads_what_the_script_prints() {
    let sandbox = Sandbox::new();
    let (yarn, npm) = two(&sandbox);
    let items = [item(&yarn, "yarn", 4), item(&npm, "npm", 6)];
    let open = [fs::canonicalize(&npm)
        .unwrap()
        .join("sub")
        .to_string_lossy()
        .into_owned()];
    let mut runner = local_runner(&sandbox, "");
    let removal = remove_with(
        &mut runner,
        &open,
        Pins {
            device_id: Some(&test_id()),
            docker: None,
        },
        &items,
        Trigger::User,
        Duration::from_secs(60),
        &AtomicBool::new(false),
    );
    assert!(removal.stopped.is_none(), "{:?}", removal.stopped);
    assert_eq!(removal.results, [Removed::Done { kib: 4 }, Removed::Open]);
    assert!(removal.free_kib.is_some());
    assert!(!yarn.exists() && npm.join("sub/blob").exists());
}
