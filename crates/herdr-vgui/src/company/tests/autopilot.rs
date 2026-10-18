use super::*;
use std::path::Path;

fn apply(text: &str, field: AutopilotField, value: Option<&str>) -> Result<(String, Company)> {
    let edit = Edit::Autopilot {
        field,
        value: value.map(str::to_owned),
    };
    edit::edit_text("shop", text, &edit, Path::new("shop.toml"))
}

#[test]
fn the_snooze_time_loads_with_a_default_and_a_bound() {
    assert_eq!(parse(FULL).unwrap().autopilot.snooze_minutes, 60);
    let company = parse("[autopilot]\nsnooze_minutes = 15\n").unwrap();
    assert_eq!(company.autopilot.snooze_minutes, 15);
    assert!(matches!(
        problem(&format!(
            "[autopilot]\nsnooze_minutes = {}\n",
            MAX_SNOOZE_MINUTES + 1
        )),
        Problem::Type { .. }
    ));
}

#[test]
fn every_autopilot_setting_is_edited_in_place() {
    let (text, company) = apply(FULL, AutopilotField::ReadyLabels, Some("agent, , go")).unwrap();
    assert_eq!(company.autopilot.ready_labels, ["agent", "go"]);
    let (text, company) = apply(&text, AutopilotField::MaxConcurrent, Some("5")).unwrap();
    assert_eq!(company.autopilot.max_concurrent, 5);
    let (text, company) = apply(&text, AutopilotField::AllowMerge, Some("false")).unwrap();
    assert!(!company.autopilot.allow_merge);
    let (text, company) = apply(&text, AutopilotField::MergeMethod, Some("merge")).unwrap();
    assert_eq!(company.autopilot.merge_method, MergeMethod::Merge);
    let (text, company) = apply(&text, AutopilotField::SnoozeMinutes, Some("30")).unwrap();
    assert_eq!(company.autopilot.snooze_minutes, 30);
    assert!(text.contains("# Rules per repository."));
    let (_, company) = apply(&text, AutopilotField::SnoozeMinutes, None).unwrap();
    assert_eq!(company.autopilot.snooze_minutes, 60);
}

#[test]
fn an_empty_label_list_is_kept_so_nothing_is_ready() {
    let (text, company) = apply(FULL, AutopilotField::ReadyLabels, Some("")).unwrap();
    assert!(company.autopilot.ready_labels.is_empty());
    assert!(text.contains("ready_labels = []"));
}

#[test]
fn a_value_that_would_not_load_is_refused() {
    assert!(apply(FULL, AutopilotField::MaxConcurrent, Some("1000")).is_err());
    assert!(apply(FULL, AutopilotField::MergeMethod, Some("octopus")).is_err());
    assert!(apply(FULL, AutopilotField::AllowMerge, Some("maybe")).is_err());
}
