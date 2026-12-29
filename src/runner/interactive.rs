use crate::context::ContextBuilder;
use crate::models::*;
use crate::offline::OfflineProvider;
use crate::orchestrator::Orchestrator;
use crate::policy::PolicyEngine;
use crate::runner::sandbox::SandboxRunner;
use crate::runner::simulation::SimulationRunner;
use crate::store::AgentWorkspace;
use anyhow::Result;
use std::io::{self, BufRead, Write};

pub struct InteractiveRunner;

impl InteractiveRunner {
    pub async fn run_task_interactive(workspace: &mut AgentWorkspace, task_id: &str) -> Result<()> {
        let stdin = io::stdin();
        let mut reader = stdin.lock();

        loop {
            let task = match workspace
                .queue
                .tasks
                .iter()
                .find(|t| t.id == task_id)
                .cloned()
            {
                Some(t) => t,
                None => {
                    println!("Task '{}' not found in queue.", task_id);
                    return Ok(());
                }
            };

            if task.is_terminal() {
                println!(
                    "\n>>> Task '{}' reached terminal status: {:?} <<<",
                    task.id, task.status
                );
                break;
            }

            let agent_id = match task.current_agent() {
                Some(a) => a.to_string(),
                None => {
                    println!("\n>>> No active agent for task '{}' <<<", task.id);
                    break;
                }
            };

            let agent = match workspace.agents.get(&agent_id).cloned() {
                Some(a) => a,
                None => {
                    println!("Agent '{}' not found.", agent_id);
                    break;
                }
            };

            println!(
                "\n================================================================================"
            );
            println!(
                "CURRENT STEP: Agent '{}' ({}) on Task '{}'",
                agent.name(),
                agent.role(),
                task.id
            );
            println!("Request: {}", task.request.as_deref().unwrap_or(""));
            println!(
                "Pipeline: {} (step {}/{})",
                task.assigned.join(" -> "),
                task.current_agent_index + 1,
                task.assigned.len()
            );
            println!(
                "================================================================================\n"
            );

            println!("Choose an action:");
            println!("  [1] View compiled prompt & context (per protocol.yaml read_order)");
            println!("  [2] Run sandboxed shell command");
            println!("  [3] Manually compose & submit handoff");
            println!("  [4] Auto-advance this step (simulation)");
            println!("  [5] Exit to menu");
            print!("Select [1-5]: ");
            io::stdout().flush()?;

            let mut choice = String::new();
            reader.read_line(&mut choice)?;
            match choice.trim() {
                "1" => {
                    let latest_handoff = workspace.latest_handoff_for(&agent_id);
                    let prompt = ContextBuilder::build_prompt(
                        workspace,
                        &agent,
                        Some(&task),
                        latest_handoff,
                    )?;
                    println!("\n{}", prompt);
                }
                "2" => {
                    print!("Enter command: ");
                    io::stdout().flush()?;
                    let mut cmd = String::new();
                    reader.read_line(&mut cmd)?;
                    let cmd = cmd.trim();
                    if !cmd.is_empty() {
                        match SandboxRunner::run_command(workspace, cmd) {
                            Ok(output) => {
                                println!("Exit code: {}", output.exit_code);
                                println!("Duration: {}ms", output.duration_ms);
                                if !output.stdout.is_empty() {
                                    println!("--- STDOUT ---\n{}", output.stdout);
                                }
                                if !output.stderr.is_empty() {
                                    println!("--- STDERR ---\n{}", output.stderr);
                                }
                            }
                            Err(e) => println!("Command failed safety check or execution: {}", e),
                        }
                    }
                }
                "3" => {
                    let next_id = workspace.next_handoff_id();
                    let next_agent = if task.current_agent_index + 1 < task.assigned.len() {
                        vec![task.assigned[task.current_agent_index + 1].clone()]
                    } else {
                        vec!["human".to_string()]
                    };

                    print!("Summary of what changed: ");
                    io::stdout().flush()?;
                    let mut summary = String::new();
                    reader.read_line(&mut summary)?;

                    print!("Claim (what is now true): ");
                    io::stdout().flush()?;
                    let mut claim = String::new();
                    reader.read_line(&mut claim)?;

                    print!("Evidence (mandatory): ");
                    io::stdout().flush()?;
                    let mut evidence = String::new();
                    reader.read_line(&mut evidence)?;

                    let handoff = Handoff {
                        id: next_id,
                        from: agent_id.clone(),
                        to: next_agent,
                        task: task.request.clone().unwrap_or_default(),
                        what_changed: vec![ChangedItem {
                            file: agent
                                .owns
                                .first()
                                .cloned()
                                .unwrap_or_else(|| "code".to_string()),
                            summary: summary.trim().to_string(),
                        }],
                        what_is_now_true: vec![TruthClaim {
                            claim: claim.trim().to_string(),
                            evidence: evidence.trim().to_string(),
                        }],
                        what_remains: Vec::new(),
                        open_questions: Vec::new(),
                        evidence: vec![evidence.trim().to_string()],
                        invariants_to_protect: Vec::new(),
                    };

                    if let Err(e) = PolicyEngine::validate_handoff(workspace, &handoff) {
                        println!("Handoff validation failed: {}", e);
                    } else {
                        workspace.write_handoff(&handoff)?;
                        Orchestrator::advance_task(workspace, task_id, &handoff, None)?;
                        println!("Handoff {:04} accepted and task advanced!", next_id);
                    }
                }
                "4" => {
                    let msg = SimulationRunner::step_task_offline(
                        workspace,
                        task_id,
                        OfflineProvider::Simulation,
                        None,
                        None,
                        false,
                    )
                    .await?;
                    println!("{}", msg);
                }
                "5" => break,
                _ => println!("Invalid option, please choose 1-5."),
            }
        }

        Ok(())
    }
}
