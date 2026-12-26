use super::*;

fn claude_entries() -> Vec<Entry> {
    let mut entries = Vec::new();
    claude::entries(&mut entries);
    entries
}

#[test]
fn every_row_without_slots_is_listed_under_the_claude_filter() {
    let entries = claude_entries();
    let listed: Vec<&str> = entries
        .iter()
        .map(|entry| match entry.action {
            Action::Claude(row) => row.id,
            _ => panic!("not a Claude row"),
        })
        .collect();
    let expected: Vec<&str> = crate::claude_commands::all()
        .filter(|row| row.slots.is_empty())
        .map(|row| row.id)
        .collect();
    assert_eq!(listed, expected);
    for entry in &entries {
        assert!(Filter::Claude.accepts(&entry.action));
        assert!(!Filter::Commands.accepts(&entry.action));
    }
    assert!(Filter::ALL.contains(&Filter::Claude));
}

#[test]
fn typing_a_group_prefix_finds_its_rows() {
    let entries = claude_entries();
    let ranked = |query: &str| -> Vec<Identity> {
        search::rank(
            &entries,
            0..entries.len(),
            &search::Query::parse(query),
            &mut search::matcher(),
        )
        .iter()
        .map(|hit| entries[hit.index].action.identity())
        .collect()
    };
    let first = |query: &str| ranked(query).into_iter().next();
    assert!(ranked("/profile list").contains(&Identity::Claude("profile.list")));
    for (query, prefix) in [
        ("/profile", "/profile"),
        ("/mods", "/mods"),
        ("/tutien", "/tutien"),
    ] {
        let Some(Identity::Claude(id)) = first(query) else {
            panic!("{query}");
        };
        let row = crate::claude_commands::find(id).unwrap();
        assert!(row.template.starts_with(prefix), "{query}: {id}");
    }
}

#[gpui::test]
fn a_command_while_another_is_typed_says_so_in_the_palette(cx: &mut TestAppContext) {
    let peer = crate::window::MockPeer::new();
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    let lock = cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            peer.prepare(view, cx);
            let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.agents[0].agent_status = herdr_client::protocol::AgentStatus::Idle;
        });
        cx.default_global::<crate::claude_commands::TypingLock>()
            .clone()
    });
    let _held = lock.try_hold().unwrap();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.open_palette(Filter::Claude, window, cx))
    });
    cx.run_until_parked();
    let row = crate::claude_commands::find("profile.list").unwrap();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.activate_palette(Action::Claude(row), window, cx)
        })
    });
    view.read_with(cx, |view, _| {
        let palette = view.menu.palette.as_ref().unwrap();
        assert_eq!(
            palette.error.as_deref(),
            Some("Another command is being typed into Claude; try again in a moment")
        );
    });
}
