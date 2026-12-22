#[cfg(unix)]
use crate::cleanup::docker::{Endpoint, endpoint};
use crate::cleanup::docker::{
    Environment, Image, image_sizes_args, parse_build_cache, parse_containers, parse_image_sizes,
    parse_names, parse_size, parse_volume_sizes,
};
use chrono::{DateTime, Utc};
use std::time::Duration;

// Docker's daemon was not running where these were written: the shapes
// follow Docker's documented formats and are not captured from a daemon.

#[cfg(unix)]
#[test]
fn docker_host_wins_over_the_context_and_only_a_local_socket_is_cleanable() {
    let socket = "unix:///var/run/docker.sock";
    assert_eq!(endpoint(None, socket, None), Endpoint::Local(socket.into()));
    assert_eq!(
        endpoint(Some("tcp://10.0.0.2:2375"), socket, None),
        Endpoint::Remote("tcp://10.0.0.2:2375".into())
    );
    assert_eq!(
        endpoint(Some("ssh://me@build"), socket, None),
        Endpoint::Remote("ssh://me@build".into())
    );
    // An empty DOCKER_HOST is unset.
    assert_eq!(
        endpoint(Some("  "), socket, None),
        Endpoint::Local(socket.into())
    );
    // A relative socket path depends on where the CLI runs.
    assert!(matches!(
        endpoint(None, "unix://docker.sock", None),
        Endpoint::Remote(_)
    ));
    assert!(matches!(endpoint(None, "", None), Endpoint::Remote(_)));
    assert!(matches!(
        endpoint(None, "npipe:////./pipe/docker_engine", None),
        Endpoint::Local(_)
    ));
    assert!(matches!(
        endpoint(None, "npipe:////build/pipe/docker_engine", None),
        Endpoint::Remote(_)
    ));
}

