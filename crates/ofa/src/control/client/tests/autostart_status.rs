use crate::autostart::{Status, Unit};

fn status() -> Status {
    Status {
        active: true,
        confirmed: true,
        enabled: true,
        linger: Some(false),
        remote_before_login: true,
        unit: Unit::User {
            exec: "/home/me/OFA.AppImage".into(),
            exists: false,
        },
    }
}

#[test]
fn the_status_names_what_the_user_must_fix() {
    let text = super::app::autostart_text(&status());
    assert!(text.contains("Start at boot: on\n"), "{text}");
    assert!(text.contains("no longer exists"), "{text}");
    assert!(text.contains("loginctl enable-linger"), "{text}");
    assert!(text.contains("before login: allowed"), "{text}");
    let unconfirmed = Status {
        confirmed: false,
        remote_before_login: false,
        ..status()
    };
    let text = super::app::autostart_text(&unconfirmed);
    assert!(text.contains("not confirmed in Settings"), "{text}");
    assert!(text.contains("before login: off"), "{text}");
}

#[test]
fn the_json_keeps_every_field() {
    let json = serde_json::to_value(status()).unwrap();
    assert_eq!(json["unit"]["kind"], "user");
    assert_eq!(json["linger"], false);
    let back: Status = serde_json::from_value(json).unwrap();
    assert_eq!(back, status());
}
