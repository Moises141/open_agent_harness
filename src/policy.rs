use crate::models::{Handoff, Task, TaskStatus, ToolMode};
use crate::store::AgentWorkspace;
use anyhow::{Result, anyhow};

#[derive(Debug, Clone)]
pub struct PolicyViolation {
    pub rule: String,
    pub description: String,
    pub agent: Option<String>,
    pub is_blocking: bool,
}

pub struct PolicyEngine;

impl PolicyEngine {
    /// Validates whether an agent has permission to use a declared schema v2 tool.
    pub fn check_tool_access(
        workspace: &AgentWorkspace,
        agent_id: &str,
        tool_id: &str,
    ) -> Result<()> {
        let agent = workspace
            .agents
            .get(agent_id)
            .ok_or_else(|| anyhow!("Unknown agent '{}'", agent_id))?;

        if !agent.tools.iter().any(|t| t == tool_id) {
            return Err(anyhow!(
                "Tool '{}' is not declared in agent '{}' tools list.",
                tool_id,
                agent_id
            ));
        }

        let tool = workspace
            .tools
            .get(tool_id)
            .ok_or_else(|| anyhow!("Unknown tool '{}'", tool_id))?;

        if agent.is_strictly_read_only() && tool.mode != ToolMode::ReadOnly {
            return Err(anyhow!(
                "Least-Privilege Violation: read-only agent '{}' cannot use tool '{}' (mode: {:?}).",
                agent_id,
                tool_id,
                tool.mode
            ));
        }

        if let Some(perms) = &workspace.profile.permissions {
            if tool.mode == ToolMode::Network && perms.network.as_deref() == Some("none") {
                return Err(anyhow!(
                    "Offline Policy Violation: network tool '{}' blocked by profile.permissions.network = none.",
                    tool_id
                ));
            }
            if tool.mode == ToolMode::Exec && perms.shell_commands.as_deref() == Some("denied") {
                return Err(anyhow!(
                    "Permission Violation: exec tool '{}' blocked by profile.permissions.shell_commands = denied.",
                    tool_id
                ));
            }
        }

        Ok(())
    }

    /// Validates whether an agent has permission to write to a target file.
    pub fn check_file_write(
        workspace: &AgentWorkspace,
        agent_id: &str,
        relative_path: &str,
    ) -> Result<()> {
        let agent = workspace
            .agents
            .get(agent_id)
            .ok_or_else(|| anyhow!("Unknown agent '{}'", agent_id))?;

        let normalized = relative_path.replace('\\', "/");

        // Reject path traversal segments before checking rules
        if normalized.split('/').any(|seg| seg == "..") {
            return Err(anyhow!(
                "Path Traversal Violation: File '{}' contains '..' segment.",
                normalized
            ));
        }

        // 1. Check forbidden paths in profile.yaml first (never bypassed by owner == "any")
        if let Some(perms) = &workspace.profile.permissions {
            for forbidden in &perms.forbidden_paths {
                if normalized.contains(forbidden) {
                    return Err(anyhow!(
                        "Hard Stop Violation: File '{}' matches forbidden path '{}' in profile.yaml permissions.",
                        normalized,
                        forbidden
                    ));
                }
            }
        }

        // 2. Check agent's never_writes
        for forbidden in &agent.never_writes {
            let is_match = if forbidden.ends_with('/') {
                normalized.starts_with(forbidden)
            } else {
                normalized == *forbidden || normalized.ends_with(&format!("/{}", forbidden))
            };
            if is_match {
                return Err(anyhow!(
                    "Agent '{}' has '{}' in its never_writes rule list.",
                    agent_id,
                    forbidden
                ));
            }
        }

        // 3. Check protocol ownership
        for (owned_file, owner) in &workspace.protocol.ownership {
            let is_match = if owned_file.ends_with('/') {
                normalized.starts_with(owned_file)
            } else {
                normalized == *owned_file || normalized.ends_with(&format!("/{}", owned_file))
            };

            if is_match {
                if owner == "any" {
                    return Ok(());
                }
                if owner != agent_id {
                    return Err(anyhow!(
                        "Ownership Violation: File '{}' is owned exclusively by '{}'. Agent '{}' is not permitted to write to it.",
                        normalized,
                        owner,
                        agent_id
                    ));
                }
            }
        }

        Ok(())
    }

