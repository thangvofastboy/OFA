//! Parsing, validation, and relay classification for `k8s`, `argocd`,
//! `grafana`, and `skills`.
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::{Class, classify},
};

fn parse(words: &[&str]) -> Result<Class, crate::cli::CliError> {
    match LaunchOptions::parse(words.iter().copied())?.mode {
        LaunchMode::Control(invocation) => Ok(classify(&invocation.command)),
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn reads_and_remote_confirms_classify_correctly() {
    for words in [
        &["k8s", "contexts"][..],
        &["k8s", "namespaces", "--context", "prod"][..],
        &["k8s", "pods", "--context", "prod", "--namespace", "app"][..],
        &["argocd", "apps"][..],
        &["grafana", "alerts"][..],
        &["grafana", "dashboards", "latency"][..],
        &["skills", "list"][..],
        &["skills", "packs"][..],
    ] {
        assert_eq!(parse(words).unwrap(), Class::Read, "{words:?}");
    }

    assert_eq!(parse(&["skills", "enable", "rust"]).unwrap(), Class::Act);

    for words in [
        &[
            "k8s",
            "scale",
            "--context",
            "prod",
            "--namespace",
            "app",
            "--deployment",
            "web",
            "--replicas",
            "3",
        ][..],
        &[
            "k8s",
            "restart",
            "--context",
            "prod",
            "--namespace",
            "app",
            "--deployment",
            "web",
        ][..],
        &["argocd", "sync", "web-prod"][..],
        &["argocd", "rollback", "web-prod", "--revision", "12"][..],
    ] {
        assert!(
            matches!(parse(words).unwrap(), Class::RemoteConfirm(_)),
            "{words:?}"
        );
    }
}

#[test]
fn rejects_unsafe_names_and_bounds() {
    for bad in [
        &["k8s", "namespaces", "--context", "--evil"][..],
        &["k8s", "pods", "--namespace", "BAD_NAME"][..],
        &[
            "k8s",
            "scale",
            "--context",
            "prod",
            "--namespace",
            "app",
            "--deployment",
            "web",
            "--replicas",
            "101",
        ][..],
        &["argocd", "sync", "--all"][..],
        &["argocd", "rollback", "web", "--revision", "0"][..],
        &["grafana", "dashboards", "bad\nquery"][..],
    ] {
        assert!(parse(bad).is_err(), "expected error for {bad:?}");
    }
}
