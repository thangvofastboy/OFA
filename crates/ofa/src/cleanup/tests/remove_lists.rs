//! A Docker removal lists dangling images, stopped containers and unused
//! volumes once, not once per item, and checks each image's tags just
//! before removing it.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]
use crate::cleanup::{
    Report,
    caches::Caches,
    docker::{Container, Docker, DockerItems, Environment, Image, Volume, parse_names},
    remove::{Changed, RELIST, Reason, Selection, Tools, listed, remove_with},
    worktrees::Worktrees,
};
use crate::pull_request::PullRequest;
use std::{collections::HashSet, path::Path, sync::atomic::AtomicBool, time::Instant};

const HOST: &str = "unix:///var/run/docker.sock";

#[test]
fn names_are_kept_once_in_order_however_many_repeat() {
    let listing: String = (0..3000)
        .map(|index| format!("v{}\n", index % 1000))
        .collect();
    let names = parse_names(&listing);
    assert_eq!(names.len(), 1000);
    assert_eq!(names[..3], ["v0", "v1", "v2"]);
}

#[test]
fn a_listing_is_read_again_only_once_it_is_old() {
    let start = Instant::now();
    let mut cache = None;
    let names = |names: &[&str]| -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    };
    assert!(listed(&mut cache, "a", start, || Ok(names(&["a"]))).unwrap());
    let soon = start + RELIST / 2;
    assert!(listed(&mut cache, "a", soon, || panic!("listed again too soon")).unwrap());
    assert!(!listed(&mut cache, "b", soon, || panic!("listed again too soon")).unwrap());
    let later = start + RELIST;
    assert!(!listed(&mut cache, "a", later, || Ok(names(&["b"]))).unwrap());
    assert!(listed(&mut cache, "b", later, || panic!("listed again too soon")).unwrap());
}

/// A stand-in Docker CLI that logs every call; every container is stopped,
/// every volume unused, every image dangling when listed, and only
/// `sha256:tagged` has a tag by the time it is checked.
#[cfg(unix)]
fn fake_docker(dir: &Path, containers: usize, volumes: usize) -> std::path::PathBuf {
    let path = dir.join("docker");
    let dir = dir.display();
    let script = format!(
        r#"#!/bin/sh
echo "$*" >> "{dir}/log"
if [ "$1" = context ]; then echo {HOST}; exit 0; fi
case "$3 $4" in
  "image ls") printf 'sha256:aa\nsha256:tagged\nsha256:bb\n' ;;
  "container ls") i=0; while [ $i -lt {containers} ]; do printf 'c%s\tn%s\t\t2026-11-19 10:00:00 +0000 UTC\n' $i $i; i=$((i+1)); done ;;
  "volume ls") i=0; while [ $i -lt {volumes} ]; do echo v$i; i=$((i+1)); done ;;
  "image inspect") if [ "$7" = sha256:tagged ]; then echo 1; else echo 0; fi ;;
  "image rm"|"container rm"|"volume rm") ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#
    );
    crate::test_executable::write(&path, script, 0o700).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn each_kind_is_listed_once_and_each_image_checked_just_before() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let (containers, volumes) = (40, 40);
    let docker = fake_docker(temp.path(), containers, volumes);
    let items = DockerItems {
        containers: (0..containers)
            .map(|index| Container {
                age: None,
                id: format!("c{index}"),
                name: format!("n{index}"),
                project: None,
            })
            .collect(),
        images: ["sha256:aa", "sha256:tagged", "sha256:bb"]
            .into_iter()
            .map(|id| Image {
                id: id.into(),
                size: Some(1),
            })
            .collect(),
        volumes: (0..volumes)
            .map(|index| Volume {
                name: format!("v{index}"),
                size: Some(1),
            })
            .collect(),
        ..DockerItems::default()
    };
    let report = Report {
        caches: Caches::default(),
        docker: Docker::Local {
            host: HOST.into(),
            items,
        },
        home: Default::default(),
        system: Default::default(),
        worktrees: Worktrees::default(),
    };
    let selection = Selection::new(
        report.items(),
        &crate::sidebar::layout_tests::snapshot(0),
        |_| None::<&PullRequest>,
    );
    let tools = Tools {
        docker: docker.as_os_str(),
        environment: Environment::default(),
        system: super::remove::no_system(),
    };
    let outcome = remove_with(selection, tools, &AtomicBool::new(false), |_| {});

    assert_eq!(outcome.done.len(), containers + volumes + 2);
    assert!(matches!(
        outcome.skipped[..],
        [ref only] if matches!(only.reason, Reason::Changed(Changed::NoLongerDangling))
    ));
    let log = std::fs::read_to_string(temp.path().join("log")).unwrap();
    let calls: Vec<&str> = log.lines().collect();
    let count = |what: &str| calls.iter().filter(|call| call.contains(what)).count();
    assert_eq!(count(" container ls "), 1, "{calls:?}");
    assert_eq!(count(" volume ls "), 1, "{calls:?}");
    assert_eq!(count(" image ls "), 1, "{calls:?}");
    // Each image's tags are read right before it goes, and a tagged one stays.
    for id in ["sha256:aa", "sha256:bb"] {
        let removal = calls
            .iter()
            .position(|call| call.ends_with(&format!("image rm {id}")))
            .unwrap();
        assert!(
            calls[removal - 1].ends_with(&format!("{{{{len .RepoTags}}}} {id}")),
            "{calls:?}"
        );
    }
    assert!(!calls.iter().any(|call| call.ends_with("rm sha256:tagged")));
}
