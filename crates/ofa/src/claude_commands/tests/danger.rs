//! Rule 3: danger and `idle_only` come from the final text, rule 4 refuses
//! secret commands.
use super::*;

fn danger_of(group: Group, text: &str) -> Danger {
    judge(group, text.to_owned()).unwrap().danger
}

#[test]
fn danger_is_worked_out_from_the_words() {
    use Group::*;
    for (group, text) in [
        (Profile, "/profile delete x"),
        (Profile, "/profile cleanup --force"),
        (Profile, "/profile swap x --force"),
        (Profile, "/profile import x"),
        (Profile, "/profile dedupe --apply"),
        (Profile, "/profile upgrade"),
        (Mods, "/mods changelog write"),
        (Mods, "/mods undo"),
        (Mods, "/mods update"),
        (Tutien, "/tutien reset"),
        (Tutien, "/tutien reset confirm"),
        (Tutien, "/tutien update"),
        (Tutien, "/tutien doi-ten x"),
        (Profile, "/profile codex delete x"),
        (Profile, "/profile agy delete x"),
        (Profile, "/profile opencode delete x"),
        (Profile, "/profile unschedule"),
        (Profile, "/profile share x"),
        (Tutien, "/tutien doi-phap-bao e"),
        (Tutien, "/tutien tong roi"),
        (Tutien, "/tutien tong duoi x"),
        (Tutien, "/tutien ban huy"),
        (Tutien, "/tutien dao-lu huy"),
        (Tutien, "/tutien su-do huy"),
        (Tutien, "/tutien cong-phap tay-tuy"),
        (Profile, "/profile codex use x"),
        (Profile, "/profile agy save x"),
        (Profile, "/profile opencode use x"),
        (Profile, "/profile autoupdate"),
    ] {
        assert_eq!(danger_of(group, text), Danger::Destructive, "{text}");
    }
    for (group, text) in [
        (Tutien, "/tutien mua x"),
        (Tutien, "/tutien luyen-dan ho-the"),
        (Tutien, "/tutien uong-dan toc-tu"),
        (Profile, "/profile settings set auto.threshold 90"),
        (Mods, "/mods secrets"),
        (Mods, "/mods guard"),
        (Mods, "/mods branchlock"),
        (Mods, "/mods handoff x"),
        (Mods, "/mods unrule 1"),
        (Mods, "/mods budget off"),
        (Profile, "/profile verify"),
        (Tutien, "/tutien hinh xoa"),
        // Prose that is kept: the rule in the system prompt, the note and
        // TODO in their lists, the persona's lines on this machine.
        (Mods, "/mods rule always run tests"),
        (Mods, "/mods note check the logs"),
        (Mods, "/mods todo write docs"),
        (Tutien, "/tutien persona tuy-chinh calm and wise"),
    ] {
        assert_eq!(danger_of(group, text), Danger::Confirm, "{text}");
    }
    for (group, text) in [
        (Profile, "/profile list"),
        (Profile, "/profile cleanup"),
        (Profile, "/profile codex list"),
        (Profile, "/profile settings"),
        (Mods, "/mods budget 5"),
        (Tutien, "/tutien tong"),
        (Tutien, "/tutien cong-phap"),
        (Mods, "/mods changelog"),
        (Mods, "/mods stats"),
        (Mods, "/mods write changelog"),
        (Tutien, "/tutien status"),
        // Searching keeps nothing; bare `note` and `todo` open their board.
        (Mods, "/mods note"),
        (Mods, "/mods todo"),
        (Mods, "/mods find error"),
        (Tutien, "/tutien persona luoi-bieng"),
        // `update` and `undo` are destructive only where that group says so.
        (Profile, "/profile undo"),
    ] {
        assert_eq!(danger_of(group, text), Danger::None, "{text}");
    }
}

