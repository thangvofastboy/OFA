use super::*;

#[test]
fn task_roles_merge_over_the_built_in_table_key_by_key() -> anyhow::Result<()> {
    let config = Config::parse(
        "[tasks]\nmax_running = 5\n[tasks.roles]\ndesign = 'gemini'\ntest = 'codex:o4'\n",
    )?;
    assert_eq!(config.tasks.max_running, Some(5));
    assert_eq!(config.tasks.max_total, None);
    let roles = config.tasks.roles();
    assert_eq!(roles["design"], "gemini");
    assert_eq!(roles["test"], "codex:o4");
    assert_eq!(roles["plan"], "claude:opus");
    assert_eq!(roles["code"], "claude:sonnet");
    assert_eq!(roles["review"], "claude:opus");
    Ok(())
}

#[test]
fn task_roles_default_to_the_built_in_table() -> anyhow::Result<()> {
    let roles = Config::parse("")?.tasks.roles();
    let expected: Vec<(&str, &str)> = crate::config::tasks::DEFAULT_ROLES.to_vec();
    let found: Vec<(&str, &str)> = roles
        .iter()
        .map(|(role, agent)| (role.as_str(), agent.as_str()))
        .collect();
    assert_eq!(found, expected);
    Ok(())
}

#[test]
fn task_limits_below_one_are_refused() {
    for key in ["max_running", "max_total", "max_depth"] {
        assert!(
            Config::parse(&format!("[tasks]\n{key} = 0\n")).is_err(),
            "{key}"
        );
        assert!(Config::parse(&format!("[tasks]\n{key} = 1\n")).is_ok());
    }
}

#[test]
fn task_kinds_are_kept_as_herdr_names_them() -> anyhow::Result<()> {
    let config = Config::parse(
        "[tasks]\nallowed_kinds = ['Claude', 'CODEX']\n[tasks.roles]\nreview = 'Claude:Opus'\n",
    )?;
    assert_eq!(
        config.tasks.allowed_kinds.as_deref(),
        Some(["claude".to_owned(), "codex".to_owned()].as_slice())
    );
    // Only the kind is normalised; the model is the provider's name.
    assert_eq!(config.tasks.roles()["review"], "claude:Opus");
    Ok(())
}

#[test]
fn unknown_task_kinds_and_bad_roles_are_refused() {
    for text in [
        "[tasks]\nallowed_kinds = ['vim']\n",
        "[tasks.roles]\nreview = 'vim'\n",
        "[tasks.roles]\nreview = 'claude:-x'\n",
        "[tasks.roles]\nReview = 'claude'\n",
        "[tasks.roles]\n'a/b' = 'claude'\n",
    ] {
        assert!(Config::parse(text).is_err(), "{text}");
    }
}
