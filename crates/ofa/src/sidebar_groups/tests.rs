#![allow(clippy::expect_used)]
use super::*;

fn member(id: &str) -> Member {
    Member {
        endpoint: "local".into(),
        id: id.into(),
    }
}

fn ids(slots: &[Slot<&str>]) -> Vec<String> {
    slots
        .iter()
        .map(|slot| match slot {
            Slot::Header {
                group,
                count,
                collapsed,
            } => format!("H{group}:{count}:{}", u8::from(*collapsed)),
            Slot::Item(id) => (*id).to_owned(),
        })
        .collect()
}

#[test]
fn assign_creates_a_named_group_and_moves_the_member() {
    let mut groups = Groups::default();
    assert_eq!(
        groups.assign(Kind::Spaces, member("a"), "  Work   stuff "),
        Some(0)
    );
    assert_eq!(groups.spaces[0].name, "Work stuff");
    // Reusing a name, in any case, joins that group rather than making one.
    assert_eq!(
        groups.assign(Kind::Spaces, member("b"), "WORK STUFF"),
        Some(0)
    );
    assert_eq!(groups.spaces.len(), 1);
    // Moving a member leaves its old group.
    assert_eq!(groups.assign(Kind::Spaces, member("a"), "Other"), Some(1));
    assert_eq!(groups.spaces[0].members, vec![member("b")]);
    assert_eq!(groups.group_of(Kind::Spaces, &member("a")), Some(1));
}

#[test]
fn an_empty_name_or_a_full_list_is_refused() {
    let mut groups = Groups::default();
    assert_eq!(groups.assign(Kind::Agents, member("a"), "   \u{7}"), None);
    assert!(groups.agents.is_empty());
    for index in 0..MAX_GROUPS {
        assert!(
            groups
                .assign(Kind::Agents, member("a"), &format!("g{index}"))
                .is_some()
        );
    }
    assert_eq!(groups.assign(Kind::Agents, member("a"), "one more"), None);
    // Lists are separate: spaces still have room.
    assert!(
        groups
            .assign(Kind::Spaces, member("a"), "one more")
            .is_some()
    );
}

#[test]
fn names_are_bounded_in_characters() {
    let long = "x".repeat(MAX_NAME_CHARS + 20);
    let name = clean_name(&long).expect("a name");
    assert_eq!(name.chars().count(), MAX_NAME_CHARS);
}

#[test]
fn deleting_a_group_drops_it_and_only_it() {
    let mut groups = Groups::default();
    groups.assign(Kind::Spaces, member("a"), "one");
    groups.assign(Kind::Spaces, member("b"), "one");
    groups.assign(Kind::Spaces, member("c"), "two");
    assert!(groups.delete_group_of(Kind::Spaces, &member("a")));
    assert_eq!(groups.spaces.len(), 1);
    assert_eq!(groups.spaces[0].name, "two");
    assert!(!groups.delete_group_of(Kind::Spaces, &member("a")));
}

#[test]
fn grouped_puts_each_group_under_its_header_and_ungrouped_last() {
    let mut groups = Groups::default();
    groups.assign(Kind::Spaces, member("c"), "two");
    groups.assign(Kind::Spaces, member("a"), "one");
    groups.assign(Kind::Spaces, member("d"), "one");
    let slots = arrange(
        vec!["a", "b", "c", "d"],
        |id| Some(member(id)),
        &groups.spaces,
        Arrangement::Grouped,
    );
    // "two" was made first, so it is group 0.
    assert_eq!(ids(&slots), vec!["H0:1:0", "c", "H1:2:0", "a", "d", "b"]);
}

#[test]
fn a_folded_group_keeps_its_header_and_hides_its_members() {
    let mut groups = Groups::default();
    groups.assign(Kind::Agents, member("a"), "one");
    groups.toggle(Kind::Agents, 0);
    let grouped = arrange(
        vec!["a", "b"],
        |id| Some(member(id)),
        &groups.agents,
        Arrangement::Grouped,
    );
    assert_eq!(ids(&grouped), vec!["H0:1:1", "b"]);
    // The listed order drops the folded member too, without a header.
    let listed = arrange(
        vec!["a", "b"],
        |id| Some(member(id)),
        &groups.agents,
        Arrangement::Listed,
    );
    assert_eq!(ids(&listed), vec!["b"]);
}

#[test]
fn listed_keeps_the_list_order_and_skips_headers() {
    let mut groups = Groups::default();
    groups.assign(Kind::Spaces, member("c"), "one");
    let slots = arrange(
        vec!["a", "b", "c"],
        |id| Some(member(id)),
        &groups.spaces,
        Arrangement::Listed,
    );
    assert_eq!(ids(&slots), vec!["a", "b", "c"]);
}

#[test]
fn a_member_named_twice_belongs_to_the_first_group() {
    let groups = Groups {
        spaces: vec![
            Group {
                name: "first".into(),
                collapsed: false,
                members: vec![member("a")],
            },
            Group {
                name: "second".into(),
                collapsed: false,
                members: vec![member("a")],
            },
        ],
        agents: Vec::new(),
    };
    assert_eq!(groups.group_of(Kind::Spaces, &member("a")), Some(0));
    let slots = arrange(
        vec!["a"],
        |id| Some(member(id)),
        &groups.spaces,
        Arrangement::Grouped,
    );
    assert_eq!(ids(&slots), vec!["H0:1:0", "a", "H1:0:0"]);
}

#[test]
fn flatten_keeps_each_unit_rows_in_order() {
    let slots = vec![
        Slot::Header {
            group: 0,
            count: 1,
            collapsed: false,
        },
        Slot::Item(vec!["parent", "child"]),
    ];
    assert_eq!(
        flatten(slots),
        vec![
            Slot::Header {
                group: 0,
                count: 1,
                collapsed: false,
            },
            Slot::Item("parent"),
            Slot::Item("child"),
        ]
    );
}

#[test]
fn groups_round_trip_through_json_with_missing_fields_defaulted() {
    let mut groups = Groups::default();
    groups.assign(Kind::Agents, member("p1"), "review");
    let json = serde_json::to_string(&groups).expect("json");
    let back: Groups = serde_json::from_str(&json).expect("groups");
    assert_eq!(back, groups);
    let sparse: Groups = serde_json::from_str(r#"{"spaces":[{"name":"x"}]}"#).expect("sparse");
    assert!(sparse.spaces[0].members.is_empty());
    assert!(!sparse.spaces[0].collapsed);
    assert!(sparse.agents.is_empty());
}
