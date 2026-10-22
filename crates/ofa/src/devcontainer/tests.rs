use super::*;

#[test]
fn default_config_has_sensible_caps() {
    let cfg = DevcontainerConfig::default();
    assert_eq!(cfg.memory_limit_mb, Some(4096));
    assert_eq!(cfg.cpu_limit, Some(2.0));
    assert!(cfg.image.contains("base:ubuntu"));
}

#[test]
fn build_spawn_args_includes_worktree_mount_and_cgroups() {
    let mut cfg = DevcontainerConfig::default();
    cfg.forward_ports.push(3000);
    cfg.env_vars
        .push(("RUST_LOG".to_string(), "debug".to_string()));
    cfg.mounts
        .push(SandboxMount::new("/host/cache", "/root/.cache", false));

    let args = DevcontainerManager::build_spawn_args(
        &cfg,
        "ofa-agent-worker-1",
        "/home/user/project/.worktrees/wt-1",
    );

    assert!(args.contains(&"run".to_string()));
    assert!(args.contains(&"--rm".to_string()));
    assert!(args.contains(&"ofa-agent-worker-1".to_string()));
    assert!(args.contains(&"/home/user/project/.worktrees/wt-1:/workspace:rw".to_string()));
    assert!(args.contains(&"/host/cache:/root/.cache:rw".to_string()));
    assert!(args.contains(&"3000:3000".to_string()));
    assert!(args.contains(&"RUST_LOG=debug".to_string()));
    assert!(args.contains(&"--memory=4096m".to_string()));
    assert!(args.contains(&"--cpus=2.00".to_string()));
}

#[test]
fn build_exec_and_teardown_args() {
    let cmd = vec!["cargo".to_string(), "test".to_string()];
    let exec_args = DevcontainerManager::build_exec_args("ofa-box", &cmd);
    assert_eq!(exec_args, vec!["exec", "-i", "ofa-box", "cargo", "test"]);

    let stop_args = DevcontainerManager::build_teardown_args("ofa-box");
    assert_eq!(stop_args, vec!["stop", "-t", "2", "ofa-box"]);
}
