//! Built-in tool handler dispatch for schema v2 `.agents/tools/` contracts.
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::policy::PolicyEngine;
use crate::store::AgentWorkspace;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefPayload {
    pub facts: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub unknowns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanPayload {
    pub plan: String,
    #[serde(default)]
    pub assumptions: Option<String>,
    #[serde(default)]
    pub needs_human: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    pub tool_id: String,
    pub agent_id: String,
    pub summary: String,
    pub rendered: String,
    pub data: Value,
}

/// Validates policy access and dispatches a schema v2 tool call to its handler.
pub fn dispatch_tool(
    workspace: &AgentWorkspace,
    agent_id: &str,
    tool_id: &str,
    args: &Value,
) -> Result<ToolOutput> {
    PolicyEngine::check_tool_access(workspace, agent_id, tool_id)?;
    let tool = workspace
        .tools
        .get(tool_id)
        .ok_or_else(|| anyhow!("Unknown tool '{}'", tool_id))?;

    match tool.handler.as_str() {
        "builtin:submit_brief" => submit_brief(agent_id, tool_id, args),
        "builtin:submit_plan" => submit_plan(agent_id, tool_id, args),
        other => Err(anyhow!(
            "Tool handler '{}' for '{}' is not yet implemented",
            other,
            tool_id
        )),
    }
}

/// Handler for `core/submit_brief` (`builtin:submit_brief`).
pub fn submit_brief(agent_id: &str, tool_id: &str, args: &Value) -> Result<ToolOutput> {
    let payload: BriefPayload = serde_json::from_value(args.clone())
        .context("Invalid input for submit_brief: expected { facts, conflicts?, unknowns? }")?;

    let facts: Vec<String> = payload
        .facts
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if facts.is_empty() {
        bail!("submit_brief requires at least one non-empty fact");
    }

    let conflicts: Vec<String> = payload
        .conflicts
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let unknowns: Vec<String> = payload
        .unknowns
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let mut rendered = String::from("## Context Brief\n\n### Facts\n");
    for f in &facts {
        rendered.push_str(&format!("- {}\n", f));
    }
    rendered.push_str("\n### Conflicts\n");
    if conflicts.is_empty() {
        rendered.push_str("- None\n");
    } else {
        for c in &conflicts {
            rendered.push_str(&format!("- {}\n", c));
        }
    }
    rendered.push_str("\n### Unknowns\n");
    if unknowns.is_empty() {
        rendered.push_str("- None\n");
    } else {
        for u in &unknowns {
            rendered.push_str(&format!("- {}\n", u));
        }
    }

    Ok(ToolOutput {
        tool_id: tool_id.to_string(),
        agent_id: agent_id.to_string(),
        summary: format!(
            "Submitted brief: {} fact(s), {} conflict(s), {} unknown(s)",
            facts.len(),
            conflicts.len(),
            unknowns.len()
        ),
        rendered,
        data: json!({
            "facts": facts,
            "conflicts": conflicts,
            "unknowns": unknowns,
        }),
    })
}

/// Handler for `core/submit_plan` (`builtin:submit_plan`).
pub fn submit_plan(agent_id: &str, tool_id: &str, args: &Value) -> Result<ToolOutput> {
    let payload: PlanPayload = serde_json::from_value(args.clone())
        .context("Invalid input for submit_plan: expected { plan, assumptions?, needs_human? }")?;

    let plan = payload.plan.trim().to_string();
    if plan.is_empty() {
        bail!("submit_plan requires a non-empty plan");
    }

    let assumptions = payload
        .assumptions
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let needs_human = payload
        .needs_human
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut rendered = format!("## Plan\n\n{}\n", plan);
    if let Some(a) = &assumptions {
        rendered.push_str(&format!("\n### Assumptions\n{}\n", a));
    }
    if let Some(q) = &needs_human {
        rendered.push_str(&format!("\n### Needs Human\n{}\n", q));
    }

    Ok(ToolOutput {
        tool_id: tool_id.to_string(),
        agent_id: agent_id.to_string(),
        summary: if needs_human.is_some() {
            "Submitted plan (needs human input)".to_string()
        } else {
            "Submitted plan".to_string()
        },
        rendered,
        data: json!({
            "plan": plan,
            "assumptions": assumptions,
            "needs_human": needs_human,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clara_can_submit_brief_and_rejects_empty_facts() {
        let ws = AgentWorkspace::load(None).expect("Workspace should load");
        let ok = dispatch_tool(
            &ws,
            "clara",
            "core/submit_brief",
            &json!({
                "facts": ["src/store.rs: loads skills and tools"],
                "conflicts": [],
                "unknowns": []
            }),
        );
        assert!(
            ok.is_ok(),
            "Expected submit_brief to succeed: {:?}",
            ok.err()
        );

        let empty = dispatch_tool(
            &ws,
            "clara",
            "core/submit_brief",
            &json!({ "facts": ["   "] }),
        );
        assert!(empty.is_err());
    }

    #[test]
    fn iris_can_submit_plan_and_rejects_empty_plan() {
        let ws = AgentWorkspace::load(None).expect("Workspace should load");
        let ok = dispatch_tool(
            &ws,
            "iris",
            "core/submit_plan",
            &json!({
                "plan": "1. Add tool handler\n2. Wire unit tests",
                "assumptions": "No new dependencies required",
                "needs_human": ""
            }),
        );
        assert!(
            ok.is_ok(),
            "Expected submit_plan to succeed: {:?}",
            ok.err()
        );

        let empty = dispatch_tool(&ws, "iris", "core/submit_plan", &json!({ "plan": "  " }));
        assert!(empty.is_err());
    }

    #[test]
    fn cross_agent_tool_access_is_denied() {
        let ws = AgentWorkspace::load(None).expect("Workspace should load");
        assert!(dispatch_tool(&ws, "clara", "core/submit_plan", &json!({ "plan": "x" })).is_err());
        assert!(
            dispatch_tool(&ws, "iris", "core/submit_brief", &json!({ "facts": ["x"] })).is_err()
        );
    }
}
