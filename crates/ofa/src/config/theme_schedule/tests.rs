use super::*;
use core::prelude::v1::test;

fn at(text: &str) -> TimeOfDay {
    TimeOfDay::parse(text).unwrap_or_else(|| panic!("{text}"))
}

#[test]
fn times_parse_on_a_24_hour_clock() {
    assert_eq!(at("07:30"), TimeOfDay(450));
    assert_eq!(at("00:00"), TimeOfDay(0));
    assert_eq!(at("23:59"), TimeOfDay(1439));
    assert_eq!(at("07:05").to_string(), "07:05");
    for bad in ["24:00", "7:30", "07:60", "07-30", "", "ab:cd"] {
        assert_eq!(TimeOfDay::parse(bad), None, "{bad}");
    }
}

#[test]
fn the_light_side_shows_between_its_times_even_past_midnight() {
    let day = ThemeSchedule {
        light: Some(at("07:00")),
        dark: Some(at("19:00")),
    };
    assert_eq!(day.light_at(at("06:59")), Some(false));
    assert_eq!(day.light_at(at("07:00")), Some(true));
    assert_eq!(day.light_at(at("18:59")), Some(true));
    assert_eq!(day.light_at(at("19:00")), Some(false));
    let owl = ThemeSchedule {
        light: Some(at("22:00")),
        dark: Some(at("06:00")),
    };
    assert_eq!(owl.light_at(at("23:00")), Some(true));
    assert_eq!(owl.light_at(at("05:00")), Some(true));
    assert_eq!(owl.light_at(at("12:00")), Some(false));
    assert_eq!(ThemeSchedule::default().light_at(at("12:00")), None);
}

#[test]
fn a_schedule_needs_two_different_times() {
    assert!(ThemeSchedule::default().validate().is_ok());
    let half = ThemeSchedule {
        light: Some(at("07:00")),
        dark: None,
    };
    assert!(matches!(half.validate(), Err(Error::Half)));
    let same = ThemeSchedule {
        light: Some(at("07:00")),
        dark: Some(at("07:00")),
    };
    assert!(matches!(same.validate(), Err(Error::Same)));
}

#[test]
fn the_settings_field_reads_and_writes_a_range() {
    let schedule = ThemeSchedule::parse_range(" 07:00-19:30 ").unwrap_or_default();
    assert_eq!(schedule.light, Some(at("07:00")));
    assert_eq!(schedule.range_text(), "07:00-19:30");
    assert_eq!(
        ThemeSchedule::parse_range(""),
        Some(ThemeSchedule::default())
    );
    for bad in ["07:00", "07:00-07:00", "7-19", "07:00-25:00"] {
        assert_eq!(ThemeSchedule::parse_range(bad), None, "{bad}");
    }
}

#[test]
fn the_table_parses_saves_back_and_refuses_half_a_schedule() -> anyhow::Result<()> {
    use crate::config::{Config, preferences::Preference};
    let config = Config::parse("[theme_schedule]\nlight = \"07:00\"\ndark = \"19:00\"\n")?;
    assert_eq!(config.theme_schedule.range_text(), "07:00-19:00");
    assert!(Config::parse("[theme_schedule]\nlight = \"07:00\"\n").is_err());
    assert!(Config::parse("[theme_schedule]\nlight = \"7am\"\ndark = \"19:00\"\n").is_err());

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.toml");
    let schedule = ThemeSchedule::parse_range("22:00-06:00").unwrap_or_default();
    Config::save_preference_path(Preference::ThemeSchedule(schedule), &path)?;
    let saved = Config::parse(&std::fs::read_to_string(&path)?)?;
    assert_eq!(saved.theme_schedule, schedule);
    Config::save_preference_path(Preference::ThemeSchedule(ThemeSchedule::default()), &path)?;
    let cleared = std::fs::read_to_string(&path)?;
    assert!(!cleared.contains("theme_schedule"), "{cleared}");
    Ok(())
}
