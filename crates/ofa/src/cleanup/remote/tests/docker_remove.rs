//! The removal's Docker functions, run by `/bin/sh` against the fake
//! `docker`: they touch only the image ids they are given, only while
//! each is still in the daemon's dangling list and untagged, only while
//! the daemon is the one the scan saw, and say honestly why not.
use super::docker_fake::{Fake, Sandbox, image_id, results};
use std::fs;

fn touched(sandbox: &Sandbox) -> bool {
    sandbox
        .log()
        .iter()
        .any(|line| line.contains(" rm ") || line.contains("prune"))
}

#[test]
fn removal_removes_the_dangling_image_it_was_given_and_prunes_the_build_cache() {
    let sandbox = Sandbox::new();
    let pin = sandbox.pin();
    let id = image_id(1);
    // Another image became dangling since the scan: it is never touched.
    let dangling = [id.clone(), image_id(9)];
    sandbox.fake(&Fake {
        context: &pin.host,
        images: &dangling,
        ..Fake::default()
    });
    // `Total reclaimed space: 1MB` is what was freed, not the scan's 7 KiB.
    assert_eq!(
        sandbox.remove(&pin, &id),
        results(("done", "4"), ("done", "977"))
    );
    let log = sandbox.log();
    let removed: Vec<&String> = log.iter().filter(|line| line.contains(" rm ")).collect();
    assert_eq!(removed, [&format!("--host {} image rm -- {id}", pin.host)]);
    assert!(log.contains(&format!("--host {} builder prune -f", pin.host)));
    let listed = log.iter().filter(|line| line.contains("image ls")).count();
    assert_eq!(listed, 1, "the dangling list is read once per batch");
    sandbox.assert_allowed(&pin.host);
}

#[test]
fn the_prune_runs_with_an_empty_docker_config_it_then_removes() {
    let sandbox = Sandbox::new();
    let pin = sandbox.pin();
    sandbox.fake(&Fake {
        context: &pin.host,
        ..Fake::default()
    });
    sandbox.remove(&pin, &image_id(1));
    let seen = fs::read_to_string(&sandbox.config_log).unwrap();
    let (dir, entries) = seen.trim().split_once(' ').unwrap();
    assert!(dir.starts_with('/'), "{seen}");
    assert_eq!(entries, "0", "a buildx alias in a config could redirect it");
    assert!(!std::path::Path::new(dir).exists(), "{dir} was left behind");
    sandbox.assert_allowed(&pin.host);
}

#[test]
fn a_prune_that_does_not_say_what_it_freed_reports_the_scan_s_count() {
    for said in [
        "",
        "Total reclaimed space: lots",
        "Total reclaimed space: 1.5PB",
    ] {
        let sandbox = Sandbox::new();
        let pin = sandbox.pin();
        sandbox.fake(&Fake {
            context: &pin.host,
            pruned: said,
            ..Fake::default()
        });
        let found = sandbox.remove(&pin, &image_id(1));
        assert_eq!(found[1], ("1".into(), "done".into(), "7".into()), "{said}");
    }
}

#[test]
fn removal_on_another_daemon_or_endpoint_touches_nothing() {
    let sandbox = Sandbox::new();
    let pin = sandbox.pin();
    for (context, daemon) in [
        ("tcp://10.0.0.1:2375", super::docker_fake::DAEMON),
        // Also this device's own, but not the socket the scan saw.
        ("unix:///var/run/docker.sock", super::docker_fake::DAEMON),
        (pin.host.as_str(), "OTHER:DAEMON"),
    ] {
        sandbox.fake(&Fake {
            context,
            daemon,
            images: &[image_id(1)],
            ..Fake::default()
        });
        assert_eq!(
            sandbox.remove(&pin, &image_id(1)),
            results(("endpoint", "0"), ("endpoint", "0")),
            "{context} {daemon}"
        );
        assert!(!touched(&sandbox), "{:?}", sandbox.log());
    }
    sandbox.assert_allowed(&pin.host);
}

