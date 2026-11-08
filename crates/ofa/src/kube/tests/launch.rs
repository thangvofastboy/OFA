use super::*;

fn launch(action: Action) -> Launch {
    Launch {
        action,
        context: "do-nyc3-dev".into(),
        namespace: "kube-system".into(),
        pod: "api-7d9".into(),
    }
}

#[test]
fn no_value_is_ever_part_of_the_line() {
    for action in [Action::Logs, Action::Shell, Action::Describe] {
        let launch = launch(action);
        let line = launch.line();
        assert!(line.starts_with("sh -c 'kubectl "), "{line}");
        for value in ["do-nyc3-dev", "kube-system", "api-7d9"] {
            assert!(!line.contains(value), "{action:?}: {line}");
        }
        let env = launch.env().unwrap();
        assert_eq!(
            env.get("OFA_K8S_CONTEXT").map(String::as_str),
            Some("do-nyc3-dev")
        );
        assert_eq!(
            env.get("OFA_K8S_NAMESPACE").map(String::as_str),
            Some("kube-system")
        );
        assert_eq!(env.get("OFA_K8S_POD").map(String::as_str), Some("api-7d9"));
    }
}

#[test]
fn each_action_runs_its_own_command() {
    assert!(
        launch(Action::Logs)
            .line()
            .contains("kubectl logs -f --tail=200")
    );
    assert!(launch(Action::Shell).line().contains("kubectl exec -it"));
    assert!(
        launch(Action::Describe)
            .line()
            .contains("kubectl describe pod")
    );
    assert_eq!(launch(Action::Logs).label(), "logs api-7d9");
}

#[test]
fn only_kubernetes_names_reach_a_tab() {
    assert!(launch(Action::Logs).validate().is_ok());
    for bad in ["-rf", "Api", "", "a b", "a;b", "x".repeat(254).as_str()] {
        let mut launch = launch(Action::Logs);
        launch.pod = bad.to_owned();
        assert!(matches!(launch.validate(), Err(Error::Name(_))), "{bad:?}");
        assert!(launch.env().is_err(), "env checks too: {bad:?}");
    }
    let mut launch = launch(Action::Shell);
    launch.namespace = "--all".into();
    assert!(launch.validate().is_err());
    assert!(valid_name("kube-system") && valid_name("api-7d9.x") && valid_name("a"));
    assert!(!valid_name("a-") && !valid_name(".a"));
}
