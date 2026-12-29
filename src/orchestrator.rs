use crate::models::{Handoff, Invariant, Task, TaskSize, TaskStatus, VerificationResult};
use crate::policy::PolicyEngine;
use crate::state::AppliedPatch;
use crate::store::AgentWorkspace;
use anyhow::{Result, anyhow};

pub struct Orchestrator;

#[derive(Debug, Clone)]
pub struct TriageResult {
    pub size: TaskSize,
    pub pipeline: Vec<String>,
    pub rationale: String,
}

impl Orchestrator {
    /// Nora's triage logic: analyzes request and determines task size and agent sequence.
    pub fn triage_request(request: &str, profile_confirmed: bool) -> TriageResult {
        let req_lower = request.to_lowercase();

        // 1. Incomplete profile or new project: Jessica intake first
        if !profile_confirmed {
            return TriageResult {
                size: TaskSize::Large,
                pipeline: vec!["jessica".to_string()],
                rationale:
                    "Profile is incomplete or unconfirmed. Jessica must complete intake first."
                        .to_string(),
            };
        }

        // 2. Security concern or leaked secret: Sofia first, then Jessica
        if req_lower.contains("secret")
            || req_lower.contains("vulnerability")
            || req_lower.contains("cve")
            || req_lower.contains("leak")
            || req_lower.contains("audit")
        {
            return TriageResult {
                size: TaskSize::Small,
                pipeline: vec!["sofia".to_string(), "jessica".to_string(), "tess".to_string(), "edith".to_string()],
                rationale: "Security concern detected: Sofia audits first, then Jessica implements fixes, Tess verifies, Edith updates state.".to_string(),
            };
        }

        // 3. Schema or database migration: Amy -> Jessica -> Tess -> Edith (plus Sofia if PII)
        if req_lower.contains("migration")
            || req_lower.contains("schema")
            || req_lower.contains("database")
            || req_lower.contains("table")
            || req_lower.contains("column")
        {
            let mut pipeline = vec!["amy".to_string(), "jessica".to_string()];
            if req_lower.contains("pii")
                || req_lower.contains("gdpr")
                || req_lower.contains("permission")
            {
                pipeline.push("sofia".to_string());
            }
            pipeline.push("tess".to_string());
            pipeline.push("edith".to_string());
            return TriageResult {
                size: TaskSize::Large,
                pipeline,
                rationale: "Database schema/migration task: Amy reviews and guides, Jessica implements, Tess verifies, Edith documents.".to_string(),
            };
        }

        // 4. Dependency change: Jessica (preflight) -> Sofia -> Tess -> Edith
        if req_lower.contains("dependency")
            || req_lower.contains("package")
            || req_lower.contains("upgrade")
            || req_lower.contains("bump")
            || req_lower.contains("add dep")
        {
            return TriageResult {
                size: TaskSize::Large,
                pipeline: vec!["jessica".to_string(), "sofia".to_string(), "tess".to_string(), "edith".to_string()],
                rationale: "Dependency change: Jessica preflights, Sofia audits license and vulnerabilities, Tess verifies, Edith records.".to_string(),
            };
        }

        // 5. Documentation, roadmap, or note hygiene drift: Edith only
        if req_lower.contains("roadmap")
            || req_lower.contains("notes")
            || req_lower.contains("todo")
            || req_lower.contains("hygiene")
            || req_lower.contains("drift")
        {
            return TriageResult {
                size: TaskSize::Trivial,
                pipeline: vec!["edith".to_string()],
                rationale:
                    "Documentation/roadmap hygiene task: Edith updates single source of truth."
                        .to_string(),
            };
        }

        // 5b. Read-only reconnaissance, research, or conflict checks: Clara -> Iris
        if req_lower.contains("investigate")
            || req_lower.contains("research")
            || req_lower.contains("summarize")
            || req_lower.contains("explain")
            || req_lower.contains("compare")
            || req_lower.contains("conflict")
        {
            return TriageResult {
                size: TaskSize::Trivial,
                pipeline: vec!["clara".to_string(), "iris".to_string()],
                rationale: "Read-only research/context task: Clara gathers grounded facts and conflicts, Iris synthesizes a plan.".to_string(),
            };
        }

        // 5c. Planning, design, spec, or architecture work: Clara -> Iris -> Jessica -> Tess -> Edith
        if req_lower.contains("plan")
            || req_lower.contains("design")
            || req_lower.contains("architect")
            || req_lower.contains("spec")
            || req_lower.contains("outline")
            || req_lower.contains("proposal")
        {
            return TriageResult {
                size: TaskSize::Large,
                pipeline: vec![
                    "clara".to_string(),
                    "iris".to_string(),
                    "jessica".to_string(),
                    "tess".to_string(),
                    "edith".to_string(),
                ],
                rationale: "Planning/design task: Clara gathers context, Iris writes the plan, Jessica implements, Tess verifies, Edith updates state.".to_string(),
            };
        }

        // 6. Trivial task: single file fix, typo, or small tweak
        if req_lower.contains("typo")
            || req_lower.contains("one line")
            || req_lower.contains("trivial")
        {
            return TriageResult {
                size: TaskSize::Trivial,
                pipeline: vec!["jessica".to_string(), "tess".to_string()],
                rationale: "Trivial task: Jessica implements, Tess verifies.".to_string(),
            };
        }

        // Default: Small code change: Jessica -> Tess -> Edith
        TriageResult {
            size: TaskSize::Small,
            pipeline: vec!["jessica".to_string(), "tess".to_string(), "edith".to_string()],
            rationale: "Standard code change: Jessica implements, Tess verifies independently, Edith reconciles state.".to_string(),
        }
    }

