use super::*;
use crate::cleanup::{
    AiCandidate, AiPickSource,
    ai_pick::{is_safe_auto, pick_with, rule_pick},
    docker::{Container, Image, Volume},
};

fn candidate(
    index: usize,
    label: &str,
    bytes: u64,
    safe_auto: bool,
    phone_eligible: bool,
) -> AiCandidate {
    AiCandidate {
        index,
        group: "caches",
        label: label.to_owned(),
        bytes,
        safe_auto,
        default_ticked: safe_auto,
        phone_eligible,
        system: !phone_eligible,
        open: false,
        reason: None,
    }
}

#[test]
fn is_safe_auto_blocks_volumes_containers_and_open_checkouts() {
    let volume = Target::Volume {
        host: "unix:///var/run/docker.sock".into(),
        volume: Volume {
            name: "postgres_data".into(),
            size: Some(4096),
        },
    };
    assert!(!is_safe_auto(&volume, false));

    let container = Target::Container {
        container: Container {
            age: None,
            id: "c1".into(),
            name: "db".into(),
            project: None,
        },
        host: "unix:///var/run/docker.sock".into(),
    };
    assert!(!is_safe_auto(&container, false));

    let image = Target::Image {
        host: "unix:///var/run/docker.sock".into(),
        image: Image {
            id: "img1".into(),
            size: Some(1 << 20),
        },
    };
    assert!(is_safe_auto(&image, false));
    assert!(!is_safe_auto(&image, true));
}

#[test]
fn pick_with_filters_out_unsafe_or_computer_only_ids_from_ai_response() {
    let candidates = vec![
        candidate(0, "cargo target/", 500 << 20, true, true),
        candidate(1, "db_volume", 900 << 20, false, false),
        candidate(2, "apt-get clean", 200 << 20, true, false),
        candidate(3, "open checkout", 300 << 20, false, false),
    ];

    // Mock AI tries to select EVERYTHING, including unsafe id 1 and system id 2.
    let phone_res = pick_with(&candidates, true, "haiku", |_, _, _| {
        Ok(
            "```json\n{\"pick\":[0,1,2,3,999],\"summary\":\"Selected caches and volume\"}\n```"
                .into(),
        )
    });
    assert_eq!(phone_res.source, AiPickSource::Claude);
    assert_eq!(phone_res.indices, [0]);
    assert!(phone_res.summary.contains("Selected"));

    // On desktop (`phone_only = false`), safe system items are allowed, unsafe volume/open still blocked.
    let desktop_res = pick_with(&candidates, false, "haiku", |_, _, _| {
        Ok("{\"pick\":[0,1,2,3],\"summary\":\"Safe cleanup\"}".into())
    });
    assert_eq!(desktop_res.source, AiPickSource::Claude);
    assert_eq!(desktop_res.indices, [0, 2]);
}

#[test]
fn pick_with_falls_back_to_rules_on_error_or_invalid_json() {
    let candidates = vec![
        candidate(0, "cargo target/", 100 << 20, true, true),
        candidate(1, "db_volume", 200 << 20, false, false),
        candidate(2, "apt-get clean", 50 << 20, true, false),
    ];

    let on_err = pick_with(&candidates, true, "haiku", |_, _, _| {
        Err(crate::assist::Error::NoAnswer)
    });
    assert_eq!(on_err.source, AiPickSource::Rules);
    assert_eq!(on_err.indices, [0]);
    assert!(!on_err.summary.is_empty());

    let on_bad_json = pick_with(&candidates, false, "haiku", |_, _, _| {
        Ok("sorry, cannot do that".into())
    });
    assert_eq!(on_bad_json.source, AiPickSource::Rules);
    assert_eq!(on_bad_json.indices, [0, 2]);

    let rules = rule_pick(&candidates, false);
    assert_eq!(rules.indices, [0, 2]);
}
