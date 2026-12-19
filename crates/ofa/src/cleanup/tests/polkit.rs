use super::*;
use crate::cleanup::{
    CacheSize,
    polkit::{
        ACTION_ID, HELPER_PATH, HELPER_VERSION, POLICY_PATH, RULES_PATH, batch_args,
        helper_installed, helper_script, inline_batch_script, is_installed, policy_xml, rules_js,
        valid_username,
    },
    remove::prompts_for,
    system::{Entry, Package, Snap},
};

#[test]
fn valid_username_allows_posix_names_and_rejects_injection() {
    for ok in ["thang", "ubuntu", "_svc-1", "a"] {
        assert!(valid_username(ok), "{ok:?}");
    }
    for bad in [
        "",
        "Root",
        "-dash",
        "1user",
        "a b",
        "a\"b",
        "a;id",
        "very_long_username_over_32_characters_long",
    ] {
        assert!(!valid_username(bad), "{bad:?}");
    }
}

#[test]
fn rules_js_and_policy_xml_bind_exact_action_helper_and_user() {
    let xml = policy_xml();
    assert!(xml.contains(ACTION_ID));
    assert!(xml.contains(HELPER_PATH));
    assert!(xml.contains("<allow_active>auth_admin_keep</allow_active>"));
    assert!(helper_script().contains(HELPER_VERSION));

    let js = rules_js("thang").unwrap();
    assert!(js.contains(ACTION_ID));
    assert!(js.contains("subject.user == \"thang\""));
    assert!(js.contains("polkit.Result.YES"));
    assert!(rules_js("bad\"; user").is_none());
}

#[test]
fn batch_args_validates_every_package_and_snap() {
    let args = batch_args(
        true,
        &["libold1".into(), "linux-image-6.8.0-45-generic".into()],
        &[("core20", "1974")],
        true,
    )
    .unwrap();
    assert_eq!(
        args,
        [
            "--apt-clean",
            "--dpkg-start",
            "libold1",
            "linux-image-6.8.0-45-generic",
            "--dpkg-end",
            "--snap-remove",
            "core20",
            "1974",
            "--journal-vacuum"
        ]
    );
    assert_eq!(batch_args(false, &[], &[], false), None);
    assert_eq!(batch_args(false, &["../bad".into()], &[], false), None);
    assert_eq!(batch_args(false, &[], &[("core20", "1;rm")], false), None);
}

#[test]
fn is_installed_checks_helper_version_policy_and_rules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(!helper_installed(root));
    assert!(!is_installed(root));

    touch(root, HELPER_PATH.trim_start_matches('/'));
    assert!(!helper_installed(root));

    let helper = root.join(HELPER_PATH.trim_start_matches('/'));
    fs::write(&helper, helper_script()).unwrap();
    assert!(helper_installed(root));
    assert!(!is_installed(root));

    let policy = root.join(POLICY_PATH.trim_start_matches('/'));
    fs::create_dir_all(policy.parent().unwrap()).unwrap();
    fs::write(&policy, policy_xml()).unwrap();
    assert!(!is_installed(root));

    let rules = root.join(RULES_PATH.trim_start_matches('/'));
    fs::create_dir_all(rules.parent().unwrap()).unwrap();
    fs::write(&rules, rules_js("thang").unwrap()).unwrap();
    assert!(is_installed(root));
}

#[test]
fn prompts_for_drops_to_zero_when_polkit_is_active() {
    let report = Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: system::System {
            found: vec![
                Entry::AptCache(CacheSize::Exact(10)),
                Entry::Package(Package {
                    kernel: false,
                    name: "libold1".into(),
                }),
                Entry::Snap(Snap {
                    name: "core20".into(),
                    revision: "1974".into(),
                    size: Some(20),
                }),
                Entry::Journal(30),
            ],
            ..Default::default()
        },
        worktrees: Default::default(),
    };
    let items = report.items();
    assert_eq!(prompts_for(&items, false), 1);
    assert_eq!(prompts_for(&items, true), 0);
}

#[cfg(unix)]
#[test]
fn helper_rejects_an_identifier_with_a_newline() {
    for args in [
        &["--dpkg-start", "libold1\n--force-all", "--dpkg-end"][..],
        &["--snap-remove", "core20\nevil", "1974"],
        &["--snap-remove", "core20", "1974\n--purge"],
    ] {
        let status = Command::new("/bin/sh")
            .arg("-c")
            .arg(inline_batch_script())
            .arg("ofa-cleanup-helper")
            .args(args)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(2), "{args:?}");
    }
}