    /// Creates and enqueues a new task into queue.yaml
    pub fn enqueue_task(
        workspace: &mut AgentWorkspace,
        request: &str,
        size_override: Option<TaskSize>,
        pipeline_override: Option<Vec<String>>,
    ) -> Result<Task> {
        let triage = Self::triage_request(
            request,
            workspace.profile.status == "confirmed" || workspace.profile.confirmed_by_human,
        );
        let last_id = workspace
            .queue
            .tasks
            .iter()
            .filter_map(|t| t.id.strip_prefix("T-")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        let task_id = format!("T-{:03}", last_id + 1);

        let size = size_override.unwrap_or(triage.size);
        let assigned: Vec<String> = if let Some(pipeline) = pipeline_override {
            pipeline
        } else {
            let filtered: Vec<String> = triage
                .pipeline
                .into_iter()
                .filter(|id| {
                    !matches!(id.as_str(), "clara" | "iris") || workspace.agents.contains_key(id)
                })
                .collect();
            if filtered.is_empty() {
                vec!["jessica".to_string()]
            } else {
                filtered
            }
        };

        let task = Task {
            id: task_id,
            request: Some(request.to_string()),
            size: Some(size),
            status: Some(TaskStatus::Routed),
            assigned,
            blocked_on: None,
            loop_count: 0,
            current_agent_index: 0,
        };

        workspace.queue.tasks.push(task.clone());
        workspace.save_queue()?;
        Ok(task)
    }

    /// Advances the current task to the next agent in the pipeline after a handoff.
    pub fn advance_task(
        workspace: &mut AgentWorkspace,
        task_id: &str,
        handoff: &Handoff,
        verification_result: Option<VerificationResult>,
    ) -> Result<Task> {
        PolicyEngine::validate_handoff(workspace, handoff)?;

        let task_idx = workspace
            .queue
            .tasks
            .iter()
            .position(|t| t.id == task_id)
            .ok_or_else(|| anyhow!("Task '{}' not found in queue", task_id))?;

        let mut task = workspace.queue.tasks[task_idx].clone();

        // Check loop guard
        PolicyEngine::check_loop_guard(&task)?;

        // If Tess reported a failure, route back to Jessica and increment loop_count!
        if let Some(VerificationResult::Fail) = verification_result {
            task.loop_count += 1;
            if task.loop_count >= 2 {
                task.status = Some(TaskStatus::Escalated);
                task.blocked_on = Some(
                    "Verification failed twice. Loop guard triggered; escalated to human."
                        .to_string(),
                );
                workspace.queue.tasks[task_idx] = task.clone();
                workspace.save_queue()?;
                return Ok(task);
            } else {
                task.status = Some(TaskStatus::InProgress);
                // Rewind to Jessica
                if let Some(pos) = task.assigned.iter().position(|a| a == "jessica") {
                    task.current_agent_index = pos;
                }
                workspace.queue.tasks[task_idx] = task.clone();
                workspace.save_queue()?;
                return Ok(task);
            }
        }

        // Edith invariant promotion: Promote invariants from all recent task handoffs into state.yaml
        if handoff.from == "edith" || task.current_agent() == Some("edith") {
            for h in &workspace.handoffs {
                if h.task == task.id || h.task == task.request.as_deref().unwrap_or("") {
                    for inv in &h.invariants_to_protect {
                        let already_exists = workspace
                            .state
                            .invariants
                            .iter()
                            .any(|i| i.invariant.as_deref() == Some(&inv.invariant));
                        if !already_exists {
                            workspace.state.invariants.push(Invariant {
                                invariant: Some(inv.invariant.clone()),
                                why: Some(inv.why.clone()),
                                source_handoff: Some(format!("{:04}", h.id)),
                                protected_files: Vec::new(),
                            });
                        }
                    }
                }
            }
            workspace.save_state()?;
        }

        // Step to next agent in pipeline
        task.current_agent_index += 1;
        if task.current_agent_index >= task.assigned.len() {
            task.status = Some(TaskStatus::Done);
        } else {
            let next_agent = &task.assigned[task.current_agent_index];
            if next_agent == "tess" {
                task.status = Some(TaskStatus::Verifying);
            } else {
                task.status = Some(TaskStatus::InProgress);
            }
        }

        workspace.queue.tasks[task_idx] = task.clone();
        workspace.save_queue()?;
        Ok(task)
    }

    /// Drop-in adapter: ties an incoming handoff to an active task in the queue
    /// without requiring a `source_handoff` field on `Handoff` yet.
    ///
    /// Task resolution order:
    ///   1. Exact match against `Task::id` (e.g. "T-001").
    ///   2. Fallback to matching `Task::request` text (legacy behavior, since
    ///      `advance_task` currently treats `Handoff::task` as request text in
    ///      its Edith invariant-promotion loop).
    ///   3. If neither matches, log a warning and record the patch without
    ///      fabricating a queue entry.
    ///
    /// Cursor placement is deterministic: if `to_agent` is already in
    /// `task.assigned`, the cursor jumps to its slot; otherwise it is appended
    /// and the cursor lands on it. (This avoids the `len - 1` shortcut which
    /// would skip mid-pipeline agents whenever `to_agent` appears early.)
    ///
    /// Persistence: `save_queue()` is called only when the queue was actually
    /// mutated; `save_state()` is always called so the patch ledger is durable.
    pub fn process_handoff(
        workspace: &mut AgentWorkspace,
        handoff: &Handoff,
        to_agent: &str,
        commit: &str,
        summary: &str,
    ) -> Result<()> {
        // Prefer a dedicated task_id/source_handoff field on Handoff long-term;
        // for now, match exact task IDs first and fall back to request text.
        let matched_idx = workspace.queue.tasks.iter().position(|t| {
            t.id == handoff.task || t.request.as_deref() == Some(handoff.task.as_str())
        });

        let mut queue_dirty = false;
        let task_label = if let Some(idx) = matched_idx {
            let task_id = workspace.queue.tasks[idx].id.clone();
            let task = &mut workspace.queue.tasks[idx];

            if let Some(pos) = task.assigned.iter().position(|a| a == to_agent) {
                task.current_agent_index = pos;
            } else {
                task.assigned.push(to_agent.to_string());
                task.current_agent_index = task.assigned.len().saturating_sub(1);
            }
            queue_dirty = true;
            task_id
        } else {
            eprintln!(
                "WARN: Handoff from '{}' references unknown task '{}'; recording patch without fabricating a queue entry.",
                handoff.from, handoff.task
            );
            handoff.task.clone()
        };

        if queue_dirty {
            workspace.save_queue()?;
        }

        let normalized_commit = if commit.trim().is_empty() {
            None
        } else {
            Some(commit.trim().to_string())
        };

        if let Some(ref c) = normalized_commit {
            workspace
                .state
                .applied_patches
                .retain(|p| p.commit.as_deref() != Some(c.as_str()));
        }

        let next_patch_num = workspace
            .state
            .applied_patches
            .iter()
            .filter_map(|p| p.id.as_deref()?.strip_prefix("P-")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;

        workspace.state.applied_patches.push(AppliedPatch {
            id: Some(format!("P-{:03}", next_patch_num)),
            summary: Some(summary.to_string()),
            commit: normalized_commit,
            why: Some(format!(
                "Handoff from {} to {} on task {}",
                handoff.from, to_agent, task_label
            )),
        });
        workspace.save_state()?;

        Ok(())
    }
}
