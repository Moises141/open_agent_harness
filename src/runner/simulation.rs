use crate::context::ContextBuilder;
use crate::llm::{LlmRouter, ModelsConfig};
use crate::models::*;
use crate::offline::OfflineProvider;
use crate::orchestrator::Orchestrator;
use crate::runner::sandbox::SandboxRunner;
use crate::store::AgentWorkspace;
use anyhow::Result;

pub struct SimulationRunner;

impl SimulationRunner {
    /// Simulates a single turn for the currently assigned agent on the given task (default simulation).
    pub fn step_task(workspace: &mut AgentWorkspace, task_id: &str) -> Result<String> {
        tokio::runtime::Runtime::new()?.block_on(Self::step_task_offline(
            workspace,
            task_id,
            OfflineProvider::Simulation,
            None,
            None,
            false,
        ))
    }

    /// Executes an offline step using the selected offline provider (simulation, ollama, local-ai, replay).
    pub async fn step_task_offline(
        workspace: &mut AgentWorkspace,
        task_id: &str,
        provider: OfflineProvider,
        model: Option<&str>,
        endpoint: Option<&str>,
        allow_online: bool,
    ) -> Result<String> {
        let task = workspace
            .queue
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Task '{}' not found", task_id))?;

        let agent_id = match task.current_agent() {
            Some(a) => a.to_string(),
            None => return Ok(format!("Task '{}' has no active agent.", task_id)),
        };

        let next_id = workspace.next_handoff_id();
        let next_agents: Vec<String> = if task.current_agent_index + 1 < task.assigned.len() {
            vec![task.assigned[task.current_agent_index + 1].clone()]
        } else {
            vec!["human".to_string()]
        };

        let request_summary = task.request.as_deref().unwrap_or("Task execution");
        let prompt = workspace
            .agents
            .get(&agent_id)
            .map(|agent| {
                ContextBuilder::build_prompt(
                    workspace,
                    agent,
                    Some(&task),
                    workspace.latest_handoff_for(&agent_id),
                )
                .unwrap_or_else(|_| format!("Agent: {}\nTask: {}", agent_id, request_summary))
            })
            .unwrap_or_else(|| format!("Agent: {}\nTask: {}", agent_id, request_summary));

        let models_config = ModelsConfig::load(&workspace.agents_dir);
        let router = LlmRouter::new(models_config);
        let mut provider_note = router
            .resolve_step(allow_online, provider, model, endpoint, &agent_id, &prompt)
            .await
            .provider_note;

        if provider == OfflineProvider::Replay {
            provider_note = " (replayed verified handoff pattern)".to_string();
        }
        if provider_note.is_empty()
            && matches!(
                provider,
                OfflineProvider::Cascade
                    | OfflineProvider::Online
                    | OfflineProvider::LlamaCpp
                    | OfflineProvider::Ollama
                    | OfflineProvider::LocalAi
            )
        {
            provider_note =
                " (no LLM responded; rule-based offline simulation continues)".to_string();
        }

        let message: Result<String> = match agent_id.as_str() {
            "amy" => {
                let handoff = Handoff {
                    id: next_id,
                    from: "amy".to_string(),
                    to: next_agents.clone(),
                    task: request_summary.to_string(),
                    what_changed: Vec::new(),
                    what_is_now_true: vec![simulated_claim()],
                    what_remains: vec![
                        "Implement schema migration in application code".to_string(),
                    ],
                    open_questions: Vec::new(),
                    evidence: Vec::new(),
                    invariants_to_protect: Vec::new(),
                };
                workspace.write_handoff(&handoff)?;
                Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
                Ok(format!(
                    "[Amy] Simulated; no schema audit. Handed off to {:?}.{}",
                    next_agents, provider_note
                ))
            }
            "jessica" => {
                let handoff = Handoff {
                    id: next_id,
                    from: "jessica".to_string(),
                    to: next_agents.clone(),
                    task: request_summary.to_string(),
                    what_changed: Vec::new(),
                    what_is_now_true: vec![simulated_claim()],
                    what_remains: vec!["Independent test verification by Tess".to_string()],
                    open_questions: Vec::new(),
                    evidence: Vec::new(),
                    invariants_to_protect: Vec::new(),
                };
                workspace.write_handoff(&handoff)?;
                Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
                Ok(format!(
                    "[Jessica] Simulated; nothing implemented. Handed off to {:?}.{}",
                    next_agents, provider_note
                ))
            }
            "sofia" => {
                let handoff = Handoff {
                    id: next_id,
                    from: "sofia".to_string(),
                    to: next_agents.clone(),
                    task: request_summary.to_string(),
                    what_changed: Vec::new(),
                    what_is_now_true: vec![simulated_claim()],
                    what_remains: vec!["Verification and test execution".to_string()],
                    open_questions: Vec::new(),
                    evidence: Vec::new(),
                    invariants_to_protect: Vec::new(),
                };
                workspace.write_handoff(&handoff)?;
                Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
                Ok(format!(
                    "[Sofia] Simulated; no security audit. Handed off to {:?}.{}",
                    next_agents, provider_note
                ))
            }
            "tess" => {
                // Tess runs actual required test commands if present in profile, or simulated check
                let mut checks = Vec::new();
                let mut pass = true;

                if let Some(testing) = &workspace.profile.testing {
                    for cmd in &testing.required_commands {
                        let res = SandboxRunner::run_command(workspace, cmd);
                        match res {
                            Ok(output) => {
                                let ok = output.exit_code == 0;
                                if !ok {
                                    pass = false;
                                }
                                checks.push(VerificationCheck {
                                    name: cmd.clone(),
                                    command: cmd.clone(),
                                    exit_code: output.exit_code,
                                    result: if ok {
                                        "pass".to_string()
                                    } else {
                                        "fail".to_string()
                                    },
                                    evidence: format!(
                                        "Duration: {}ms, stdout lines: {}",
                                        output.duration_ms,
                                        output.stdout.lines().count()
                                    ),
                                });
                            }
                            Err(e) => {
                                pass = false;
                                checks.push(VerificationCheck {
                                    name: cmd.clone(),
                                    command: cmd.clone(),
                                    exit_code: -1,
                                    result: "fail".to_string(),
                                    evidence: format!("Execution error: {}", e),
                                });
                            }
                        }
                    }
                }

                // The change was only simulated, so the best possible result is partial
                let verif_result = if pass {
                    VerificationResult::Partial
                } else {
                    VerificationResult::Fail
                };

                let report = VerificationReport {
                    task: request_summary.to_string(),
                    result: verif_result,
                    checks,
                    definition_of_done: vec![DoneCheckItem {
                        item: "Tests pass and invariants verified".to_string(),
                        met: false,
                    }],
                    invariant_regressions: Vec::new(),
                    flaky: Vec::new(),
                    not_verified: vec!["The requested change (simulated run)".to_string()],
                };

                workspace.write_verification(&report)?;

                let handoff = Handoff {
                    id: next_id,
                    from: "tess".to_string(),
                    to: next_agents.clone(),
                    task: request_summary.to_string(),
                    what_changed: Vec::new(),
                    what_is_now_true: vec![if report.checks.is_empty() {
                        simulated_claim()
                    } else {
                        TruthClaim {
                            claim: format!(
                                "Required commands ran (result: {}); the change itself was simulated",
                                verif_result
                            ),
                            evidence: format!(
                                "{} checks in the verification report",
                                report.checks.len()
                            ),
                        }
                    }],
                    what_remains: if pass {
                        vec!["Edith to update state.yaml".to_string()]
                    } else {
                        vec!["Fix failures".to_string()]
                    },
                    open_questions: Vec::new(),
                    evidence: Vec::new(),
                    invariants_to_protect: vec![],
                };

                workspace.write_handoff(&handoff)?;
                Orchestrator::advance_task(workspace, task_id, &handoff, Some(verif_result))?;
                Ok(format!(
                    "[Tess] Verified task ({}) and handed off to {:?}.{}",
                    verif_result, next_agents, provider_note
                ))
            }
            "edith" => {
                let handoff = Handoff {
                    id: next_id,
                    from: "edith".to_string(),
                    to: vec!["nora".to_string(), "human".to_string()],
                    task: request_summary.to_string(),
                    what_changed: Vec::new(),
                    what_is_now_true: vec![simulated_claim()],
                    what_remains: Vec::new(),
                    open_questions: Vec::new(),
                    evidence: Vec::new(),
                    invariants_to_protect: vec![],
                };
                workspace.write_handoff(&handoff)?;
                Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
                Ok(format!("[Edith] Simulation finished.{}", provider_note))
            }
            "clara" | "iris" => {
                let handoff = Handoff {
                    id: next_id,
                    from: agent_id.clone(),
                    to: next_agents.clone(),
                    task: request_summary.to_string(),
                    what_changed: Vec::new(),
                    what_is_now_true: vec![simulated_claim()],
                    what_remains: vec!["The research or planning itself".to_string()],
                    open_questions: Vec::new(),
                    evidence: Vec::new(),
                    invariants_to_protect: Vec::new(),
                };
                workspace.write_handoff(&handoff)?;
                Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
                Ok(format!(
                    "[{}] Simulated; nothing researched or planned. Handed off to {:?}.{}",
                    agent_id, next_agents, provider_note
                ))
            }
            _ => Err(anyhow::anyhow!("Unknown agent '{}'", agent_id)),
        };

        // Whatever the pipeline, a simulation never completes a task
        if let Some(t) = workspace.queue.tasks.iter_mut().find(|t| t.id == task_id)
            && t.status == Some(TaskStatus::Done)
        {
            t.status = Some(TaskStatus::Blocked);
            t.blocked_on = Some("Simulated run: no work was performed".to_string());
            workspace.save_queue()?;
        }
        message
    }
}

fn simulated_claim() -> TruthClaim {
    TruthClaim {
        claim: "SIMULATED: this step performed no work".to_string(),
        evidence: "None (simulation mode)".to_string(),
    }
}