    /// Checks for hard-stops (e.g. touching dependencies, lockfiles, live db, destructive commands)
    pub fn check_command_safety(workspace: &AgentWorkspace, command: &str) -> Result<()> {
        let cmd = command.trim();

        // 1. Destructive commands
        let destructive_patterns = [
            "drop table",
            "drop database",
            "rm -rf /",
            "rmdir /s /q c:\\",
            "git push --force",
            "git push -f",
            "git reset --hard",
            "format c:",
            "del /f /s /q c:\\",
        ];
        // Collapse repeated whitespace so "rm  -rf /" still matches
        let lower = cmd
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for pattern in destructive_patterns {
            if lower.contains(pattern) {
                return Err(anyhow!(
                    "Hard Stop Violation: Destructive command detected ('{}'). Requires explicit human intervention.",
                    pattern
                ));
            }
        }

        // 2. Live / production database commands
        let prod_indicators = ["prod", "production", "live_db", "main-db-cluster"];
        for ind in prod_indicators {
            if lower.contains(ind)
                && (lower.contains("psql")
                    || lower.contains("mysql")
                    || lower.contains("sqlite3")
                    || lower.contains("mongo"))
            {
                return Err(anyhow!(
                    "Hard Stop Violation: Running commands against live/production databases is strictly forbidden."
                ));
            }
        }

        // 3. Shell allowlist / denylist from profile.yaml
        if let Some(perms) = &workspace.profile.permissions {
            for denied in &perms.shell_denylist {
                let denied_norm = denied
                    .to_lowercase()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !denied_norm.is_empty() && lower.contains(&denied_norm) {
                    return Err(anyhow!(
                        "Permission Violation: Command matches shell_denylist entry '{}'.",
                        denied
                    ));
                }
            }
            if let Some(shell_mode) = &perms.shell_commands {
                if shell_mode == "denied" {
                    return Err(anyhow!(
                        "Hard Stop: Shell command execution is denied by profile.yaml permissions."
                    ));
                }
                if shell_mode == "allowlist" {
                    // Deny-by-default: an empty allowlist must never permit every command.
                    if perms.shell_allowlist.is_empty() {
                        return Err(anyhow!(
                            "Permission Violation: shell_commands is 'allowlist' but shell_allowlist is empty (deny-by-default)."
                        ));
                    }
                    // The command goes to a shell, so chaining or substitution would escape the allowlist
                    if cmd.contains([';', '&', '|', '<', '>', '`', '$', '%', '^', '\n', '\r']) {
                        return Err(anyhow!(
                            "Permission Violation: Shell operators are not allowed in allowlist mode: '{}'",
                            cmd
                        ));
                    }
                    let allowed = perms.shell_allowlist.iter().any(|allowed_cmd| {
                        cmd.strip_prefix(allowed_cmd.as_str()).is_some_and(|rest| {
                            rest.is_empty() || rest.starts_with(char::is_whitespace)
                        })
                    });
                    if !allowed {
                        return Err(anyhow!(
                            "Permission Violation: Command '{}' is not in profile.yaml shell_allowlist: {:?}",
                            cmd,
                            perms.shell_allowlist
                        ));
                    }
                }
            }
        }

        Ok(())
    }

    /// Enforces offline mode restrictions on shell commands
    pub fn check_offline_command(command: &str) -> Result<()> {
        // Strip trailing comments so `# --offline` can never bypass checks
        let without_comment = command
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let tokens: Vec<&str> = without_comment.split_whitespace().collect();
        if tokens.is_empty() {
            return Ok(());
        }

        let has_offline_flag = tokens
            .iter()
            .any(|t| *t == "--offline" || *t == "--no-index");

        // Block curl / wget regardless of flags (e.g. curl -sSL, wget -q)
        if tokens.contains(&"curl") || tokens.contains(&"wget") {
            return Err(anyhow!(
                "Offline Policy Violation: Command uses curl/wget. Offline mode forbids outbound network access."
            ));
        }

        // Check two-token remote actions
        let pair_triggers: &[(&str, &str, bool)] = &[
            ("git", "push", false),
            ("git", "fetch", false),
            ("git", "pull", false),
            ("git", "clone", false),
            ("npm", "publish", false),
            ("npm", "install", true),
            ("npm", "i", true),
            ("pip", "install", true),
            ("pip3", "install", true),
            ("cargo", "add", true),
            ("cargo", "install", true),
            ("gem", "install", false),
            ("go", "get", false),
        ];

        for &(a, b, allow_offline_flag) in pair_triggers {
            let matched = tokens.windows(2).any(|w| w[0] == a && w[1] == b);
            if matched && !(allow_offline_flag && has_offline_flag) {
                return Err(anyhow!(
                    "Offline Policy Violation: Command contains remote network action '{} {}'. Offline mode forbids outbound network access.",
                    a,
                    b
                ));
            }
        }

        Ok(())
    }

