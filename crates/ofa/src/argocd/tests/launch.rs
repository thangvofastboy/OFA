use super::*;

fn launch(action: Action) -> Launch {
    Launch {
        action,
        app: "api".into(),
    }
}

#[test]
fn no_value_is_ever_part_of_the_line() {
    for action in [Action::Details, Action::Diff, Action::Sync] {
        let launch = launch(action);
        let line = launch.line();
        assert!(line.starts_with("sh -c 'argocd app "), "{line}");
        assert!(line.contains("\"$OFA_ARGO_APP\""), "{line}");
        assert!(!line.contains("api"), "{line}");
        let env = launch.env().unwrap();
        assert_eq!(env.get("OFA_ARGO_APP").map(String::as_str), Some("api"));
    }
}

#[test]
fn each_action_runs_its_own_command() {
    assert!(launch(Action::Details).line().contains("argocd app get"));
    assert!(launch(Action::Diff).line().contains("argocd app diff"));
    assert!(launch(Action::Sync).line().contains("argocd app sync"));
    assert_eq!(launch(Action::Sync).label(), "sync api");
}

#[test]
fn only_argo_names_reach_a_tab() {
    assert!(valid_name("api") && valid_name("web-1.prod_x"));
    for bad in ["", "-rf", "a b", "a;b", "a/b", &"x".repeat(254)] {
        assert!(!valid_name(bad), "{bad:?}");
        let mut launch = launch(Action::Sync);
        launch.app = bad.to_owned();
        assert!(matches!(launch.env(), Err(Error::Name(_))), "{bad:?}");
    }
}