/// The same endpoint text no longer names this device's own socket: the
/// rootless socket's runtime dir is not the session's any more.
#[test]
fn removal_refuses_an_endpoint_that_is_no_longer_the_device_s_own() {
    let sandbox = Sandbox::new();
    let pin = sandbox.pin();
    sandbox.fake(&Fake {
        context: &pin.host,
        images: &[image_id(1)],
        ..Fake::default()
    });
    assert_eq!(
        sandbox.remove_with(&pin, &image_id(1), "unset XDG_RUNTIME_DIR\n"),
        results(("endpoint", "0"), ("endpoint", "0"))
    );
    assert!(!touched(&sandbox));
}

#[test]
fn the_item_functions_refuse_without_a_pinned_daemon() {
    let sandbox = Sandbox::new();
    sandbox.fake(&Fake::default());
    let found = sandbox.run_removal(
        "",
        &format!(
            "remove_image 0 {} 4 || :\nprune_build_cache 1 7 || :\n",
            image_id(1)
        ),
    );
    assert_eq!(found, results(("endpoint", "0"), ("endpoint", "0")));
    assert!(sandbox.log().is_empty());
}

#[test]
fn an_image_no_longer_dangling_tagged_or_gone_is_skipped() {
    let id = image_id(1);
    let listed = [id.clone()];
    let cases: [(&[String], &str, &str, &str); 4] = [
        // Not in the daemon's dangling list any more.
        (&[], "0", "", "changed"),
        (&listed, "1", "", "changed"),
        (&listed, "", "Error: No such image: x", "gone"),
        (&listed, "", "Cannot connect to the Docker daemon", "failed"),
    ];
    for (images, tags, tags_error, why) in cases {
        let sandbox = Sandbox::new();
        let pin = sandbox.pin();
        sandbox.fake(&Fake {
            context: &pin.host,
            images,
            tags,
            tags_error,
            ..Fake::default()
        });
        let found = sandbox.remove(&pin, &id);
        assert_eq!(found[0], ("0".into(), why.into(), "0".into()), "{why}");
        assert!(!sandbox.log().iter().any(|line| line.contains("image rm")));
        sandbox.assert_allowed(&pin.host);
    }
}

#[test]
fn image_rm_is_never_forced_and_its_failure_is_reported_as_it_is() {
    let id = image_id(1);
    let listed = [id.clone()];
    for (error, why) in [
        (
            "Error response from daemon: conflict: unable to remove repository reference (must force) - container 1a2b is using its referenced image",
            "in_use",
        ),
        ("Error response from daemon: No such image: x", "gone"),
        ("Cannot connect to the Docker daemon at unix:///x", "failed"),
    ] {
        let sandbox = Sandbox::new();
        let pin = sandbox.pin();
        sandbox.fake(&Fake {
            context: &pin.host,
            images: &listed,
            rm_error: error,
            ..Fake::default()
        });
        let found = sandbox.remove(&pin, &id);
        assert_eq!(found[0], ("0".into(), why.into(), "0".into()), "{error}");
        for line in sandbox
            .log()
            .iter()
            .filter(|line| line.contains("image rm"))
        {
            assert!(
                !line
                    .split(' ')
                    .any(|word| word == "-f" || word == "--force"),
                "{line}"
            );
        }
        sandbox.assert_allowed(&pin.host);
    }
}

#[test]
fn removal_refuses_an_id_that_is_not_an_image_id() {
    let sandbox = Sandbox::new();
    let pin = sandbox.pin();
    sandbox.fake(&Fake {
        context: &pin.host,
        ..Fake::default()
    });
    for bad in ["-f", "sha256:abc", "ubuntu:latest"] {
        let found = sandbox.remove(&pin, bad);
        assert_eq!(found[0], ("0".into(), "failed".into(), "0".into()), "{bad}");
    }
    assert!(
        !sandbox
            .log()
            .iter()
            .any(|line| line.contains("image inspect") || line.contains("image rm"))
    );
    sandbox.assert_allowed(&pin.host);
}
