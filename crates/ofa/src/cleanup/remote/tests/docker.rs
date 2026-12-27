//! The Docker part of an SSH device's scan as the parser and the scan take
//! it: the daemon it is pinned to, the dangling images by id, the build
//! cache, and everything the device could send instead.
use super::*;
use docker_mod::{DockerPin, DockerSkipped, MAX_REMOTE_IMAGES};
use herdr_client::ScriptLimits;
use parse_mod::{Error as ParseError, Parser};
use std::{io::Write, sync::atomic::AtomicBool, time::Duration};

const HOST: &str = "unix:///run/user/1000/docker.sock";
const DAEMON: &str = "4HCU:YTFD:7Q3E:QWHN";

fn image_id(n: usize) -> String {
    format!("sha256:{n:064x}")
}

fn parse(bytes: &[u8]) -> Result<parse_mod::Parsed, ParseError> {
    let rows = table_mod::rows();
    let mut parser = Parser::new(&rows, 1024 * 1024);
    let _ = parser.write_all(bytes);
    parser.finish()
}

/// A Linux scan pinned to [`HOST`] and [`DAEMON`], then `rest`.
fn pinned(rest: &[&[&str]]) -> Vec<u8> {
    let mut bytes = records(&[&["U", "Linux"], &["P", HOST, DAEMON]]);
    bytes.extend(records(rest));
    bytes
}

fn pin() -> DockerPin {
    DockerPin {
        daemon: DAEMON.to_owned(),
        host: HOST.to_owned(),
    }
}

#[test]
fn a_scan_reads_its_daemon_its_dangling_images_and_its_build_cache() {
    let (a, b) = (image_id(1), image_id(2));
    let parsed = parse(&pinned(&[
        &["I", &a, "4096"],
        &["H"],
        &["I", &b, "1"],
        &["B", "2.5MB (100%)"],
    ]))
    .unwrap();
    assert_eq!(parsed.docker, Some(pin()));
    assert_eq!(parsed.docker_skipped, None);
    assert_eq!(
        parsed.items,
        vec![
            RemoteItem::Image { id: a, kib: 4 },
            RemoteItem::Image { id: b, kib: 1 },
            RemoteItem::BuildCache { kib: 2442 },
        ]
    );
}

#[test]
fn the_docker_part_follows_the_rows() {
    let (n, row) = row("yarn");
    let n = n.to_string();
    let path = format!("/home/u/{}", row.suffix);
    let mut bytes = records(&[
        &["U", "Linux"],
        &["S", &n],
        &["R", &n, &path, "1", "2", "3", "0"],
    ]);
    bytes.extend(records(&[&["P", HOST, DAEMON], &["I", &image_id(1), "0"]]));
    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.items.len(), 2);
    assert_eq!(parsed.docker, Some(pin()));
}

