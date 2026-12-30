//! A paired device never reads Git's own folder or a file that commonly
//! holds a secret, and reading a checkout's files or committing in it passes
//! the terminal gate.
use super::*;

#[test]
fn code_read_is_behind_the_terminal_gate() {
    assert_eq!(class("code read src/main.rs --repo /src/app"), Terminal);
    assert_eq!(class("code read src/main.rs"), Refused(Reason::NeedsRepo));
}

#[test]
fn git_commit_is_behind_the_terminal_gate() {
    assert_eq!(class("git commit fix: typo"), Terminal);
}

#[test]
fn secret_like_paths_are_refused_for_every_reader() {
    for path in [
        ".env",
        ".env.local",
        "app/.env.production",
        ".git/config",
        "sub/.git/HEAD",
        ".ssh/id_rsa",
        "id_ed25519",
        "keys/id_ed25519.pub",
        "certs/server.pem",
        "certs/server.KEY",
        ".aws/credentials",
        "config/credentials.json",
        ".netrc",
        ".git-credentials",
    ] {
        let read = format!("code read {path} --repo /src/app");
        assert_eq!(class(&read), Refused(Reason::SecretPath), "{read}");
        let section = format!("docs section {path} Title --repo /src/app");
        assert_eq!(class(&section), Refused(Reason::SecretPath), "{section}");
        let outline = format!("docs outline README.md {path} --repo /src/app");
        assert_eq!(class(&outline), Refused(Reason::SecretPath), "{outline}");
    }
}

#[test]
fn ordinary_names_that_look_close_stay_readable() {
    for path in [
        ".github/workflows/ci.yml",
        ".gitignore",
        "docs/environment.md",
        "src/keyboard.rs",
        "src/credentials_view.rs",
    ] {
        let section = format!("docs section {path} Title --repo /src/app");
        assert_eq!(class(&section), Read, "{section}");
    }
}
