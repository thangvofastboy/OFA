//! `peers.json` holds tokens, so it is written 0600 and atomically, read
//! only when it is this user's private regular file, and never shows a
//! token in `Debug` or in what `ofa remote peers` lists.
use super::*;
use crate::remote::peer::store::{self, Listed, MAX_PEERS, PairedWith, Peer, Token};
use std::os::unix::fs::PermissionsExt;

#[test]
fn a_saved_file_is_mode_0600_and_reads_back_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let peers = vec![peer("desk"), peer("laptop")];
    store::save(dir.path(), &peers).unwrap();
    let mode = std::fs::metadata(store::path(dir.path()))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(store::load(dir.path()).unwrap(), peers);
}

#[test]
fn no_file_is_no_peers() {
    let dir = tempfile::tempdir().unwrap();
    assert!(store::load(dir.path()).unwrap().is_empty());
}

#[test]
fn a_file_others_can_read_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    store::save(dir.path(), &[peer("desk")]).unwrap();
    let path = store::path(dir.path());
    for mode in [0o644, 0o640, 0o604, 0o660] {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        assert!(
            matches!(store::load(dir.path()), Err(Error::PeersFileUnsafe { .. })),
            "{mode:o}"
        );
    }
}

#[test]
fn a_link_or_a_directory_in_its_place_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = dir.path().join("elsewhere.json");
    std::fs::write(&elsewhere, br#"{"peers":[]}"#).unwrap();
    std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&elsewhere, store::path(dir.path())).unwrap();
    assert!(matches!(
        store::load(dir.path()),
        Err(Error::PeersFileUnsafe { .. })
    ));
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir(store::path(other.path())).unwrap();
    assert!(matches!(
        store::load(other.path()),
        Err(Error::PeersFileUnsafe { .. })
    ));
}

#[test]
fn a_damaged_or_oversized_file_is_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = store::path(dir.path());
    write_private(&path, b"{ not json");
    assert!(matches!(
        store::load(dir.path()),
        Err(Error::PeersShape { .. })
    ));
    write_private(&path, br#"{"peers":[],"extra":1}"#);
    assert!(matches!(
        store::load(dir.path()),
        Err(Error::PeersShape { .. })
    ));
    write_private(&path, &vec![b' '; 64 * 1024 + 1]);
    assert!(matches!(
        store::load(dir.path()),
        Err(Error::PeersSize { .. })
    ));
}

#[test]
fn pairing_the_same_host_again_replaces_it_and_the_count_is_bounded() {
    let mut peers = vec![peer("desk")];
    let mut again = peer("desk");
    again.name = "Desk again".into();
    store::upsert(&mut peers, again.clone()).unwrap();
    assert_eq!(peers, [again]);
    let mut many: Vec<Peer> = (0..MAX_PEERS).map(|n| peer(&format!("host-{n}"))).collect();
    assert!(matches!(
        store::upsert(&mut many, peer("one-more")),
        Err(Error::TooMany { .. })
    ));
    assert!(store::forget(&mut many, "host-0"));
    assert!(!store::forget(&mut many, "host-0"));
    store::upsert(&mut many, peer("one-more")).unwrap();
}

#[test]
fn the_token_never_shows_in_debug_or_in_the_listing() {
    let desk = peer("desk");
    let shown = format!("{desk:?}");
    assert!(!shown.contains(TOKEN), "{shown}");
    let listed = serde_json::to_string(&Listed::from(&desk)).unwrap();
    assert!(!listed.contains(TOKEN), "{listed}");
    assert!(listed.contains("desk"));
    assert_eq!(desk.token.expose(), TOKEN);
    assert_eq!(desk.paired_with, PairedWith::SshCode);
    assert_eq!(format!("{:?}", Token::new("x".into())), "Token(<redacted>)");
}

fn write_private(path: &std::path::Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}
