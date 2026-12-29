use crate::policy::PolicyEngine;
use crate::store::AgentWorkspace;
use anyhow::Result;
use std::process::Command;
use std::time::Instant;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub command: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
}

pub struct SandboxRunner;

impl SandboxRunner {
    /// Executes a shell command within the policy constraints of profile.yaml.
    pub fn run_command(workspace: &AgentWorkspace, command: &str) -> Result<CommandOutput> {
        Self::run_command_ext(workspace, command, true)
    }

    /// Executes a shell command with explicit offline toggle
    pub fn run_command_ext(
        workspace: &AgentWorkspace,
        command: &str,
        offline: bool,
    ) -> Result<CommandOutput> {
        // Enforce safety & hard-stops
        PolicyEngine::check_command_safety(workspace, command)?;
        if offline {
            PolicyEngine::check_offline_command(command)?;
        }

        let start = Instant::now();
        let cargo_home = workspace.root_dir.join(".cargo_home");

        let mut cmd = if cfg!(target_os = "windows") {
            let mut c = Command::new("cmd.exe");
            c.args(["/C", command]);
            c
        } else {
            let mut c = Command::new("sh");
            c.arg("-c").arg(command);
            c
        };

        cmd.current_dir(&workspace.root_dir);
        if cargo_home.exists() {
            cmd.env("CARGO_HOME", &cargo_home);
        }

        if offline {
            cmd.env("CARGO_NET_OFFLINE", "true");
            cmd.env("PIP_NO_INDEX", "1");
            cmd.env("NPM_CONFIG_OFFLINE", "true");
            cmd.env("OFFLINE_MODE", "1");
        }

        let output = cmd.output()?;
        let duration_ms = start.elapsed().as_millis();

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        Ok(CommandOutput {
            command: command.to_string(),
            exit_code,
            stdout,
            stderr,
            duration_ms,
        })
    }
}
