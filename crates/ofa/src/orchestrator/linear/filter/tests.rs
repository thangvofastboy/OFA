#![allow(clippy::unwrap_used)]

use super::*;

fn linear(assignees: &[&str], statuses: &[&str]) -> Linear {
    Linear {
        assignees: assignees.iter().map(|s| (*s).to_owned()).collect(),
        statuses: statuses.iter().map(|s| (*s).to_owned()).collect(),
        teams: Vec::new(),
    }
}

#[test]
fn empty_lists_add_no_assignee_clause_and_keep_the_open_only_rule() {
    let filter = issue_filter("ENG", &linear(&[], &[]));
    assert!(filter.get("assignee").is_none());
    assert_eq!(filter["team"]["key"]["eq"], "ENG");
    assert_eq!(
        filter["state"]["type"]["nin"],
        json!(["completed", "canceled"])
    );
}

#[test]
fn chosen_assignees_become_an_in_list() {
    let filter = issue_filter("ENG", &linear(&["ada@x.com", "g@x.com"], &[]));
    assert_eq!(
        filter["assignee"]["email"]["in"],
        json!(["ada@x.com", "g@x.com"])
    );
}

#[test]
fn chosen_statuses_replace_the_open_only_rule_so_done_can_show() {
    let filter = issue_filter("ENG", &linear(&[], &["Done", "In Progress"]));
    assert_eq!(
        filter["state"]["name"]["in"],
        json!(["Done", "In Progress"])
    );
    assert!(filter["state"].get("type").is_none());
}

#[test]
fn the_active_filter_is_the_last_one_set() {
    set(&linear(&["a@x.com"], &[]));
    assert_eq!(current().assignees, ["a@x.com"]);
    set(&Linear::default());
    assert!(current().assignees.is_empty());
}
