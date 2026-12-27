//! The scan's Docker part, run by `/bin/sh` against the fake `docker`: it
//! finds the device's own daemon and nothing else, and whatever Docker
//! does, the dev caches are still offered.
use super::docker_fake::{DAEMON, Fake, Sandbox, image_id, socket};
use super::*;
use docker_mod::{DockerPin, DockerSkipped};
use herdr_client::shell_quote;
use parse_mod::Parser;
use std::{fs, os::unix::fs::symlink, time::Duration};

fn images(parsed: &parse_mod::Parsed) -> usize {
    parsed
        .items
        .iter()
        .filter(|item| matches!(item, RemoteItem::Image { .. }))
        .count()
}

fn has_yarn(parsed: &parse_mod::Parsed) -> bool {
    parsed
        .items
        .iter()
        .any(|item| matches!(item, RemoteItem::DevCache { row: "yarn", .. }))
}

fn docker_host(host: &str) -> String {
    format!("DOCKER_HOST={}\nexport DOCKER_HOST\n", shell_quote(host))
}

#[test]
fn the_scan_offers_the_dangling_images_and_build_cache_of_the_device_s_own_daemon() {
    let sandbox = Sandbox::new();
    let host = sandbox.rootless();
    let found = [image_id(1), image_id(2)];
    sandbox.fake(&Fake {
        context: &host,
        images: &found,
        ..Fake::default()
    });
    let (_, parsed) = sandbox.scan("", 200);
    assert_eq!(
        parsed.docker,
        Some(DockerPin {
            daemon: DAEMON.to_owned(),
            host: host.clone(),
        })
    );
    assert_eq!(
        parsed.items,
        vec![
            RemoteItem::Image {
                id: found[0].clone(),
                kib: 4
            },
            RemoteItem::Image {
                id: found[1].clone(),
                kib: 4
            },
            RemoteItem::BuildCache { kib: 2442 },
        ]
    );
    sandbox.assert_allowed(&host);
}

#[test]
fn docker_host_wins_over_the_context() {
    let sandbox = Sandbox::new();
    sandbox.fake(&Fake {
        context: "tcp://10.0.0.1:2375",
        ..Fake::default()
    });
    let host = sandbox.rootless();
    let (_, parsed) = sandbox.scan(&docker_host(&host), 200);
    assert_eq!(parsed.docker.map(|pin| pin.host), Some(host.clone()));
    assert!(!sandbox.log().iter().any(|line| line.starts_with("context")));
    sandbox.assert_allowed(&host);
}

/// A folder on the way may be a link: the socket's folder is compared
/// where it resolves to.
#[test]
fn a_socket_reached_through_a_linked_folder_counts_as_the_device_s_own() {
    let sandbox = Sandbox::new();
    let linked = sandbox.root.join("linked-run");
    symlink(&sandbox.runtime, &linked).unwrap();
    let host = format!("unix://{}/docker.sock", linked.display());
    sandbox.fake(&Fake::default());
    let (_, parsed) = sandbox.scan(&docker_host(&host), 200);
    assert_eq!(parsed.docker.map(|pin| pin.host), Some(host.clone()));
    sandbox.assert_allowed(&host);
    // The system socket through a link to `/run`, where this machine has one.
    let system = std::path::Path::new("/run/docker.sock");
    let is_socket = fs::symlink_metadata(system)
        .is_ok_and(|meta| std::os::unix::fs::FileTypeExt::is_socket(&meta.file_type()));
    if is_socket {
        let to_run = sandbox.root.join("to-run");
        symlink("/run", &to_run).unwrap();
        let host = format!("unix://{}/docker.sock", to_run.display());
        let (_, parsed) = sandbox.scan(&docker_host(&host), 200);
        assert_eq!(parsed.docker.map(|pin| pin.host), Some(host));
    }
}

