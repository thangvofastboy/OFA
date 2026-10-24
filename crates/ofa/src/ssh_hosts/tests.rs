use super::*;
use secrecy::SecretString;

fn host(auth: Auth) -> Host {
    Host {
        id: "h1".into(),
        name: "build box".into(),
        user: "thang".into(),
        address: "10.0.0.7".into(),
        port: 2222,
        auth,
    }
}

#[test]
fn values_that_could_read_as_options_are_refused() {
    let mut bad = host(Auth::Agent);
    bad.user = "-oProxyCommand=x".into();
    assert!(matches!(
        bad.validate(),
        Err(Error::Invalid { field: "user" })
    ));

    let mut bad = host(Auth::Agent);
    bad.address = "a b".into();
    assert!(matches!(
        bad.validate(),
        Err(Error::Invalid { field: "address" })
    ));

    let mut bad = host(Auth::Agent);
    bad.port = 0;
    assert!(matches!(
        bad.validate(),
        Err(Error::Invalid { field: "port" })
    ));

    let bad = host(Auth::Key {
        path: "relative/key".into(),
    });
    assert!(matches!(
        bad.validate(),
        Err(Error::Invalid { field: "key file" })
    ));
}

#[test]
fn agent_login_runs_plain_ssh_with_the_port() {
    let dir = tempfile::tempdir().unwrap();
    let line = launch_for(&host(Auth::Agent), None, dir.path())
        .unwrap()
        .command;
    assert!(line.starts_with("'ssh' '-p' '2222' '--' "), "{line}");
    assert!(line.contains("10.0.0.7"));
    assert!(!line.contains("SSH_ASKPASS"));
}

#[test]
fn key_login_names_the_key_and_refuses_other_keys() {
    let dir = tempfile::tempdir().unwrap();
    let key = host(Auth::Key {
        path: "/home/thang/.ssh/id_ed25519".into(),
    });
    let line = launch_for(&key, None, dir.path()).unwrap().command;
    assert!(
        line.contains("'-i' '/home/thang/.ssh/id_ed25519'"),
        "{line}"
    );
    assert!(line.contains("'IdentitiesOnly=yes'"));
}

#[test]
fn keyboard_interactive_asks_ssh_for_the_prompts() {
    let dir = tempfile::tempdir().unwrap();
    let line = launch_for(&host(Auth::KeyboardInteractive), None, dir.path())
        .unwrap()
        .command;
    assert!(line.contains("PreferredAuthentications=keyboard-interactive"));
}

#[test]
fn password_login_without_a_saved_password_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        launch_for(&host(Auth::Password), None, dir.path()),
        Err(Error::PasswordMissing)
    ));
}

#[cfg(unix)]
#[test]
fn password_login_hands_the_secret_through_a_private_file_then_removes_it() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let password = SecretString::from("hunter2".to_owned());
    let line = launch_for(&host(Auth::Password), Some(&password), dir.path())
        .unwrap()
        .command;
    assert!(line.contains("SSH_ASKPASS_REQUIRE=force"), "{line}");
    assert!(
        !line.contains("hunter2"),
        "the password must not reach the command line"
    );
    let secrets: Vec<_> = std::fs::read_dir(dir.path().join("ssh-askpass"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "secret"))
        .collect();
    assert_eq!(secrets.len(), 1);
    let mode = std::fs::metadata(&secrets[0]).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(std::fs::read_to_string(&secrets[0]).unwrap(), "hunter2");
    assert!(line.contains("rm -f --"), "{line}");
}

#[test]
fn list_round_trips_and_a_missing_file_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("ssh-hosts.json");
    assert!(load(&path).unwrap().is_empty());
    let hosts = vec![host(Auth::Agent), host(Auth::Password)];
    save(&path, &hosts, 1, &std::sync::Mutex::new(0)).unwrap();
    assert_eq!(load(&path).unwrap(), hosts);
}