#[cfg(unix)]
#[test]
fn a_socket_elsewhere_may_be_forwarded_so_only_the_known_ones_are_local() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let runtime = temp.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let rootless = format!("unix://{}/docker.sock", runtime.display());
    assert_eq!(
        endpoint(None, &rootless, Some(&runtime)),
        Endpoint::Local(rootless.clone())
    );
    // The same socket is not local without the runtime directory naming it.
    assert!(matches!(
        endpoint(None, &rootless, None),
        Endpoint::Remote(_)
    ));
    // A socket an SSH tunnel forwarded into /tmp.
    let forwarded = format!("unix://{}/docker.sock", temp.path().display());
    assert!(matches!(
        endpoint(None, &forwarded, Some(&runtime)),
        Endpoint::Remote(_)
    ));
    assert!(matches!(
        endpoint(None, "unix:///tmp/docker.sock", Some(&runtime)),
        Endpoint::Remote(_)
    ));
    // Another file name in an allowed directory is not the daemon's.
    assert!(matches!(
        endpoint(None, "unix:///var/run/other.sock", None),
        Endpoint::Remote(_)
    ));
    // A link to the runtime directory is the same place.
    let link = temp.path().join("link");
    std::os::unix::fs::symlink(&runtime, &link).unwrap();
    let linked = format!("unix://{}/docker.sock", link.display());
    assert!(matches!(
        endpoint(None, &linked, Some(&runtime)),
        Endpoint::Local(_)
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn var_run_and_run_are_the_same_socket() {
    // Only where /var/run links to /run, as on current Linux systems.
    if std::fs::canonicalize("/var/run").ok().as_deref() != Some(std::path::Path::new("/run")) {
        return;
    }
    assert_eq!(
        endpoint(None, "unix:///run/docker.sock", None),
        Endpoint::Local("unix:///run/docker.sock".into())
    );
}

#[test]
fn every_command_is_pinned_to_the_resolved_host() {
    let host = "unix:///var/run/docker.sock";
    let pinned = [
        crate::cleanup::docker::version_args(host),
        crate::cleanup::docker::images_args(host),
        crate::cleanup::docker::containers_args(host),
        crate::cleanup::docker::df_args(host),
        crate::cleanup::docker::volumes_args(host),
        crate::cleanup::docker::df_verbose_args(host),
    ];
    for args in pinned {
        assert_eq!(args[..2], ["--host", host], "{args:?}");
    }
    let images = [Image {
        id: "sha256:a".into(),
        size: None,
    }];
    assert_eq!(
        image_sizes_args(host, &images).last().map(String::as_str),
        Some("sha256:a")
    );
}

#[test]
fn sizes_read_as_docker_prints_them() {
    assert_eq!(parse_size("0B"), Some(0));
    assert_eq!(parse_size("512kB"), Some(512_000));
    assert_eq!(parse_size("1.2GB"), Some(1_200_000_000));
    assert_eq!(parse_size("3.4MB (50%)"), Some(3_400_000));
    assert_eq!(parse_size("2TB"), Some(2_000_000_000_000));
    for text in ["", "N/A", "12", "1.2XB", "-1B", "GB"] {
        assert_eq!(parse_size(text), None, "{text:?}");
    }
}

#[test]
fn names_are_kept_once_and_never_as_options() {
    let stdout = "sha256:aa\nsha256:aa\n\n  sha256:bb  \n--force\nbad name\nvol_1.data-x\n";
    assert_eq!(
        parse_names(stdout),
        ["sha256:aa", "sha256:bb", "vol_1.data-x"]
    );
}

#[test]
fn image_sizes_are_matched_by_id() {
    let sizes = parse_image_sizes("sha256:aa\t1234\nsha256:bb\tlots\nnot a line\n");
    assert_eq!(sizes.get("sha256:aa"), Some(&1234));
    assert_eq!(sizes.len(), 1);
}

#[test]
fn stopped_containers_keep_their_name_project_and_age() {
    let now: DateTime<Utc> = "2026-11-20T10:00:00Z".parse().unwrap();
    let stdout = "\
c1\tweb-db-1\tweb\t2026-11-19 17:00:00 +0700 +07
c2\tscratch\t\t2026-11-20 09:00:00 +0000 UTC
c3\tcorrupt\t\tyesterday
-x\tevil\t\t2026-11-20 09:00:00 +0000 UTC
";
    let containers = parse_containers(stdout, now);
    assert_eq!(containers.len(), 3);
    assert_eq!(containers[0].id, "c1");
    assert_eq!(containers[0].name, "web-db-1");
    assert_eq!(containers[0].project.as_deref(), Some("web"));
    assert_eq!(containers[0].age, Some(Duration::from_secs(24 * 3600)));
    assert_eq!(containers[1].project, None);
    assert_eq!(containers[1].age, Some(Duration::from_secs(3600)));
    assert_eq!(containers[2].age, None);
}

#[test]
fn volume_sizes_and_the_builder_cache_come_from_system_df() {
    let verbose = r#"{"Images":[],"Containers":[],"Volumes":[{"Name":"pgdata","Links":0,"Size":"1.5GB","Driver":"local"},{"Name":"nfs","Links":0,"Size":"N/A"}],"BuildCache":[]}"#;
    let sizes = parse_volume_sizes(verbose);
    assert_eq!(sizes.get("pgdata"), Some(&Some(1_500_000_000)));
    assert_eq!(sizes.get("nfs"), Some(&None));
    assert!(parse_volume_sizes("not json").is_empty());

    let df = r#"{"Active":"2","Reclaimable":"1.2GB (80%)","Size":"1.5GB","TotalCount":"5","Type":"Images"}
{"Active":"0","Reclaimable":"0B","Size":"0B","TotalCount":"1","Type":"Containers"}
{"Active":"0","Reclaimable":"812.3MB","Size":"900MB","TotalCount":"40","Type":"Build Cache"}
"#;
    assert_eq!(parse_build_cache(df), Some(812_300_000));
    assert_eq!(parse_build_cache(""), None);
}

#[test]
fn a_missing_cli_or_a_remote_host_is_a_state_not_an_error() {
    let now = Utc::now();
    let missing = std::ffi::OsStr::new("/nonexistent/ofa-test/docker");
    assert!(matches!(
        crate::cleanup::docker::scan_with(missing, Environment::default(), now, &|| false).unwrap(),
        crate::cleanup::docker::Docker::Unavailable(
            crate::cleanup::docker::Unavailable::NotInstalled
        )
    ));
    // A remote DOCKER_HOST is reported without running anything.
    assert!(matches!(
        crate::cleanup::docker::scan_with(
            missing,
            Environment {
                docker_host: Some("tcp://10.0.0.2:2375"),
                runtime_dir: None,
            },
            now,
            &|| false,
        )
            .unwrap(),
        crate::cleanup::docker::Docker::Remote { host } if host == "tcp://10.0.0.2:2375"
    ));
}

/// The one running container the fake daemon lists.
#[cfg(unix)]
const RUNNING_ID: &str = "abababababababababababababababababababababababababababababababab";

/// A stand-in Docker CLI answering each listing with canned output.
#[cfg(unix)]
fn fake_docker(dir: &std::path::Path, daemon: bool, running_fails: bool) -> std::path::PathBuf {
    let path = dir.join("docker");
    let daemon = if daemon { "29.0.0" } else { "" };
    let running = RUNNING_ID;
    let running_fails = if running_fails { "exit 1" } else { ":" };
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = context ]; then echo unix:///var/run/docker.sock; exit 0; fi
case "$3 $4 $5" in
  "version"*)
    if [ -z "{daemon}" ]; then echo 'Cannot connect to the Docker daemon' >&2; exit 1; fi
    echo {daemon} ;;
  "image ls"*) printf 'sha256:aa\nsha256:bb\n' ;;
  "image inspect"*) printf 'sha256:aa\t100\nsha256:bb\t200\n' ;;
  "container ls"*)
    case "$*" in
      *status=running*) {running_fails}; printf '%s\tweb-app-1\t"web"\t"/w/web"\t""\t""\t""\n' {running} ;;
      *) printf 'c1\tweb-db-1\tweb\t2026-11-19 10:00:00 +0000 UTC\n' ;;
    esac ;;
  "container inspect"*) printf '%s\ttrue\t2026-11-19T10:00:00Z\t42\tfalse\tno\tbridge\tfalse\tfalse\tfalse\n' {running} ;;
  "system df --verbose") echo '{{"Volumes":[{{"Name":"pgdata","Links":0,"Size":"1GB"}}]}}' ;;
  "system df"*) echo '{{"Type":"Build Cache","Reclaimable":"5MB","Size":"6MB"}}' ;;
  "volume ls"*) echo pgdata ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#
    );
    crate::test_executable::write(&path, script, 0o700).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn a_daemon_that_does_not_answer_is_not_responding() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path(), false, false);
    let found = crate::cleanup::docker::scan_with(
        docker.as_os_str(),
        Environment::default(),
        Utc::now(),
        &|| false,
    )
    .unwrap();
    assert!(
        matches!(
            &found,
            crate::cleanup::docker::Docker::Unavailable(crate::cleanup::docker::Unavailable::NotResponding(why))
                if why.contains("Cannot connect")
        ),
        "{found:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_local_daemon_lists_every_kind_by_id_with_sizes() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path(), true, false);
    let now: DateTime<Utc> = "2026-11-20T10:00:00Z".parse().unwrap();
    let found =
        crate::cleanup::docker::scan_with(docker.as_os_str(), Environment::default(), now, &|| {
            false
        })
        .unwrap();
    let crate::cleanup::docker::Docker::Local { host, items } = found else {
        panic!("{found:?}");
    };
    assert_eq!(host, "unix:///var/run/docker.sock");
    assert!(items.failed.is_empty(), "{:?}", items.failed);
    assert_eq!(
        items.images,
        [
            Image {
                id: "sha256:aa".into(),
                size: Some(100)
            },
            Image {
                id: "sha256:bb".into(),
                size: Some(200)
            },
        ]
    );
    assert_eq!(items.containers.len(), 1);
    assert_eq!(
        items.containers[0].age,
        Some(Duration::from_secs(24 * 3600))
    );
    // Linux only: the running listing, grouped and inspected.
    #[cfg(target_os = "linux")]
    {
        assert_eq!(items.running.len(), 1, "{:?}", items.running);
        let unit = &items.running[0];
        assert_eq!(unit.project.as_deref(), Some("web"));
        assert_eq!(unit.working_dir.as_deref(), Some("/w/web"));
        assert_eq!(unit.containers[0].id, RUNNING_ID);
        assert_eq!(unit.containers[0].name, "web-app-1");
        assert_eq!(unit.containers[0].pid, 42);
    }
    #[cfg(not(target_os = "linux"))]
    assert!(items.running.is_empty());
    assert_eq!(items.build_cache, Some(5_000_000));
    assert_eq!(items.volumes.len(), 1);
    assert_eq!(items.volumes[0].name, "pgdata");
    assert_eq!(items.volumes[0].size, Some(1_000_000_000));
    assert!(matches!(
        crate::cleanup::docker::scan_with(docker.as_os_str(), Environment::default(), now, &|| {
            true
        }),
        Err(crate::cleanup::Error::Cancelled)
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn a_failed_running_listing_leaves_the_other_lists() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path(), true, true);
    let found = crate::cleanup::docker::scan_with(
        docker.as_os_str(),
        Environment::default(),
        Utc::now(),
        &|| false,
    )
    .unwrap();
    let crate::cleanup::docker::Docker::Local { items, .. } = found else {
        panic!("{found:?}");
    };
    assert!(items.running.is_empty());
    assert_eq!(items.failed.len(), 1, "{:?}", items.failed);
    assert!(matches!(
        &items.failed[0],
        crate::cleanup::Error::Failed { operation, .. } if *operation == "list running containers"
    ));
    assert_eq!(items.images.len(), 2);
    assert_eq!(items.containers.len(), 1);
    assert_eq!(items.volumes.len(), 1);
}
