//! Draft mode: each agent's model reply is saved to the canvas and handed to the next agent.
use anyhow::{Result, anyhow, bail};

use crate::canvas;
use crate::llm::{LlmRouter, ModelsConfig};
use crate::models::*;
use crate::orchestrator::Orchestrator;
use crate::policy::PolicyEngine;
use crate::store::AgentWorkspace;

/// Runs one agent's turn on the local llama.cpp servers. On any model failure the task is left untouched.
pub async fn draft_step(workspace: &mut AgentWorkspace, task_id: &str) -> Result<String> {
    draft_step_with(workspace, task_id, false).await
}

/// Like `draft_step`, but `allow_online` tries the API key providers first.
pub async fn draft_step_with(
    workspace: &mut AgentWorkspace,
    task_id: &str,
    allow_online: bool,
) -> Result<String> {
    let task = workspace
        .queue
        .tasks
        .iter()
        .find(|t| t.id == task_id)
        .cloned()
        .ok_or_else(|| anyhow!("Task '{}' not found", task_id))?;
    PolicyEngine::check_loop_guard(&task)?;
    let agent_id = task
        .current_agent()
        .ok_or_else(|| anyhow!("Task '{}' has no active agent", task_id))?
        .to_string();
    let agent = workspace
        .agents
        .get(&agent_id)
        .ok_or_else(|| anyhow!("Unknown agent '{}'", agent_id))?;
    let request = task.request.clone().unwrap_or_default();

    let note = format!("{} draft", task.id);
    let previous = canvas::load(&workspace.agents_dir)?
        .items
        .into_iter()
        .rev()
        .find(|i| i.note == note && workspace.agents_dir.join("canvas").join(&i.file).is_file());
    let mut prompt = format!(
        "You are {}, {}.\nTask: {}\n\n",
        agent.name(),
        agent.role(),
        request
    );
    match &previous {
        Some(item) => {
            let text =
                std::fs::read_to_string(workspace.agents_dir.join("canvas").join(&item.file))?;
            prompt.push_str(&format!(
                "Current draft by {}:\n\n{}\n\nImprove it. Reply with only the complete revised piece.",
                item.from, text
            ));
        }
        None => prompt.push_str("Write the complete piece. Reply with only the content."),
    }

    let router = LlmRouter::new(ModelsConfig::load(&workspace.agents_dir));
    let (reply, backend) = router.draft(&prompt, allow_online).await?;
    let content = strip_fence(&reply);
    if content.is_empty() {
        bail!("The model returned an empty draft");
    }

    let lower = request.to_lowercase();
    let is_web = ["website", "web page", "webpage", "html"]
        .iter()
        .any(|w| lower.contains(w));
    let ext = if is_web { "html" } else { "md" };
    let tmp = std::env::temp_dir().join(format!(
        "{}-{}-{}.{}",
        task.id,
        agent_id,
        std::process::id(),
        ext
    ));
    std::fs::write(&tmp, format!("{}\n", content))?;
    let saved = canvas::put(workspace, &agent_id, &tmp, &note);
    let _ = std::fs::remove_file(&tmp);
    let item = saved?;

    let next = task
        .assigned
        .get(task.current_agent_index + 1)
        .cloned()
        .unwrap_or_else(|| "human".to_string());
    let file = format!("canvas/{}", item.file);
    let handoff = Handoff {
        id: workspace.next_handoff_id(),
        from: agent_id.clone(),
        to: vec![next.clone()],
        task: request,
        what_changed: vec![ChangedItem {
            file: file.clone(),
            summary: format!("Draft from {}", backend),
        }],
        what_is_now_true: vec![TruthClaim {
            claim: "A draft was saved; its quality has not been verified".to_string(),
            evidence: format!("{} ({} bytes)", file, content.len()),
        }],
        what_remains: vec!["Human review".to_string()],
        open_questions: Vec::new(),
        evidence: vec![file.clone()],
        invariants_to_protect: Vec::new(),
    };
    workspace.write_handoff(&handoff)?;
    Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
    Ok(format!(
        "{} saved {} and handed off to {}",
        agent_id, file, next
    ))
}

/// Removes a Markdown code fence that wraps the whole reply.
fn strip_fence(reply: &str) -> &str {
    let text = reply.trim();
    text.strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"))
        .and_then(|rest| rest.split_once('\n'))
        .map_or(text, |(_, body)| body.trim())
}
