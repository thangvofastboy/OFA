use super::*;
use crate::orchestrator::LinearMeta;
use std::collections::HashSet;

fn linear_item(
    team: &str,
    id: &str,
    title: &str,
    state: &str,
    assignee: Option<&str>,
    project: Option<&str>,
) -> Item {
    Item {
        key: ItemKey {
            source: SourceKey {
                provider: Provider::Linear,
                host: "linear.app".into(),
                repository: team.into(),
            },
            native_id: id.into(),
        },
        identifier: id.into(),
        title: title.into(),
        description: None,
        state: state.into(),
        url: None,
        author: Some("Creator".into()),
        labels: Vec::new(),
        parent_id: None,
        blocked_by: Vec::new(),
        priority: Some(1),
        created_at: Some(at("2026-10-10T00:00:00Z")),
        updated_at: Some(at("2026-10-11T00:00:00Z")),
        pull_request: None,
        activity: None,
        linear: Some(LinearMeta {
            assignee: assignee.map(str::to_owned),
            project: project.map(str::to_owned),
            state_name: Some("In Progress".into()),
            team_key: Some(team.into()),
        }),
    }
}

#[test]
fn filters_linear_issues_by_teams_assignee_and_project_and_summarizes_projects() {
    let items = vec![
        linear_item(
            "ENG",
            "ENG-1",
            "API work",
            "in_progress",
            Some("Ada"),
            Some("Core"),
        ),
        linear_item("ENG", "ENG-2", "UI work", "open", None, Some("Core")),
        linear_item(
            "OPS",
            "OPS-3",
            "Deploy",
            "open",
            Some("Grace"),
            Some("Infra"),
        ),
        linear_item("OPS", "OPS-4", "Docs", "closed", Some("Ada"), Some("Infra")),
    ];
    let runs = Runs::new(&[], &[], &[]);
    let filters = Filters {
        provider: Some(Provider::Linear),
        ..Filters::default()
    };
    let collapsed = HashSet::new();

    let all = issue_rows_filtered(
        &items,
        &runs,
        "",
        filters,
        &LinearFilters::default(),
        Sort::Updated,
        &collapsed,
    );
    assert_eq!(all.len(), 3, "closed item is omitted");

    let teams: HashSet<String> = ["OPS".to_owned()].into_iter().collect();
    let ops_only = issue_rows_filtered(
        &items,
        &runs,
        "",
        filters,
        &LinearFilters {
            team_keys: &teams,
            assignee: None,
            project: None,
        },
        Sort::Updated,
        &collapsed,
    );
    assert_eq!(ops_only.len(), 1);
    assert_eq!(items[ops_only[0].item].identifier, "OPS-3");

    let empty_teams = HashSet::new();
    let unassigned = issue_rows_filtered(
        &items,
        &runs,
        "",
        filters,
        &LinearFilters {
            team_keys: &empty_teams,
            assignee: Some("__unassigned__"),
            project: None,
        },
        Sort::Updated,
        &collapsed,
    );
    assert_eq!(unassigned.len(), 1);
    assert_eq!(items[unassigned[0].item].identifier, "ENG-2");

    let by_proj = issue_rows_filtered(
        &items,
        &runs,
        "",
        filters,
        &LinearFilters {
            team_keys: &empty_teams,
            assignee: None,
            project: Some("Core"),
        },
        Sort::Updated,
        &collapsed,
    );
    assert_eq!(by_proj.len(), 2);

    let projects = linear_projects(&items, &LinearFilters::default(), "");
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0].name, "Core");
    assert_eq!(projects[0].in_progress, 1);
    assert_eq!(projects[0].open, 1);
    assert_eq!(projects[0].total, 2);
}
