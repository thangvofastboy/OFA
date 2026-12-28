//! Both device files carry the same `rev`, written on every save. An older
//! OFA reads the first file, ignores `rev`, and drops it when it saves, so on
//! the next upgrade the second file's devices may be stale (an older OFA
//! could not see them to remove them): they load unapproved.
use crate::remote::{
    devices::{Kind, Store},
    http::Listener,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::Path, time::Instant};

const MAIN_FILE: &str = "remote-devices.json";
const EXT_FILE: &str = "remote-devices-ext.json";

/// The first file as OFA read and wrote it before peers existed.
#[derive(Serialize, Deserialize)]
struct OldSaved {
    devices: Vec<OldDevice>,
}

#[derive(Serialize, Deserialize)]
struct OldDevice {
    created: i64,
    id: String,
    name: String,
    token_sha256: String,
}

/// A phone and an approved peer, saved.
fn paired(dir: &Path) {
    let store = Store::open(Some(dir.to_owned()));
    let now = Instant::now();
    for listener in [Listener::Main, Listener::Peer] {
        let code = store.begin_pairing(now).unwrap();
        store
            .redeem_on(&code.digits, "x", now, 1, listener)
            .unwrap();
    }
    store.save().unwrap();
}

fn file(dir: &Path, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
}

fn peer_approved(dir: &Path) -> bool {
    Store::open(Some(dir.to_owned()))
        .devices()
        .iter()
        .find(|device| device.kind == Kind::Peer)
        .unwrap()
        .approved
}

#[test]
fn both_files_carry_the_same_rev_and_a_matching_pair_keeps_approval() {
    let dir = tempfile::tempdir().unwrap();
    paired(dir.path());
    let (main, ext) = (file(dir.path(), MAIN_FILE), file(dir.path(), EXT_FILE));
    assert!(main["rev"].is_string(), "{main}");
    assert_eq!(main["rev"], ext["rev"]);
    assert!(peer_approved(dir.path()));
}

#[test]
fn an_older_ofa_reads_the_new_first_file_and_its_save_makes_the_peers_unapproved() {
    let dir = tempfile::tempdir().unwrap();
    paired(dir.path());
    let main = dir.path().join(MAIN_FILE);
    // An older OFA reads it and saves it again, which drops `rev`.
    let old: OldSaved = serde_json::from_slice(&std::fs::read(&main).unwrap()).unwrap();
    assert_eq!(old.devices.len(), 1);
    std::fs::write(&main, serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(!peer_approved(dir.path()));
    // The phone it kept is still a full phone.
    let store = Store::open(Some(dir.path().to_owned()));
    assert!(
        store
            .devices()
            .iter()
            .any(|device| device.kind == Kind::Phone && device.approved)
    );
}

#[test]
fn a_crash_between_the_two_writes_fails_safe() {
    let dir = tempfile::tempdir().unwrap();
    paired(dir.path());
    // The second file was written with a newer rev, the first not yet.
    let ext_path = dir.path().join(EXT_FILE);
    let mut ext = file(dir.path(), EXT_FILE);
    ext["rev"] = Value::from("0000000000000000");
    std::fs::write(&ext_path, serde_json::to_vec(&ext).unwrap()).unwrap();
    assert!(!peer_approved(dir.path()));
}

#[test]
fn opening_the_store_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    paired(dir.path());
    let main = dir.path().join(MAIN_FILE);
    let old: OldSaved = serde_json::from_slice(&std::fs::read(&main).unwrap()).unwrap();
    let bytes = serde_json::to_vec(&old).unwrap();
    std::fs::write(&main, &bytes).unwrap();
    let _ = Store::open(Some(dir.path().to_owned()));
    assert_eq!(std::fs::read(&main).unwrap(), bytes);
}
