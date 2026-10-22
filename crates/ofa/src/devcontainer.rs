#![allow(dead_code)]

//! Instant Devcontainer and isolated Docker sandbox manager for worktree agents.
//!
//! Generates and manages containerized sandboxes so that autonomous agents can
//! build, execute, and test code without polluting or conflicting with the host environment.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Volume or bind mount mapping from host to sandbox.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxMount {
    pub host_path: String,
    pub container_path: String,
    pub read_only: bool,
}

impl SandboxMount {
    pub fn new(
        host_path: impl Into<String>,
        container_path: impl Into<String>,
        read_only: bool,
    ) -> Self {
        Self {
            host_path: host_path.into(),
            container_path: container_path.into(),
            read_only,
        }
    }
}

/// Resource and networking constraints for a spawned sandbox container.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DevcontainerConfig {
    pub image: String,
    pub mounts: Vec<SandboxMount>,
    pub forward_ports: Vec<u16>,
    pub env_vars: Vec<(String, String)>,
    pub memory_limit_mb: Option<u64>,
    pub cpu_limit: Option<f32>,
    pub post_create_command: Option<String>,
}

impl Default for DevcontainerConfig {
    fn default() -> Self {
        Self {
            image: "mcr.microsoft.com/devcontainers/base:ubuntu".to_string(),
            mounts: Vec::new(),
            forward_ports: Vec::new(),
            env_vars: Vec::new(),
            memory_limit_mb: Some(4096), // 4GB cap
            cpu_limit: Some(2.0),        // 2 cores cap
            post_create_command: None,
        }
    }
}

/// Devcontainer command builder and lifecycle manager.
pub struct DevcontainerManager;

impl DevcontainerManager {
    /// Builds `docker run` argument vector with resource isolation and workspace mounts.
    pub fn build_spawn_args(
        config: &DevcontainerConfig,
        container_name: &str,
        worktree_path: &str,
    ) -> Vec<String> {
        let mut args = vec![
            "run".to_string(),
            "-d".to_string(),
            "--rm".to_string(),
            "--name".to_string(),
            container_name.to_string(),
        ];

        // Bind mount current worktree as /workspace
        args.push("-v".to_string());
        args.push(format!("{worktree_path}:/workspace:rw"));
        args.push("-w".to_string());
        args.push("/workspace".to_string());

        // Custom mounts
        for m in &config.mounts {
            let mode = if m.read_only { "ro" } else { "rw" };
            args.push("-v".to_string());
            args.push(format!("{}:{}:{}", m.host_path, m.container_path, mode));
        }

        // Forward ports
        for port in &config.forward_ports {
            args.push("-p".to_string());
            args.push(format!("{port}:{port}"));
        }

        // Environment variables
        for (k, v) in &config.env_vars {
            args.push("-e".to_string());
            args.push(format!("{k}={v}"));
        }

        // Resource constraints
        if let Some(mem) = config.memory_limit_mb {
            args.push(format!("--memory={}m", mem));
        }
        if let Some(cpus) = config.cpu_limit {
            args.push(format!("--cpus={:.2}", cpus));
        }

        // Image and sleep loop to keep daemon container running
        args.push(config.image.clone());
        args.push("sleep".to_string());
        args.push("infinity".to_string());

        args
    }

    /// Builds `docker exec` argument vector for running a command inside the sandbox.
    pub fn build_exec_args(container_name: &str, command: &[String]) -> Vec<String> {
        let mut args = vec![
            "exec".to_string(),
            "-i".to_string(),
            container_name.to_string(),
        ];
        args.extend(command.iter().cloned());
        args
    }

    /// Builds `docker stop` argument vector to tear down the sandbox.
    pub fn build_teardown_args(container_name: &str) -> Vec<String> {
        vec![
            "stop".to_string(),
            "-t".to_string(),
            "2".to_string(),
            container_name.to_string(),
        ]
    }
}
