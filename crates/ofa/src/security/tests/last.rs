use super::*;
use chrono::TimeZone;

fn repo(name: &str, alerts: Vec<Alert>) -> Repo {
    Repo {
        name: name.into(),
        alerts: Ok(Alerts::Open {
            total: alerts.len() as u64,
            alerts,
        }),
    }
}

#[test]
fn a_read_replaces_its_own_repositories_and_keeps_the_others() {
    let now = Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).unwrap();
    let mut last = Last::default();
    assert_eq!(last.read_at, None);
    last.keep(
        &[
            repo("octo/a", vec![alert(1, Severity::Low)]),
            repo("octo/b", Vec::new()),
        ],
        now,
    );
    last.keep(&[repo("Octo/A", Vec::new())], now);
    let names: Vec<&str> = last.repos.iter().map(|repo| repo.name.as_str()).collect();
    assert_eq!(names, ["octo/b", "Octo/A"]);
    assert!(last.repos.iter().all(|repo| repo.open().is_empty()));
    assert_eq!(last.read_at, Some(now));
}

#[test]
fn the_oldest_repositories_go_past_the_bound() {
    let now = Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).unwrap();
    let mut last = Last::default();
    let read: Vec<Repo> = (0..MAX_REPOS + 3)
        .map(|index| repo(&format!("octo/r{index}"), Vec::new()))
        .collect();
    last.keep(&read, now);
    assert_eq!(last.repos.len(), MAX_REPOS);
    assert_eq!(last.repos[0].name, "octo/r3");
}