#[test]
fn a_bad_image_id_is_refused() {
    let short = format!("sha256:{}", "a".repeat(63));
    let long = format!("sha256:{}", "a".repeat(65));
    let upper = format!("sha256:{}", "A".repeat(64));
    let other = format!("sha512:{}", "a".repeat(64));
    let dashed = format!("-f{}", "a".repeat(69));
    let dotted = format!("sha256:{}..", "a".repeat(62));
    for bad in [
        "", "sha256:", "abc", &short, &long, &upper, &other, &dashed, &dotted,
    ] {
        assert!(
            matches!(
                parse(&pinned(&[&["I", bad, "1"]])),
                Err(ParseError::BadImageId)
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn the_same_image_twice_is_refused() {
    let id = image_id(7);
    let bytes = pinned(&[&["I", &id, "1"], &["I", &id, "1"]]);
    assert!(matches!(parse(&bytes), Err(ParseError::DuplicateImage)));
}

#[test]
fn more_images_than_the_cap_are_refused() {
    let ids: Vec<String> = (0..=MAX_REMOTE_IMAGES).map(image_id).collect();
    let fields: Vec<[&str; 3]> = ids.iter().map(|id| ["I", id.as_str(), "1"]).collect();
    let rest: Vec<&[&str]> = fields.iter().map(|record| &record[..]).collect();
    assert!(matches!(
        parse(&pinned(&rest)),
        Err(ParseError::TooManyImages)
    ));
    assert!(parse(&pinned(&rest[..MAX_REMOTE_IMAGES])).is_ok());
}

#[test]
fn an_image_size_is_plain_bytes() {
    for bad in ["", "-1", "1e3", "1.5", "+1"] {
        assert!(
            matches!(
                parse(&pinned(&[&["I", &image_id(1), bad]])),
                Err(ParseError::BadNumber)
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn images_and_the_build_cache_come_only_after_the_daemon() {
    let id = image_id(1);
    let (n, row) = row("yarn");
    let n = n.to_string();
    let path = format!("/home/u/{}", row.suffix);
    let cases: Vec<(Vec<u8>, char)> = vec![
        (records(&[&["U", "Linux"], &["I", &id, "1"]]), 'I'),
        (records(&[&["U", "Linux"], &["B", "1MB"]]), 'B'),
        (pinned(&[&["P", HOST, DAEMON]]), 'P'),
        (pinned(&[&["B", "1MB"], &["B", "1MB"]]), 'B'),
        (pinned(&[&["B", "1MB"], &["I", &id, "1"]]), 'I'),
        (pinned(&[&["S", &n]]), 'S'),
        (pinned(&[&["R", &n, &path, "1", "2", "3", "0"]]), 'R'),
        (
            records(&[&["U", "Linux"], &["S", &n], &["P", HOST, DAEMON]]),
            'P',
        ),
    ];
    for (bytes, tag) in cases {
        let result = parse(&bytes);
        assert!(
            matches!(result, Err(ParseError::Unexpected(t)) if t == tag),
            "{tag}: {result:?}"
        );
    }
}

#[test]
fn a_daemon_that_is_not_on_a_plain_local_socket_is_refused() {
    for host in [
        "tcp://10.0.0.1:2375",
        "ssh://user@elsewhere",
        "npipe:////./pipe/docker_engine",
        "unix://run/docker.sock",
        "unix:///run/docker sock",
        "unix:///run/../tmp/docker.sock",
        "unix:///run/./docker.sock",
        "unix:///run/docker.sock;rm",
        "unix:///run/other.sock",
        "unix:///",
    ] {
        let bytes = records(&[&["U", "Linux"], &["P", host, DAEMON]]);
        assert!(
            matches!(parse(&bytes), Err(ParseError::BadDockerPin)),
            "{host:?}"
        );
    }
    let long = "a".repeat(129);
    for daemon in ["", "a b", "x;rm", "-f", &long] {
        let bytes = records(&[&["U", "Linux"], &["P", HOST, daemon]]);
        assert!(
            matches!(parse(&bytes), Err(ParseError::BadDockerPin)),
            "{daemon:?}"
        );
    }
}

#[test]
fn a_build_cache_that_frees_nothing_or_does_not_read_is_not_offered() {
    for text in ["0B", "0B (0%)", "lots", ""] {
        let parsed = parse(&pinned(&[&["B", text]])).unwrap();
        assert!(parsed.items.is_empty(), "{text:?}");
    }
    let long = format!("1{}", "0".repeat(64));
    assert!(matches!(
        parse(&pinned(&[&["B", &long]])),
        Err(ParseError::FieldTooLong)
    ));
}

#[test]
fn a_docker_part_that_could_not_run_says_why_once_after_the_rows() {
    for (word, skipped) in [
        ("docker_down", DockerSkipped::Down),
        ("docker_elsewhere", DockerSkipped::Elsewhere),
    ] {
        let parsed = parse(&records(&[&["U", "Linux"], &["W", word]])).unwrap();
        assert_eq!(parsed.docker_skipped, Some(skipped));
        assert_eq!(parsed.docker, None);
    }
    let (n, _) = row("yarn");
    let n = n.to_string();
    let cases: Vec<(Vec<u8>, char)> = vec![
        (
            records(&[&["U", "Linux"], &["W", "docker_down"], &["P", HOST, DAEMON]]),
            'P',
        ),
        (
            records(&[
                &["U", "Linux"],
                &["W", "docker_down"],
                &["W", "docker_elsewhere"],
            ]),
            'W',
        ),
        (pinned(&[&["W", "docker_down"]]), 'W'),
        (
            records(&[&["U", "Linux"], &["S", &n], &["W", "docker_down"]]),
            'W',
        ),
        (
            records(&[&["U", "Linux"], &["W", "docker_down"], &["S", &n]]),
            'S',
        ),
    ];
    for (bytes, tag) in cases {
        let result = parse(&bytes);
        assert!(
            matches!(result, Err(ParseError::Unexpected(t)) if t == tag),
            "{tag}: {result:?}"
        );
    }
}

#[test]
fn the_scan_keeps_the_daemon_its_images_were_found_on() {
    let output = pinned(&[&["I", &image_id(3), "2048"]]);
    let mut runner =
        |_: &str, _: &[u8], sink: &mut (dyn Write + Send), _: ScriptLimits, _: &AtomicBool| {
            sink.write_all(&output)
                .map_err(herdr_client::Error::ScriptOutput)?;
            Ok(output.len() as u64)
        };
    let scanned = scan_mod::scan_with(
        &mut runner,
        &[] as &[&str],
        Duration::from_secs(30),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(scanned.docker, Some(pin()));
    assert_eq!(scanned.docker_skipped, None);
    assert_eq!(
        scanned.items,
        vec![RemoteItem::Image {
            id: image_id(3),
            kib: 2
        }]
    );
}

/// What the Docker part may run, read from the script text: no force on
/// `image rm`, no `--all` on the prune, and nothing about volumes,
/// containers, networks or the whole system, nor root.
#[test]
fn the_docker_script_runs_only_its_own_commands() {
    let scan = script_mod::scan_body(&table_mod::rows(), 1);
    assert!(scan.contains("docker_scan"));
    for text in [scan.as_str(), docker_mod::REMOVE] {
        for banned in [
            "volume",
            "container",
            "network",
            "system prune",
            "image prune",
            "--all",
            " -a ",
            "--force",
            "sudo",
            "pkexec",
            " rmi ",
        ] {
            assert!(!text.contains(banned), "{banned}");
        }
    }
    assert!(docker_mod::REMOVE.contains("image rm -- \"$2\""));
    assert!(!docker_mod::REMOVE.contains("image rm -f"));
    assert!(docker_mod::REMOVE.contains("builder prune -f"));
}
