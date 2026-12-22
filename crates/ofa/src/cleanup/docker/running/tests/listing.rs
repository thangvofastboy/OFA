//! Parsing the running listing and the inspect, and `list` against a fake
//! Docker CLI.
use super::*;
#[cfg(unix)]
use std::cell::Cell;

/// One listing line in [`LS_TEMPLATE`]'s order; `labels` are the raw values
/// of project, working_dir, ofa.keep, org.testcontainers and the swarm
/// task id, an empty one meaning unset.
fn ls_line(id: &str, name: &str, labels: [&str; 5]) -> String {
    let mut fields = vec![id.to_owned(), name.to_owned()];
    fields.extend(
        labels
            .iter()
            .map(|value| serde_json::to_string(value).unwrap()),
    );
    fields.join("\t")
}

fn plain(id: &str, name: &str) -> String {
    ls_line(id, name, [""; 5])
}

/// One inspect line in [`INSPECT_TEMPLATE`]'s order.
fn state_line(id: &str) -> String {
    [
        id,
        "true",
        "2026-12-20T10:00:00.123456789Z",
        "4242",
        "false",
        "no",
        "bridge",
        "false",
        "false",
        "false",
    ]
    .join("\t")
}

#[test]
fn a_listing_line_reads_every_label() {
    let line = ls_line(
        &id(1),
        "web-db-1",
        ["web", "/home/u/we\tb", "true", "TRUE", "x1"],
    );
    assert_eq!(
        parse_listing(&format!("\n{line}\n\n")),
        Some(vec![Listed {
            id: id(1),
            labels: Labels {
                keep: true,
                project: Some("web".into()),
                swarm: true,
                testcontainers: true,
                working_dir: Some("/home/u/we\tb".into()),
            },
            name: "web-db-1".into(),
        }])
    );
    // `false` and unset keep nothing; an empty label is unset.
    let line = ls_line(&id(2), "a", ["", "", "false", "False", ""]);
    let found = parse_listing(&line).unwrap();
    assert_eq!(found[0].labels, Labels::default());
}

#[test]
fn one_line_that_does_not_read_fails_the_whole_listing() {
    let good = plain(&id(1), "a");
    let bad = [
        plain("abc", "a"),
        // `id(1)` is all digits; this one has letters to raise.
        plain(&id(0xab).to_uppercase(), "a"),
        good.replacen("\"\"", "{not json", 1),
        good.replacen("\"\"", "1", 1),
        good.rsplit_once('\t').unwrap().0.to_owned(),
        format!("{good}\t\"\""),
    ];
    for line in bad {
        assert_eq!(
            parse_listing(&format!("{good}\n{line}\n")),
            None,
            "{line:?}"
        );
    }
    assert_eq!(parse_listing("").map(|found| found.len()), Some(0));
}

#[test]
fn names_and_projects_lose_control_characters() {
    let line = ls_line(&id(1), "we\u{1b}b", ["pro\u{7}j", "/w", "", "", ""]);
    let found = parse_listing(&line).unwrap();
    assert_eq!(found[0].name, "we b");
    assert_eq!(found[0].labels.project.as_deref(), Some("pro j"));
}

#[test]
fn an_inspect_line_reads_every_field() {
    let text = state_line(&id(1)).replace(
        "\tfalse\tno\tbridge\tfalse",
        "\ttrue\tunless-stopped\thost\ttrue",
    );
    assert_eq!(
        parse_inspect(&text),
        HashMap::from([(
            id(1),
            State {
                auto_remove: true,
                network_mode: "host".into(),
                open_stdin: true,
                pid: 4242,
                restart_policy: "unless-stopped".into(),
                started_at: time("2026-12-20T10:00:00.123456789Z"),
            }
        )])
    );
}

#[test]
fn an_inspect_line_that_does_not_read_leaves_its_container_uninspected() {
    let good = state_line(&id(1));
    let bad = [
        state_line("abc"),
        good.replacen("\t4242\t", "\t", 1),
        good.replace("\tbridge\tfalse", "\tbridge\tyes"),
        good.replace("2026-12-20T10:00:00.123456789Z", "soon"),
        good.replace("\t4242\t", "\t-1\t"),
        // It stopped between the listing and the inspect.
        good.replacen("\ttrue\t", "\tfalse\t", 1),
    ];
    for text in bad {
        assert!(parse_inspect(&text).is_empty(), "{text:?}");
    }
}

/// A fake Docker CLI: the listing is `ls.txt`; an inspect answers each id
/// from `state-ID`, fails with "No such container" for `gone-ID` and with
/// another complaint for any other id, as the real CLI does. Every call is
/// logged.
#[cfg(unix)]
fn fake(dir: &Path) -> PathBuf {
    let path = dir.join("docker");
    let dir = dir.display();
    let script = format!(
        r#"#!/bin/sh
echo "$3 $4" >> '{dir}/log'
case "$3 $4" in
  "container ls") cat '{dir}/ls.txt' ;;
  "container inspect")
    shift 6; fail=0
    for id in "$@"; do
      if [ -f "{dir}/state-$id" ]; then cat "{dir}/state-$id"
      elif [ -f "{dir}/gone-$id" ]; then echo "Error response from daemon: No such container: $id" >&2; fail=1
      else echo "Error response from daemon: something broke" >&2; fail=1
      fi
    done
    exit $fail ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#
    );
    crate::test_executable::write(&path, script, 0o700).unwrap();
    path
}