    /// Validates handoff compliance
    pub fn validate_handoff(_workspace: &AgentWorkspace, handoff: &Handoff) -> Result<()> {
        // 1. Evidence is mandatory for anything listed under what_is_now_true
        for truth in &handoff.what_is_now_true {
            if truth.evidence.trim().is_empty() {
                return Err(anyhow!(
                    "Handoff Protocol Error: Claim '{}' has no evidence attached. Evidence is mandatory for all items in what_is_now_true.",
                    truth.claim
                ));
            }
        }

        // 2. Invariants must record WHY
        for inv in &handoff.invariants_to_protect {
            if inv.why.trim().is_empty() {
                return Err(anyhow!(
                    "Handoff Protocol Error: Invariant '{}' is missing required 'why' rationale.",
                    inv.invariant
                ));
            }
        }

        Ok(())
    }

    /// Loop guard check on task
    pub fn check_loop_guard(task: &Task) -> Result<()> {
        if task.loop_count >= 2 {
            return Err(anyhow!(
                "Loop Guard Triggered: Task '{}' has reached loop_count {}. Halting automated pipeline and escalating to human & Nora.",
                task.id,
                task.loop_count
            ));
        }
        if task.status == Some(TaskStatus::Escalated) {
            return Err(anyhow!("Task '{}' is in escalated status.", task.id));
        }
        Ok(())
    }

    /// Full audit of the workspace
    pub fn audit_workspace(workspace: &AgentWorkspace) -> Vec<PolicyViolation> {
        let mut violations = Vec::new();

        // 1. Check profile status
        if workspace.profile.status != "confirmed" && !workspace.profile.confirmed_by_human {
            violations.push(PolicyViolation {
                rule: "Profile Status".to_string(),
                description: "profile.yaml is marked incomplete/unconfirmed by human.".to_string(),
                agent: Some("jessica".to_string()),
                is_blocking: false,
            });
        }

        // Check offline network posture in profile
        if let Some(perms) = &workspace.profile.permissions
            && perms.network.as_deref() != Some("none")
        {
            violations.push(PolicyViolation {
                rule: "Offline Security Posture".to_string(),
                description: format!(
                    "profile.permissions.network is '{:?}' instead of 'none'.",
                    perms.network
                ),
                agent: Some("sofia".to_string()),
                is_blocking: false,
            });
        }

        // 2. Check tasks in queue
        for task in &workspace.queue.tasks {
            if task.loop_count >= 2 {
                violations.push(PolicyViolation {
                    rule: "Loop Guard".to_string(),
                    description: format!(
                        "Task '{}' has loop_count >= 2 and should be escalated.",
                        task.id
                    ),
                    agent: Some("nora".to_string()),
                    is_blocking: true,
                });
            }
        }

        // 3. Check handoffs
        for handoff in &workspace.handoffs {
            if let Err(e) = Self::validate_handoff(workspace, handoff) {
                violations.push(PolicyViolation {
                    rule: "Handoff Evidence Standard".to_string(),
                    description: format!("Handoff {:04}: {}", handoff.id, e),
                    agent: Some(handoff.from.clone()),
                    is_blocking: true,
                });
            }
        }

        // 4. Check security findings
        for finding in &workspace.security.findings {
            if finding.status.as_deref() == Some("open")
                && finding.severity.as_deref() == Some("blocking")
            {
                violations.push(PolicyViolation {
                    rule: "Blocking Security Finding".to_string(),
                    description: format!(
                        "Open blocking security finding: {} ({:?})",
                        finding.detail.as_deref().unwrap_or("unknown"),
                        finding.location
                    ),
                    agent: Some("sofia".to_string()),
                    is_blocking: true,
                });
            }
        }

        // 5. Invariants in state.yaml
        for inv in &workspace.state.invariants {
            if inv.why.is_none() || inv.why.as_deref() == Some("") {
                violations.push(PolicyViolation {
                    rule: "Invariant Rationale".to_string(),
                    description: format!(
                        "Invariant '{:?}' in state.yaml is missing rationale (why).",
                        inv.invariant
                    ),
                    agent: Some("edith".to_string()),
                    is_blocking: false,
                });
            }
        }

        violations
    }
}