#[test]
fn a_row_and_its_text_agree_on_waiting_danger_and_host() {
    for row in all() {
        let values: Vec<_> = row.slots.iter().map(|slot| sample(slot.kind)).collect();
        let rendered = render(row, &values).unwrap();
        assert_eq!(rendered.danger, row.danger(), "{}", row.id);
        if row.is_custom() {
            continue;
        }
        assert_eq!(rendered.idle_only, row.idle_only(), "{}", row.id);
        assert_eq!(rendered.host_desktop, row.host_desktop(), "{}", row.id);
    }
    assert!(row("mods.standup").host_desktop());
    assert!(!row("profile.custom").host_desktop());
}

#[test]
fn every_excluded_word_is_refused_for_its_group() {
    for &group in Group::ALL {
        for word in group.words().excluded {
            let text = format!("{} {word} x", group.prefix());
            assert!(
                matches!(judge(group, text), Err(Error::Excluded { .. })),
                "{word}"
            );
        }
    }
    // A word excluded by one group is ordinary in another.
    assert!(judge(Group::Mods, "/mods export".to_owned()).is_ok());
}

#[test]
fn commands_that_run_programs_or_print_secrets_are_refused() {
    let refused =
        |group, text: &str| matches!(judge(group, text.to_owned()), Err(Error::Excluded { .. }));
    assert!(refused(Group::Profile, "/profile run work -- sh"));
    assert!(refused(Group::Tutien, "/tutien lien-ket"));
    // `check <command>` stores a shell command; only `run` and `off` are typed.
    for text in [
        "/mods check",
        "/mods check make",
        "/mods CHECK x",
        "/mods check runx",
        "/mods check run rm -rf .",
        "/mods check off now",
        "/mods check RUN",
        "/mods CHECK run",
    ] {
        assert!(refused(Group::Mods, text), "{text}");
    }
    for text in ["/mods check run", "/mods check off", "/mods autocheck"] {
        assert!(!refused(Group::Mods, text), "{text}");
    }
}

#[test]
fn host_desktop_comes_from_the_first_word() {
    let host = |group, text: &str| judge(group, text.to_owned()).unwrap().host_desktop;
    for text in [
        "/profile web",
        "/profile web --port 9000",
        "/profile dashboard",
        "/profile folder",
        "/profile completion zsh",
    ] {
        assert!(host(Group::Profile, text), "{text}");
    }
    for text in [
        "/mods web",
        "/mods copy 2",
        "/mods sel",
        "/mods standup",
        "/mods changelog",
        "/mods changelog write",
    ] {
        assert!(host(Group::Mods, text), "{text}");
    }
    assert!(host(Group::Tutien, "/tutien web stop"));
    assert!(!host(Group::Profile, "/profile list"));
    assert!(!host(Group::Tutien, "/tutien status"));
    // Typed through Custom too.
    assert!(
        rendered("profile.custom", &["dashboard"])
            .unwrap()
            .host_desktop
    );
}

#[test]
fn a_switch_is_read_case_sensitively_like_claude_swap() {
    let idle = |text: &str| judge(Group::Profile, text.to_owned()).unwrap().idle_only;
    assert!(idle("/profile List"));
    assert!(!idle("/profile list"));
    assert!(idle("/profile auto check"));
    assert!(!idle("/profile auto"));
    assert!(idle("/profile upgrade"));
    assert!(idle("/profile autoupdate"));
}

#[test]
fn the_planned_rows_wait_for_an_idle_agent() {
    for id in [
        "mods.accounts",
        "mods.accounts_swap",
        "mods.undo",
        "mods.update",
        "profile.swap",
        "profile.swap_next",
        "profile.undo",
        "profile.upgrade",
        "tutien.update",
    ] {
        let row = row(id);
        let values: Vec<_> = row.slots.iter().map(|slot| sample(slot.kind)).collect();
        assert!(render(row, &values).unwrap().idle_only, "{id}");
        assert!(row.idle_only(), "{id}");
    }
    assert!(!row("profile.list").idle_only());
    assert!(!row("profile.custom").idle_only());
    assert!(!rendered("profile.list", &[]).unwrap().idle_only);
    assert!(!rendered("mods.stats", &[]).unwrap().idle_only);
}
