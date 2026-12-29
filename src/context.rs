use crate::models::{AgentDefinition, Handoff, Task};
use crate::store::AgentWorkspace;
use crate::yaml;
use anyhow::Result;

pub struct ContextBuilder;

impl ContextBuilder {
    /// Compiles the full prompt context for a specific agent and task,
    /// strictly adhering to `protocol.yaml`'s `read_order` and injecting
    /// only the active agent's resolved v2 skills and tools.
    pub fn build_prompt(
        workspace: &AgentWorkspace,
        agent: &AgentDefinition,
        task: Option<&Task>,
        relevant_handoff: Option<&Handoff>,
    ) -> Result<String> {
        let mut prompt = String::new();

        // System prompt banner
        prompt.push_str(
            "================================================================================\n",
        );
        prompt.push_str(&format!(
            "AGENT IDENTITY: {} (ID: {}, Role: {})\n",
            agent.name(),
            agent.id(),
            agent.role()
        ));
        prompt.push_str(
            "================================================================================\n\n",
        );
        prompt.push_str(&agent.system_prompt);
        prompt.push_str("\n\n");

        // Resolved v2 Skills (lazy: only this agent's skills)
        let skill_refs = agent.skill_refs();
        if !skill_refs.is_empty() {
            prompt.push_str("--------------------------------------------------------------------------------\n");
            prompt.push_str("LOADED SKILLS\n");
            prompt.push_str("--------------------------------------------------------------------------------\n\n");
            for skill_id in skill_refs {
                if let Some(skill) = workspace.skills.get(skill_id) {
                    prompt.push_str(&format!("### {} ({})\n", skill.name, skill.id));
                    if !skill.description.is_empty() {
                        prompt.push_str(&format!("{}\n", skill.description));
                    }
                    if !skill.prompt.is_empty() {
                        prompt.push_str(&skill.prompt);
                        if !skill.prompt.ends_with('\n') {
                            prompt.push('\n');
                        }
                    }
                    prompt.push('\n');
                }
            }
        }

        // Resolved v2 Tools (lazy: only this agent's declared tools)
        if !agent.tools.is_empty() {
            prompt.push_str("--------------------------------------------------------------------------------\n");
            prompt.push_str("ALLOWED TOOLS\n");
            prompt.push_str("--------------------------------------------------------------------------------\n\n");
            for tool_id in &agent.tools {
                if let Some(tool) = workspace.tools.get(tool_id) {
                    prompt.push_str(&format!(
                        "- `{}` (mode: {:?}, handler: `{}`): {}\n",
                        tool.id, tool.mode, tool.handler, tool.description
                    ));
                }
            }
            prompt.push('\n');
        }

        prompt.push_str(
            "--------------------------------------------------------------------------------\n",
        );
        prompt.push_str("SYSTEM CONTEXT (Follows protocol.yaml read_order)\n");
        prompt.push_str(
            "--------------------------------------------------------------------------------\n\n",
        );

        // 1. protocol.yaml
        prompt.push_str("### 1. PROTOCOL (.agents/protocol.yaml)\n");
        let protocol_val = serde_json::to_value(&workspace.protocol)?;
        prompt.push_str(&yaml::to_yaml_string(&protocol_val));
        prompt.push_str("\n\n");

        // 2. profile.yaml
        prompt.push_str("### 2. PROFILE (.agents/profile.yaml)\n");
        let profile_val = serde_json::to_value(&workspace.profile)?;
        prompt.push_str(&yaml::to_yaml_string(&profile_val));
        prompt.push_str("\n\n");

        // 3. state.yaml
        prompt.push_str("### 3. STATE & INVARIANTS (.agents/state.yaml)\n");
        let state_val = serde_json::to_value(&workspace.state)?;
        prompt.push_str(&yaml::to_yaml_string(&state_val));
        prompt.push_str("\n\n");

        // 4. queue.yaml
        prompt.push_str("### 4. QUEUE (.agents/queue.yaml)\n");
        let queue_val = serde_json::to_value(&workspace.queue)?;
        prompt.push_str(&yaml::to_yaml_string(&queue_val));
        prompt.push_str("\n\n");

        // 5. Relevant Handoff
        if let Some(handoff) = relevant_handoff {
            prompt.push_str(&format!(
                "### 5. LATEST HANDOFF (Handoff {:04} from {})\n",
                handoff.id, handoff.from
            ));
            let handoff_val = serde_json::to_value(handoff)?;
            prompt.push_str(&yaml::to_yaml_string(&handoff_val));
            prompt.push_str("\n\n");
        }

        // Canvas index only; agents open the files they need
        let pool = crate::canvas::load(&workspace.agents_dir)?;
        if !pool.items.is_empty() {
            prompt.push_str("### SHARED CANVAS (.agents/canvas/)\n");
            prompt.push_str(&yaml::to_yaml_string(&serde_json::to_value(&pool)?));
            prompt.push_str("\n\n");
        }

        // 6. Current Task Assignment
        if let Some(t) = task {
            prompt.push_str("================================================================================\n");
            prompt.push_str(&format!("ACTIVE TASK ASSIGNMENT: {}\n", t.id));
            prompt.push_str("================================================================================\n");
            prompt.push_str(&format!(
                "Request: {}\n",
                t.request.as_deref().unwrap_or("No description")
            ));
            prompt.push_str(&format!(
                "Size: {}\n",
                t.size
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "unassigned".to_string())
            ));
            prompt.push_str(&format!("Pipeline: {}\n", t.assigned.join(" -> ")));
            prompt.push_str(&format!("Current loop count: {}\n", t.loop_count));
            prompt.push_str("\nYOUR RESPONSIBILITY:\n");
            prompt.push_str(&format!(
                "- Act within your owned files: {:?}\n",
                agent.owns
            ));
            prompt.push_str(&format!("- Never write to: {:?}\n", agent.never_writes));
            prompt.push_str("- Produce concrete evidence for all claims.\n");
            prompt.push_str(
                "- Write a compliant handoff file to hand off to the next agent in the pipeline.\n",
            );
        }

        Ok(prompt)
    }
}
