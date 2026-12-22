//! The scan judges running units only for this machine's daemon, and saves
//! their samples only when not cancelled.
use super::*;
use crate::cleanup::{
    docker::{
        Docker, DockerItems, Unavailable,
        running::{Paths, RunningPolicy},
    },
    scan::judged,
};

fn paths(dir: &Path) -> Paths {
    Paths {
        samples: Some(dir.join("samples.json")),
        ..Paths::default()
    }
}

fn local() -> Docker {
    Docker::Local {
        host: "unix:///var/run/docker.sock".into(),
        items: DockerItems {
            listed: Some(Vec::new()),
            ..DockerItems::default()
        },
    }
}

#[test]
fn only_a_local_daemon_is_judged_and_a_cancel_saves_nothing() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let paths = paths(temp.path());
    let saved = paths.samples.clone().unwrap();
    let policy = RunningPolicy::default();
    let now = "2026-12-22T00:00:00Z".parse().unwrap();
    let unavailable = Docker::Unavailable(Unavailable::NotInstalled);
    judged(Ok(unavailable), &policy, &paths, now, || false).unwrap();
    assert!(!saved.exists());
    judged(Ok(local()), &policy, &paths, now, || true).unwrap();
    assert!(!saved.exists());
    judged(Ok(local()), &policy, &paths, now, || false).unwrap();
    assert!(saved.exists());
    // A failed Docker scan passes its error through.
    assert!(matches!(
        judged(Err(Error::Cancelled), &policy, &paths, now, || false),
        Err(Error::Cancelled)
    ));
}
