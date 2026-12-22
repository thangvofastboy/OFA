//! One `system df` per scan: the verbose one that sizes volumes also gives
//! the builder cache. Docker's daemon was not running where these were
//! written; the record fields follow the Docker CLI's `buildCacheContext`.
#![cfg_attr(not(unix), allow(unused_imports))]
use crate::cleanup::docker::{Docker, Environment, parse_verbose_build_cache};
use chrono::Utc;

#[test]
fn the_verbose_builder_cache_counts_what_is_neither_in_use_nor_shared() {
    let verbose = r#"{"Images":[],"Containers":[],"Volumes":[],"BuildCache":[
        {"ID":"a","CacheType":"regular","Size":"1.5GB","InUse":"false","Shared":"false"},
        {"ID":"b*","CacheType":"regular","Size":"700MB","InUse":"true","Shared":"false"},
        {"ID":"c","CacheType":"regular","Size":"300MB","InUse":"false","Shared":"true"},
        {"ID":"d","CacheType":"source.local","Size":"2.5MB","InUse":false,"Shared":false}
    ]}"#;
    assert_eq!(parse_verbose_build_cache(verbose), Some(1_502_500_000));
    assert_eq!(
        parse_verbose_build_cache(r#"{"Volumes":[],"BuildCache":[]}"#),
        Some(0)
    );
    // No records list, or a size that does not read: ask the plain listing.
    assert_eq!(parse_verbose_build_cache(r#"{"Volumes":[]}"#), None);
    assert_eq!(
        parse_verbose_build_cache(r#"{"BuildCache":[{"Size":"lots","InUse":"false"}]}"#),
        None
    );
    assert_eq!(parse_verbose_build_cache("not json"), None);
}

/// A stand-in Docker CLI that logs each `system df` it runs to `log`; its
/// verbose listing carries the builder cache when `records` is set.
#[cfg(unix)]
fn logging_docker(dir: &std::path::Path, records: bool) -> std::path::PathBuf {
    let path = dir.join("docker");
    let log = dir.join("df.log");
    let cache = if records {
        r#","BuildCache":[{"ID":"x","Size":"4MB","InUse":"false","Shared":"false"}]"#
    } else {
        ""
    };
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = context ]; then echo unix:///var/run/docker.sock; exit 0; fi
case "$3 $4 $5" in
  "version"*) echo 29.0.0 ;;
  "image ls"*) ;;
  "container ls"*) ;;
  "container inspect"*) echo "unexpected inspect" >&2; exit 2 ;;
  "system df --verbose") echo verbose >> '{log}'
    echo '{{"Volumes":[{{"Name":"pgdata","Links":0,"Size":"1GB"}}]{cache}}}' ;;
  "system df"*) echo plain >> '{log}'
    echo '{{"Type":"Build Cache","Reclaimable":"5MB","Size":"6MB"}}' ;;
  "volume ls"*) echo pgdata ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#,
        log = log.display()
    );
    crate::test_executable::write(&path, script, 0o700).unwrap();
    path
}

#[cfg(unix)]
fn scan(records: bool) -> (Option<u64>, Option<u64>, String) {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = logging_docker(temp.path(), records);
    let found = crate::cleanup::docker::scan_with(
        docker.as_os_str(),
        Environment::default(),
        Utc::now(),
        &|| false,
    )
    .unwrap();
    let Docker::Local { items, .. } = found else {
        panic!("{found:?}");
    };
    assert!(items.failed.is_empty(), "{:?}", items.failed);
    let log = std::fs::read_to_string(temp.path().join("df.log")).unwrap();
    (items.build_cache, items.volumes[0].size, log)
}

#[cfg(unix)]
#[test]
fn unused_volumes_need_only_the_verbose_system_df() {
    let (build_cache, volume, log) = scan(true);
    assert_eq!(log, "verbose\n");
    assert_eq!(build_cache, Some(4_000_000));
    assert_eq!(volume, Some(1_000_000_000));
}

#[cfg(unix)]
#[test]
fn a_verbose_listing_without_records_falls_back_to_the_plain_one() {
    let (build_cache, volume, log) = scan(false);
    assert_eq!(log, "verbose\nplain\n");
    assert_eq!(build_cache, Some(5_000_000));
    assert_eq!(volume, Some(1_000_000_000));
}
