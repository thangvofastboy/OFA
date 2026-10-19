use crate::remote::{Report, devices::Store};
use std::time::Instant;

#[test]
fn status_reads_the_files_and_never_shows_a_secret() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("ofa-remote.toml");
    let missing = Report::from(Some(&settings), Some(dir.path().to_owned()));
    assert!(!missing.enabled && missing.url.is_none() && missing.problem.is_none());
    assert_eq!(missing.devices, 0);
    assert!(missing.describe().contains("Remote control is off"));

    std::fs::write(
        &settings,
        "enabled = true\nbind = \"192.168.1.9\"\nallow_approve = true\n",
    )
    .unwrap();
    let store = Store::open(Some(dir.path().to_owned()));
    let code = store.begin_pairing(Instant::now()).unwrap();
    let (token, _) = store.redeem(&code.digits, "p", Instant::now(), 1).unwrap();
    store.save().unwrap();
    let on = Report::from(Some(&settings), Some(dir.path().to_owned()));
    assert!(on.enabled && on.allow_approve);
    assert_eq!(on.url.as_deref(), Some("http://192.168.1.9:7878"));
    assert_eq!(on.devices, 1);
    assert_eq!(on.phones[0].name, "p");
    assert!(on.describe().contains("  p ("));
    let text = format!("{} {}", on.describe(), serde_json::to_string(&on).unwrap());
    assert!(!text.contains(&token) && !text.contains(&code.digits));

    std::fs::write(&settings, "bind = \"8.8.8.8\"").unwrap();
    let bad = Report::from(Some(&settings), None);
    assert!(!bad.enabled && bad.url.is_none());
    assert!(bad.problem.unwrap().contains("public or wildcard"));
}