#[test]
fn a_linked_or_missing_socket_is_not_the_device_s_own() {
    let sandbox = Sandbox::new();
    let other = sandbox.root.join("other");
    fs::create_dir_all(&other).unwrap();
    socket(&other.join("real.sock"));
    // XDG_RUNTIME_DIR names a folder whose docker.sock is a link.
    let linking = sandbox.root.join("linking");
    fs::create_dir_all(&linking).unwrap();
    symlink(other.join("real.sock"), linking.join("docker.sock")).unwrap();
    // And one whose docker.sock is a plain file.
    let plain = sandbox.root.join("plain");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join("docker.sock"), b"").unwrap();
    sandbox.fake(&Fake::default());
    for dir in [&linking, &plain] {
        let env = format!(
            "XDG_RUNTIME_DIR={dir}\nexport XDG_RUNTIME_DIR\n{}",
            docker_host(&format!("unix://{}/docker.sock", dir.display())),
            dir = shell_quote(&dir.to_string_lossy()),
        );
        let (_, parsed) = sandbox.scan(&env, 200);
        assert_eq!(parsed.docker, None, "{}", dir.display());
        assert_eq!(parsed.docker_skipped, Some(DockerSkipped::Elsewhere));
    }
    assert!(sandbox.log().is_empty(), "{:?}", sandbox.log());
}

#[test]
fn a_daemon_elsewhere_is_never_scanned() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.home.join(".docker/run")).unwrap();
    socket(&sandbox.home.join(".docker/run/docker.sock"));
    // A Docker Desktop style socket under the home folder is not proof
    // of a daemon on this device either.
    let desktop = format!("unix://{}/.docker/run/docker.sock", sandbox.home.display());
    sandbox.fake(&Fake::default());
    for host in [
        "tcp://10.0.0.1:2375",
        "ssh://user@other",
        "unix:///tmp/docker.sock",
        &desktop,
    ] {
        let (_, parsed) = sandbox.scan(&docker_host(host), 200);
        assert_eq!(parsed.docker, None, "{host}");
        assert_eq!(parsed.docker_skipped, Some(DockerSkipped::Elsewhere));
    }
    assert!(sandbox.log().is_empty(), "{:?}", sandbox.log());
}

#[test]
fn no_endpoint_or_a_failing_docker_is_down_and_leaves_the_dev_caches() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.home.join(".cache/yarn")).unwrap();
    sandbox.fake(&Fake::default());
    let (_, parsed) = sandbox.scan("", 200);
    assert_eq!(parsed.docker_skipped, Some(DockerSkipped::Down));
    assert!(has_yarn(&parsed));
    sandbox.assert_allowed(&sandbox.rootless());
    tool(&sandbox.bin, "docker", "exit 1");
    let (_, parsed) = sandbox.scan("", 200);
    assert_eq!(parsed.docker, None);
    assert_eq!(parsed.docker_skipped, Some(DockerSkipped::Down));
    assert!(has_yarn(&parsed));
}

/// A daemon that hangs is stopped by the budget, not by the scan's
/// deadline, so the rest of the scan still comes back.
#[test]
fn a_hung_daemon_is_down_and_leaves_the_dev_caches() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.home.join(".cache/yarn")).unwrap();
    let host = sandbox.rootless();
    assert!(!docker_mod::ENDPOINT.contains("${docker_budget"));
    assert!(!docker_mod::ENDPOINT.contains("${docker_change_budget"));
    sandbox.fake(&Fake {
        context: &host,
        hang: " info ",
        ..Fake::default()
    });
    let started = std::time::Instant::now();
    // The budget is fixed in the script; the device's environment cannot
    // stretch it.
    let parsed = sandbox.scan_budget(2);
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(parsed.docker_skipped, Some(DockerSkipped::Down));
    assert!(has_yarn(&parsed));
    sandbox.assert_allowed(&host);
}