#[cfg(unix)]
fn inspected(dir: &Path, n: u8) {
    std::fs::write(
        dir.join(format!("state-{}", id(n))),
        state_line(&id(n)) + "\n",
    )
    .unwrap();
}

#[cfg(unix)]
fn calls(dir: &Path, what: &str) -> usize {
    std::fs::read_to_string(dir.join("log"))
        .unwrap_or_default()
        .lines()
        .filter(|line| *line == what)
        .count()
}

#[cfg(unix)]
fn names(found: &[Unit]) -> Vec<Vec<String>> {
    found
        .iter()
        .map(|unit| unit.containers.iter().map(|c| c.name.clone()).collect())
        .collect()
}

#[cfg(unix)]
#[test]
fn list_gives_complete_units_and_drops_a_gone_container() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path();
    let web = |n: u8, name: &str| ls_line(&id(n), name, ["web", "/w/web", "", "", ""]);
    let listing = [web(1, "web-db"), plain(&id(2), "loose"), web(3, "web-app")].join("\n");
    std::fs::write(dir.join("ls.txt"), listing).unwrap();
    inspected(dir, 1);
    inspected(dir, 2);
    std::fs::write(dir.join(format!("gone-{}", id(3))), "").unwrap();
    let found = list(fake(dir).as_os_str(), HOST, &|| Ok(())).unwrap().0;
    assert_eq!(names(&found), [vec!["web-db"], vec!["loose"]]);
    assert_eq!(found[0].project.as_deref(), Some("web"));
    assert_eq!(found[0].containers[0].pid, 4242);
    // One batch, then each id alone.
    assert_eq!(calls(dir, "container inspect"), 1 + 3);
}

#[cfg(unix)]
#[test]
fn a_member_that_does_not_inspect_drops_its_whole_unit() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path();
    let web = |n: u8, name: &str| ls_line(&id(n), name, ["web", "/w/web", "", "", ""]);
    let listing = [web(1, "web-db"), web(2, "web-app"), plain(&id(3), "loose")].join("\n");
    std::fs::write(dir.join("ls.txt"), listing).unwrap();
    inspected(dir, 1);
    inspected(dir, 3);
    // id 2 fails with another complaint: not proven gone, so not inspected.
    let (found, listed) = list(fake(dir).as_os_str(), HOST, &|| Ok(())).unwrap();
    assert_eq!(names(&found), [vec!["loose"]]);
    // Its members still count as listed, so their samples are kept.
    assert_eq!(listed, [id(1), id(2), id(3)]);
}

#[cfg(unix)]
#[test]
fn the_one_by_one_fallback_stops_at_its_cap() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path();
    let count = FALLBACK_IDS as u8 + 5;
    let listing: Vec<String> = (1..=count)
        .map(|n| plain(&id(n), &format!("c{n}")))
        .collect();
    std::fs::write(dir.join("ls.txt"), listing.join("\n")).unwrap();
    for n in 2..=count {
        inspected(dir, n);
    }
    std::fs::write(dir.join(format!("gone-{}", id(1))), "").unwrap();
    let found = list(fake(dir).as_os_str(), HOST, &|| Ok(())).unwrap().0;
    // The gone one counts against the cap; those past it are uninspected.
    assert_eq!(found.len(), FALLBACK_IDS - 1);
    assert_eq!(calls(dir, "container inspect"), 1 + FALLBACK_IDS);
}

#[cfg(unix)]
#[test]
fn a_cancel_between_single_inspects_ends_the_listing() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path();
    let listing: Vec<String> = (1..=5).map(|n| plain(&id(n), "c")).collect();
    std::fs::write(dir.join("ls.txt"), listing.join("\n")).unwrap();
    std::fs::write(dir.join(format!("gone-{}", id(1))), "").unwrap();
    let checks = Cell::new(0);
    let stop = || {
        checks.set(checks.get() + 1);
        if checks.get() > 3 {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    };
    let result = list(fake(dir).as_os_str(), HOST, &stop);
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(calls(dir, "container inspect") < 1 + 5);
}

#[cfg(unix)]
#[test]
fn a_listing_that_does_not_read_fails() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path();
    std::fs::write(dir.join("ls.txt"), "c1\tweb\tweb\n").unwrap();
    let result = list(fake(dir).as_os_str(), HOST, &|| Ok(()));
    assert!(matches!(result, Err(Error::Output { .. })), "{result:?}");
    assert_eq!(calls(dir, "container inspect"), 0);
    // Nothing running asks for no inspect.
    std::fs::write(dir.join("ls.txt"), "").unwrap();
    assert_eq!(
        list(fake(dir).as_os_str(), HOST, &|| Ok(())).unwrap().0,
        Vec::<Unit>::new()
    );
}

/// Runs on every platform, so `list` is never dead code where the fake CLI
/// cannot run.
#[test]
fn a_missing_cli_fails_the_running_listing() {
    let missing = OsStr::new("/nonexistent/ofa-test/docker");
    let result = list(missing, HOST, &|| Ok(()));
    assert!(matches!(result, Err(Error::Failed { .. })), "{result:?}");
}

#[test]
fn a_listing_over_the_cap_fails_rather_than_split_a_stack() {
    let lines = |count: usize| -> String {
        (0..count)
            .map(|n| plain(&format!("{n:064x}"), "c"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let cap = MAX_ITEMS;
    assert_eq!(
        parse_listing(&lines(cap)).map(|found| found.len()),
        Some(cap)
    );
    assert_eq!(parse_listing(&lines(cap + 1)), None);
}
