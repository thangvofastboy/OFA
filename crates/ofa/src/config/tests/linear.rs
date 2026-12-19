use super::*;
use crate::config::linear::{valid_email, valid_status, valid_team_key};

#[test]
fn the_lists_are_empty_until_set() -> anyhow::Result<()> {
    let config = Config::parse("")?;
    assert!(
        config.linear.assignees.is_empty()
            && config.linear.statuses.is_empty()
            && config.linear.teams.is_empty()
    );
    let set = Config::parse(
        "[linear]\nassignees = [\"a@x.com\"]\nstatuses = [\"In Progress\", \"Todo\"]\nteams = [\"ENG\", \"OPS\"]\n",
    )?;
    assert_eq!(set.linear.assignees, ["a@x.com"]);
    assert_eq!(set.linear.statuses, ["In Progress", "Todo"]);
    assert_eq!(set.linear.teams, ["ENG", "OPS"]);
    Ok(())
}

#[test]
fn an_unknown_key_in_the_linear_table_is_refused() {
    assert!(Config::parse("[linear]\nteam = \"ENG\"\n").is_err());
}

#[test]
fn emails_and_statuses_are_checked_before_they_are_saved() {
    assert!(valid_email("ada@example.com"));
    for bad in [
        "",
        "ada",
        "@example.com",
        "ada@",
        "a b@x.com",
        "ada@x",
        "a\u{7}@x.com",
    ] {
        assert!(!valid_email(bad), "{bad:?}");
    }
    assert!(valid_status("In Progress"));
    assert!(!valid_status(""));
    assert!(!valid_status("bad\nstatus"));
    assert!(valid_team_key("ENG"));
    assert!(valid_team_key("PLATFORM_2"));
    assert!(!valid_team_key(""));
    assert!(!valid_team_key("ENG TEAM"));
}
