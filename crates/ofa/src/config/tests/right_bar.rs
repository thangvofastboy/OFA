use super::*;

#[test]
fn the_quick_access_bar_is_off_until_turned_on() -> anyhow::Result<()> {
    assert!(!Config::parse("")?.right_bar.show);
    assert!(Config::parse("[right_bar]\nshow = true\n")?.right_bar.show);
    Ok(())
}

#[test]
fn an_unknown_key_in_the_bar_table_is_refused() {
    assert!(Config::parse("[right_bar]\nwidth = 40\n").is_err());
}

#[test]
fn every_icon_shows_until_its_own_key_hides_it() -> anyhow::Result<()> {
    let shown = Config::parse("[right_bar]\nshow = true\n")?.right_bar;
    // Pinned: the integration icons start off, so no one without the tool
    // sees them; every other icon starts on.
    let off_by_default = [
        RightBarItem::Kubernetes,
        RightBarItem::ArgoCd,
        RightBarItem::Grafana,
    ];
    for &item in RightBarItem::ALL {
        let on = !off_by_default.contains(&item);
        assert_eq!(item.default_shown(), on, "{}", item.key());
        assert_eq!(shown.shows(item), on, "{}", item.key());
    }
    let hidden = Config::parse(
        "[right_bar]\nshow = true\nzen = false\nkubernetes = true\nargocd = true\ngrafana = true\n",
    )?
    .right_bar;
    for &item in RightBarItem::ALL {
        assert_eq!(
            hidden.shows(item),
            item != RightBarItem::Zen,
            "{}",
            item.key()
        );
    }
    Ok(())
}

#[test]
fn every_icon_key_and_id_is_unique() {
    let mut keys = std::collections::HashSet::new();
    for &item in RightBarItem::ALL {
        assert!(keys.insert(item.key()), "duplicate {}", item.key());
        assert_eq!(item.id(), format!("right-bar-{}", item.key()));
    }
}