#[test]
fn no_docker_at_all_is_no_docker_part() {
    let sandbox = Sandbox::new();
    // A PATH of the fakes and the few system tools the scan uses, so this
    // machine's own `docker` cannot be found.
    let system = sandbox.root.join("system");
    fs::create_dir_all(&system).unwrap();
    for name in ["awk", "df", "du", "grep", "sleep", "stat"] {
        let found = ["/usr/bin", "/bin"]
            .iter()
            .map(|dir| std::path::Path::new(dir).join(name))
            .find(|path| path.exists())
            .unwrap();
        symlink(found, system.join(name)).unwrap();
    }
    let script = format!(
        "{}PATH={}:{}\nexport PATH\n{}",
        sandbox.prefix(""),
        shell_quote(&sandbox.bin.to_string_lossy()),
        shell_quote(&system.to_string_lossy()),
        script_mod::scan_body(&table_mod::rows(), 1),
    );
    fs::remove_file(sandbox.bin.join("docker")).unwrap();
    fs::create_dir_all(sandbox.home.join(".cache/yarn")).unwrap();
    let mut raw = Vec::new();
    run_bounded(&script, &[], &mut raw, Duration::from_secs(10));
    let rows = table_mod::rows();
    let mut parser = Parser::new(&rows, 1024 * 1024);
    std::io::Write::write_all(&mut parser, &raw).unwrap();
    let parsed = parser.finish().unwrap();
    assert_eq!(parsed.docker, None);
    assert_eq!(parsed.docker_skipped, None);
    assert!(has_yarn(&parsed));
}

/// What the script lets through, the parser takes: a repeated id, an odd
/// spelling of the socket, a long daemon id, a long size text or a size
/// past 19 digits never fail the scan, so the dev caches are still offered.
#[test]
fn what_docker_prints_oddly_never_fails_the_whole_scan() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.home.join(".cache/yarn")).unwrap();
    let host = sandbox.rootless();
    let twice = [image_id(1), image_id(1)];
    let long_text = format!("1{}B", "0".repeat(70));
    sandbox.fake(&Fake {
        context: &host,
        images: &twice,
        reclaimable: &long_text,
        ..Fake::default()
    });
    let (_, parsed) = sandbox.scan("", 200);
    assert_eq!(images(&parsed), 1);
    assert!(
        !parsed
            .items
            .iter()
            .any(|item| matches!(item, RemoteItem::BuildCache { .. }))
    );
    sandbox.assert_allowed(&host);
    let huge = "9".repeat(20);
    sandbox.fake(&Fake {
        context: &host,
        images: &twice,
        size: &huge,
        ..Fake::default()
    });
    let (_, parsed) = sandbox.scan("", 200);
    assert_eq!(images(&parsed), 0);
    assert!(has_yarn(&parsed));
    let runtime = sandbox.runtime.display().to_string();
    for odd in [
        format!("unix://{runtime}//docker.sock"),
        format!("unix://{runtime}/./docker.sock"),
        format!("unix://{runtime}/../run/docker.sock"),
        "unix:///var/run//docker.sock".to_owned(),
    ] {
        sandbox.fake(&Fake {
            context: &odd,
            ..Fake::default()
        });
        let (_, parsed) = sandbox.scan("", 200);
        assert_eq!(
            parsed.docker_skipped,
            Some(DockerSkipped::Elsewhere),
            "{odd}"
        );
        assert!(has_yarn(&parsed));
    }
    let long = "a".repeat(129);
    sandbox.fake(&Fake {
        context: &host,
        daemon: &long,
        ..Fake::default()
    });
    let (_, parsed) = sandbox.scan("", 200);
    assert_eq!(parsed.docker_skipped, Some(DockerSkipped::Down));
    assert!(has_yarn(&parsed));
}

#[test]
fn the_scan_lists_at_most_its_cap_of_images() {
    let sandbox = Sandbox::new();
    let host = sandbox.rootless();
    let found: Vec<String> = (1..=3).map(image_id).collect();
    sandbox.fake(&Fake {
        context: &host,
        images: &found,
        ..Fake::default()
    });
    let (_, parsed) = sandbox.scan("", 2);
    assert_eq!(images(&parsed), 2);
    sandbox.assert_allowed(&host);
}

#[test]
fn a_slow_docker_within_its_budget_is_kept_alive_by_heartbeats() {
    let sandbox = Sandbox::new();
    let host = sandbox.rootless();
    let found = [image_id(1)];
    sandbox.fake(&Fake {
        context: &host,
        images: &found,
        slow: 3,
        ..Fake::default()
    });
    let (raw, parsed) = sandbox.scan_idle("", 200, Duration::from_secs(2));
    assert!(raw.windows(3).any(|w| w == b"\0H\0"));
    assert_eq!(images(&parsed), 1);
    sandbox.assert_allowed(&host);
}
