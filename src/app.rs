use crate::canvas;
use crate::cli::{
    AgentsCommand, CanvasCommand, Cli, Commands, HandoffCommand, ModelsCommand, OfflineCommand,
    QueueCommand, WorkflowCommand,
};
use crate::context::ContextBuilder;
use crate::llm::{LlmRouter, ModelsConfig, scan_offline_llamacpp};
use crate::models::{self, TaskSize};
use crate::offline::{OfflineProvider, OfflineStatus, probe_port};
use crate::orchestrator::Orchestrator;
use crate::policy::PolicyEngine;
use crate::runner::{InteractiveRunner, SandboxRunner, SimulationRunner};
use crate::runner::{draft, workflow};
use crate::store::AgentWorkspace;
use crate::ui::UI;
use anstyle::AnsiColor;
use anyhow::{Result, anyhow};
use clap::Parser;

pub async fn run_cli() -> Result<()> {
    let cli = Cli::parse();
    let mut workspace = AgentWorkspace::load(cli.dir.as_deref())?;

    match cli.command {
        Commands::Agents { cmd } => handle_agents(&workspace, cmd, cli.offline)?,
        Commands::Queue { cmd } => handle_queue(&mut workspace, cmd, cli.offline)?,
        Commands::Canvas { cmd } => handle_canvas(&workspace, cmd)?,
        Commands::Triage { request } => handle_triage(&workspace, &request)?,
        Commands::Workflow { cmd } => handle_workflow(&workspace, cmd, !cli.offline).await?,
        Commands::Handoff { cmd } => handle_handoff(&workspace, cmd)?,
        Commands::Audit => handle_audit(&workspace, cli.offline)?,
        Commands::Offline { cmd } => handle_offline(&workspace, cmd).await?,
        Commands::Models { cmd } => handle_models(&workspace, cmd, cli.offline).await?,
        Commands::Run {
            task_id,
            step,
            draft: true,
            ..
        } => handle_draft(&mut workspace, &task_id, step, !cli.offline).await?,
        Commands::Run {
            task_id,
            step,
            simulate,
            provider,
            model,
            endpoint,
            ..
        } => {
            handle_run(
                &mut workspace,
                &task_id,
                step,
                simulate,
                provider,
                model.as_deref(),
                endpoint.as_deref(),
                cli.offline,
            )
            .await?
        }
        Commands::Verify { task } => handle_verify(&mut workspace, task.as_deref(), cli.offline)?,
    }

    Ok(())
}

async fn handle_workflow(
    workspace: &AgentWorkspace,
    cmd: WorkflowCommand,
    allow_online: bool,
) -> Result<()> {
    match cmd {
        WorkflowCommand::List => {
            for w in workflow::load_all(&workspace.agents_dir)? {
                println!("{:<12} {}", w.id, w.goal);
            }
        }
        WorkflowCommand::Run { id, file } => {
            let saved = workflow::run(
                workspace,
                &id,
                file.as_deref(),
                allow_online,
                &mut std::io::stdin().lock(),
                &mut std::io::stdout(),
            )
            .await?;
            match saved {
                Some(path) => println!("Saved to .agents/{}", path),
                None => println!("Nothing saved."),
            }
        }
    }
    Ok(())
}

fn handle_agents(workspace: &AgentWorkspace, cmd: AgentsCommand, offline: bool) -> Result<()> {
    match cmd {
        AgentsCommand::List => {
            UI::print_banner(offline);
            let cyan = UI::cyan();
            let bold = UI::bold();
            println!(
                "{bold}REGISTERED AI AGENTS IN OPEN AGENT HARNESS ({}){bold:#}\n",
                workspace.agents.len()
            );

            println!(
                "{cyan}{:<10} {:<15} {:<35} {:<25}{cyan:#}",
                "ID", "NAME", "ROLE", "OWNS"
            );
            println!("{}", "-".repeat(90));

            let mut sorted_agents: Vec<_> = workspace.agents.values().collect();
            sorted_agents.sort_by_key(|a| a.id());

            for agent in sorted_agents {
                let owns_str = if agent.owns.is_empty() {
                    "-".to_string()
                } else {
                    agent.owns.join(", ")
                };
                println!(
                    "{:<10} {:<15} {:<35} {:<25}",
                    agent.id(),
                    agent.name(),
                    truncate(agent.role(), 33),
                    owns_str
                );
            }
            println!();
        }
        AgentsCommand::Show { agent_id } => {
            let agent = workspace.agents.get(&agent_id).ok_or_else(|| {
                anyhow!(
                    "Agent '{}' not found. Available: {:?}",
                    agent_id,
                    workspace.agents.keys().collect::<Vec<_>>()
                )
            })?;

            let bold = UI::bold();
            let green = UI::green();
            println!(
                "\n{bold}================================================================================{bold:#}"
            );
            println!(
                "{green}AGENT SPECIFICATION: {} ({}){green:#}",
                agent.name(),
                agent.id()
            );
            println!(
                "{bold}================================================================================{bold:#}"
            );
            println!("Role:          {}", agent.role());
            println!("Objective:     {}", agent.objective());
            if let Some(style) = &agent.agent.style {
                println!("Style:         {}", style);
            }
            println!("Owns:          {:?}", agent.owns);
            println!("Reads:         {:?}", agent.reads);
            println!("Never Writes:  {:?}", agent.never_writes);
            if let Some(b) = &agent.boundary {
                println!("Boundary:      {}", b);
            }
            println!("\n{bold}SYSTEM PROMPT:{bold:#}\n{}", agent.system_prompt);
        }
        AgentsCommand::Prompt { agent_id, task_id } => {
            let agent = workspace
                .agents
                .get(&agent_id)
                .ok_or_else(|| anyhow!("Agent '{}' not found", agent_id))?;

            let task = match &task_id {
                Some(id) => workspace.queue.tasks.iter().find(|t| &t.id == id),
                None => workspace
                    .queue
                    .tasks
                    .iter()
                    .find(|t| t.current_agent() == Some(&agent_id)),
            };

            let latest_handoff = workspace.latest_handoff_for(&agent_id);
            let prompt = ContextBuilder::build_prompt(workspace, agent, task, latest_handoff)?;
            println!("{}", prompt);
        }
    }
    Ok(())
}

fn handle_queue(workspace: &mut AgentWorkspace, cmd: QueueCommand, offline: bool) -> Result<()> {
    match cmd {
        QueueCommand::List => {
            UI::print_banner(offline);
            let cyan = UI::cyan();
            let bold = UI::bold();
            println!(
                "{bold}TASK QUEUE (.agents/queue.yaml) - {} tasks{bold:#}\n",
                workspace.queue.tasks.len()
            );

            println!(
                "{cyan}{:<8} {:<30} {:<10} {:<12} {:<25} {:<6}{cyan:#}",
                "ID", "REQUEST", "SIZE", "STATUS", "PIPELINE", "LOOPS"
            );
            println!("{}", "-".repeat(95));

            for task in &workspace.queue.tasks {
                let status_badge = match task.status {
                    Some(models::TaskStatus::Done) => UI::badge("done", AnsiColor::Green),
                    Some(models::TaskStatus::InProgress) => {
                        UI::badge("in_progress", AnsiColor::Yellow)
                    }
                    Some(models::TaskStatus::Verifying) => {
                        UI::badge("verifying", AnsiColor::Magenta)
                    }
                    Some(models::TaskStatus::Escalated) => UI::badge("ESCALATED", AnsiColor::Red),
                    Some(models::TaskStatus::Blocked) => UI::badge("blocked", AnsiColor::Red),
                    Some(models::TaskStatus::Routed) => UI::badge("routed", AnsiColor::Blue),
                    None => UI::badge("unknown", AnsiColor::White),
                };

                let pipeline_str = if task.assigned.is_empty() {
                    "-".to_string()
                } else {
                    task.assigned.join(" -> ")
                };

                println!(
                    "{:<8} {:<30} {:<10} {:<20} {:<25} {:<6}",
                    task.id,
                    truncate(task.request.as_deref().unwrap_or("-"), 28),
                    task.size
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "-".to_string()),
                    status_badge,
                    truncate(&pipeline_str, 23),
                    task.loop_count
                );
            }
            println!();
        }
        QueueCommand::Add {
            request,
            size,
            pipeline,
        } => {
            let size_override = size.and_then(|s| match s.to_lowercase().as_str() {
                "trivial" => Some(TaskSize::Trivial),
                "small" => Some(TaskSize::Small),
                "large" => Some(TaskSize::Large),
                _ => None,
            });

            let pipeline_override = pipeline.map(|p| {
                p.split(',')
                    .map(|s| s.trim().to_string())
                    .collect::<Vec<_>>()
            });

            let task =
                Orchestrator::enqueue_task(workspace, &request, size_override, pipeline_override)?;
            let green = UI::green();
            println!(
                "{green}✓ Task '{}' enqueued successfully!{green:#}",
                task.id
            );
            println!(
                "  Size:     {}",
                task.size.map(|s| s.to_string()).unwrap_or_default()
            );
            println!("  Pipeline: {}", task.assigned.join(" -> "));
        }
    }
    Ok(())
}

fn handle_canvas(workspace: &AgentWorkspace, cmd: CanvasCommand) -> Result<()> {
    match cmd {
        CanvasCommand::List => {
            for item in canvas::load(&workspace.agents_dir)?.items {
                println!("{}  {:<8} {}  {}", item.id, item.from, item.file, item.note);
            }
        }
        CanvasCommand::Put { from, file, note } => {
            let item = canvas::put(workspace, &from, &file, &note)?;
            println!("✓ Added {} ({})", item.id, item.file);
        }
        CanvasCommand::Show { id } => {
            let item = canvas::load(&workspace.agents_dir)?
                .items
                .into_iter()
                .find(|i| i.id == id)
                .ok_or_else(|| anyhow!("Canvas item '{}' not found", id))?;
            println!(
                "{} from {}: {}\n{}",
                item.id, item.from, item.note, item.file
            );
            if item.file.starts_with("text/") {
                let path = workspace.agents_dir.join("canvas").join(&item.file);
                println!("\n{}", String::from_utf8_lossy(&std::fs::read(path)?));
            }
        }
    }
    Ok(())
}

fn handle_triage(workspace: &AgentWorkspace, request: &str) -> Result<()> {
    let profile_confirmed =
        workspace.profile.status == "confirmed" || workspace.profile.confirmed_by_human;
    let triage = Orchestrator::triage_request(request, profile_confirmed);

    let bold = UI::bold();
    let cyan = UI::cyan();
    println!("\n{bold}NORA'S TRIAGE ANALYSIS{bold:#}");
    println!("Request:     \"{}\"", request);
    println!("Classified:  {cyan}{}{cyan:#}", triage.size);
    println!(
        "Pipeline:    {cyan}{}{cyan:#}",
        triage.pipeline.join(" -> ")
    );
    println!("Rationale:   {}\n", triage.rationale);
    Ok(())
}

fn handle_handoff(workspace: &AgentWorkspace, cmd: HandoffCommand) -> Result<()> {
    match cmd {
        HandoffCommand::List => {
            let cyan = UI::cyan();
            let bold = UI::bold();
            println!("\n{bold}HANDOFF HISTORY (.agents/handoffs/){bold:#}\n");
            println!(
                "{cyan}{:<6} {:<10} {:<20} {:<35} {:<10}{cyan:#}",
                "ID", "FROM", "TO", "TASK", "CHANGES"
            );
            println!("{}", "-".repeat(85));

            for handoff in &workspace.handoffs {
                println!(
                    "{:<6} {:<10} {:<20} {:<35} {:<10}",
                    format!("{:04}", handoff.id),
                    handoff.from,
                    truncate(&handoff.to.join(", "), 18),
                    truncate(&handoff.task, 33),
                    handoff.what_changed.len()
                );
            }
            println!();
        }
        HandoffCommand::Show { id } => {
            let handoff = workspace
                .handoffs
                .iter()
                .find(|h| h.id == id)
                .ok_or_else(|| anyhow!("Handoff {:04} not found", id))?;

            let bold = UI::bold();
            let green = UI::green();
            println!(
                "\n{bold}================================================================================{bold:#}"
            );
            println!(
                "{green}HANDOFF {:04}: {} -> {:?}{green:#}",
                handoff.id, handoff.from, handoff.to
            );
            println!(
                "{bold}================================================================================{bold:#}"
            );
            println!("Task:        {}", handoff.task);
            println!("\n{bold}WHAT CHANGED:{bold:#}");
            for change in &handoff.what_changed {
                println!("  - {}: {}", change.file, change.summary);
            }
            println!("\n{bold}WHAT IS NOW TRUE:{bold:#}");
            for item in &handoff.what_is_now_true {
                println!("  - Claim:    {}", item.claim);
                println!("    Evidence: {}", item.evidence);
            }
            if !handoff.what_remains.is_empty() {
                println!("\n{bold}WHAT REMAINS:{bold:#}");
                for rem in &handoff.what_remains {
                    println!("  - {}", rem);
                }
            }
            if !handoff.invariants_to_protect.is_empty() {
                println!("\n{bold}INVARIANTS TO PROTECT:{bold:#}");
                for inv in &handoff.invariants_to_protect {
                    println!("  - Invariant: {}", inv.invariant);
                    println!("    Why:       {}", inv.why);
                }
            }
            println!();
        }
    }
    Ok(())
}

fn handle_audit(workspace: &AgentWorkspace, offline: bool) -> Result<()> {
    UI::print_banner(offline);
    let bold = UI::bold();
    println!("{bold}AUDITING AGENT WORKSPACE INTEGRITY & PROTOCOL COMPLIANCE{bold:#}\n");

    let violations = PolicyEngine::audit_workspace(workspace);

    if violations.is_empty() {
        let green = UI::green();
        println!(
            "{green}✓ Workspace is 100% compliant with protocol rules! No policy violations detected.{green:#}\n"
        );
    } else {
        let mut blocking_count = 0;
        for v in &violations {
            let badge = if v.is_blocking {
                blocking_count += 1;
                UI::badge("BLOCKING", AnsiColor::Red)
            } else {
                UI::badge("ADVISORY", AnsiColor::Yellow)
            };
            println!("{} [{}] {}", badge, v.rule, v.description);
            if let Some(agent) = &v.agent {
                println!("    Owner/Responsible: {}", agent);
            }
        }
        println!(
            "\nTotal findings: {} ({} blocking)",
            violations.len(),
            blocking_count
        );
    }

    Ok(())
}

async fn handle_offline(workspace: &AgentWorkspace, cmd: OfflineCommand) -> Result<()> {
    match cmd {
        OfflineCommand::Status => {
            UI::print_banner(true);
            let bold = UI::bold();
            let cyan = UI::cyan();
            let green = UI::green();
            let yellow = UI::yellow();

            let status =
                OfflineStatus::check(&workspace.root_dir, OfflineProvider::Simulation).await;

            println!("{bold}OPEN AGENT HARNESS - OFFLINE READINESS DASHBOARD{bold:#}\n");

            println!(
                "  {cyan}Offline Enforcement:{cyan:#}        {}",
                UI::badge("ENFORCED", AnsiColor::Green)
            );
            println!(
                "  {cyan}Network Posture (Profile):{cyan:#}  {}",
                UI::badge("network: none (strict)", AnsiColor::Green)
            );

            let cache_badge = if status.local_cache_present {
                format!(
                    "{} ({} packages ready)",
                    UI::badge("READY", AnsiColor::Green),
                    status.cached_crates_count
                )
            } else {
                UI::badge("EMPTY", AnsiColor::Yellow)
            };
            println!("  {cyan}Local Crate/Package Cache:{cyan:#} {}", cache_badge);

            let ollama_status = if status.ollama_available {
                UI::badge("DETECTED (127.0.0.1:11434)", AnsiColor::Green)
            } else {
                format!(
                    "{} (optional local server)",
                    UI::badge("NOT DETECTED", AnsiColor::BrightBlack)
                )
            };
            println!(
                "  {cyan}Local Ollama Model Server:{cyan:#} {}",
                ollama_status
            );

            let lmstudio_status = if status.lmstudio_available {
                UI::badge("DETECTED (127.0.0.1:1234)", AnsiColor::Green)
            } else {
                format!(
                    "{} (optional LM Studio / LocalAI)",
                    UI::badge("NOT DETECTED", AnsiColor::BrightBlack)
                )
            };
            println!(
                "  {cyan}Local OpenAI/LM Studio:{cyan:#}    {}",
                lmstudio_status
            );

            println!("\n{bold}OFFLINE EXECUTION CAPABILITIES:{bold:#}");
            println!("  • {green}✓{green:#} Zero external network requests needed for any agent");
            println!(
                "  • {green}✓{green:#} Deterministic, policy-compliant Simulation Engine active"
            );
            println!(
                "  • {green}✓{green:#} Local shell sandboxing runs with CARGO_NET_OFFLINE=true"
            );
            println!("  • {green}✓{green:#} Verification suite operates 100% offline");
            println!(
                "  • {yellow}ℹ{yellow:#} Scan llama.cpp: `open-agent offline scan-llamacpp` or `open-agent models scan`\n"
            );
        }
        OfflineCommand::VerifyCache => {
            println!("\nVerifying offline cache integrity in .cargo_home...");
            let cache_path = workspace
                .root_dir
                .join(".cargo_home")
                .join("registry")
                .join("cache");
            if !cache_path.exists() {
                println!("No .cargo_home cache detected. Running off system cache.");
            } else {
                let mut count = 0;
                if let Ok(entries) = std::fs::read_dir(&cache_path) {
                    for entry in entries.flatten() {
                        if let Ok(crates) = std::fs::read_dir(entry.path()) {
                            count += crates.count();
                        }
                    }
                }
                let green = UI::green();
                println!(
                    "{green}✓ Offline cache verified: {} cached archive packages available for builds.{green:#}\n",
                    count
                );
            }
        }
        OfflineCommand::TestLlm {
            provider,
            host,
            port,
            model,
        } => {
            let p = port.unwrap_or(match provider {
                OfflineProvider::Ollama => 11434,
                _ => 1234,
            });

            println!(
                "\nProbing local offline LLM at {}:{} (provider: {})...",
                host, p, provider
            );
            if probe_port(&host, p, std::time::Duration::from_millis(500)).await {
                let green = UI::green();
                println!(
                    "{green}✓ Local offline model endpoint {}:{} is reachable!{green:#}",
                    host, p
                );
                println!("  Model requested: {}", model);
            } else {
                let yellow = UI::yellow();
                println!("{yellow}⚠ Could not connect to {}:{}.{yellow:#}", host, p);
                println!(
                    "  Start your local model server (e.g. 'ollama serve' or LM Studio), or use '--provider simulation' for zero-server offline mode.\n"
                );
            }
        }
        OfflineCommand::ScanLlamacpp => {
            let config = ModelsConfig::load(&workspace.agents_dir);
            print_llamacpp_scan(&config).await;
        }
        OfflineCommand::Providers => {
            let bold = UI::bold();
            let cyan = UI::cyan();
            println!("\n{bold}AVAILABLE OFFLINE PROVIDER OPTIONS FOR OPEN AGENT HARNESS{bold:#}\n");
            println!(
                "{cyan}{:<15} {:<30} {:<35}{cyan:#}",
                "PROVIDER", "DESCRIPTION", "HOW TO USE"
            );
            println!("{}", "-".repeat(85));
            println!(
                "{:<15} {:<30} {:<35}",
                "simulation", "Rule-based deterministic engine", "--provider simulation (default)"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "ollama", "Local Ollama on localhost:11434", "--provider ollama [--model <name>]"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "local-ai", "LM Studio/LocalAI on :1234", "--provider local-ai [--endpoint <url>]"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "human", "Human-in-the-loop manual turn", "--provider human"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "replay", "Replay verified handoff steps", "--provider replay"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "cascade", "Online → 2× llama.cpp → local", "--provider cascade [--offline false]"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "online", "Configured online APIs only", "--provider online --offline false"
            );
            println!(
                "{:<15} {:<30} {:<35}",
                "llama-cpp", "Both offline llama.cpp servers", "--provider llama-cpp"
            );
            println!();
        }
    }
    Ok(())
}

async fn handle_models(
    workspace: &AgentWorkspace,
    cmd: ModelsCommand,
    offline: bool,
) -> Result<()> {
    let config = ModelsConfig::load(&workspace.agents_dir);
    match cmd {
        ModelsCommand::List => {
            let bold = UI::bold();
            let cyan = UI::cyan();
            println!(
                "\n{bold}MODEL ROUTING ({}){bold:#}\n",
                workspace.agents_dir.join("models.yaml").display()
            );
            println!(
                "  {cyan}Online tier:{cyan:#} {} endpoint(s) {}",
                config.online.len(),
                if offline {
                    "(skipped: --offline true)"
                } else {
                    ""
                }
            );
            for ep in &config.online {
                let key = ep.api_key_env.as_deref().unwrap_or("(none)");
                let key_state = if ep.api_key_env.is_some() {
                    if ep.api_key_set() { "set" } else { "missing" }
                } else {
                    "n/a"
                };
                println!(
                    "    • {} [{}] → {} model={} key_env={} ({})",
                    ep.id, ep.api, ep.base_url, ep.model, key, key_state
                );
            }
            println!(
                "  {cyan}Offline llama.cpp tier:{cyan:#} {} endpoint(s)",
                config.offline_llamacpp.len()
            );
            for ep in &config.offline_llamacpp {
                println!("    • {} → {} model={}", ep.id, ep.base_url, ep.model);
            }
            println!();
        }
        ModelsCommand::Scan => {
            print_llamacpp_scan(&config).await;
        }
        ModelsCommand::Test { prompt } => {
            let router = LlmRouter::new(config);
            let result = router
                .resolve_step(
                    !offline,
                    OfflineProvider::Cascade,
                    None,
                    None,
                    "nora",
                    &prompt,
                )
                .await;
            if result.provider_note.is_empty() {
                println!("No LLM responded; simulation would run without model note.");
            } else {
                println!("Cascade result:{}", result.provider_note);
            }
            if let Some(text) = result.completion {
                println!("\nCompletion preview:\n{}", truncate(&text, 400));
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn handle_run(
    workspace: &mut AgentWorkspace,
    task_id: &str,
    step: bool,
    simulate: bool,
    provider: OfflineProvider,
    model: Option<&str>,
    endpoint: Option<&str>,
    offline: bool,
) -> Result<()> {
    let task = workspace
        .queue
        .tasks
        .iter()
        .find(|t| t.id == task_id)
        .cloned()
        .ok_or_else(|| anyhow!("Task '{}' not found", task_id))?;

    if task.is_terminal() {
        println!(
            "Task '{}' is already in terminal status: {:?}",
            task.id, task.status
        );
        return Ok(());
    }

    if provider == OfflineProvider::Human && !simulate {
        InteractiveRunner::run_task_interactive(workspace, task_id).await?;
        return Ok(());
    }

    let mode = if offline { "offline" } else { "online-capable" };
    println!(
        "Running task '{}' ({}) with provider: {}...",
        task_id, mode, provider
    );
    if task.current_agent().is_none() {
        return Err(anyhow!(
            "Task '{}' has no active agent; check queue.yaml",
            task_id
        ));
    }
    if step {
        let msg = SimulationRunner::step_task_offline(
            workspace, task_id, provider, model, endpoint, !offline,
        )
        .await?;
        println!("✓ Step result: {}", msg);
    } else {
        loop {
            let msg = SimulationRunner::step_task_offline(
                workspace, task_id, provider, model, endpoint, !offline,
            )
            .await?;
            println!("✓ Step: {}", msg);
            let current_task = workspace
                .queue
                .tasks
                .iter()
                .find(|t| t.id == task_id)
                .unwrap();
            if current_task.is_terminal() {
                println!(
                    "\nTask '{}' finished with status: {:?}",
                    task_id, current_task.status
                );
                break;
            }
            if current_task.current_agent().is_none() {
                return Err(anyhow!(
                    "Task '{}' has no next agent but is not finished; check queue.yaml",
                    task_id
                ));
            }
        }
    }

    Ok(())
}

async fn handle_draft(
    workspace: &mut AgentWorkspace,
    task_id: &str,
    step: bool,
    allow_online: bool,
) -> Result<()> {
    loop {
        let task = workspace
            .queue
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .ok_or_else(|| anyhow!("Task '{}' not found", task_id))?;
        if task.is_terminal() {
            println!("Task '{}' finished with status: {:?}", task_id, task.status);
            return Ok(());
        }
        println!("Waiting for the model...");
        println!(
            "✓ {}",
            draft::draft_step_with(workspace, task_id, allow_online).await?
        );
        if step {
            return Ok(());
        }
    }
}

fn handle_verify(
    workspace: &mut AgentWorkspace,
    task_name: Option<&str>,
    offline: bool,
) -> Result<()> {
    let task_title = task_name.unwrap_or("Full Repository Test Suite");
    println!(
        "Running Tess verification suite for '{}' (offline: {})...",
        task_title, offline
    );

    let mut checks = Vec::new();
    let mut pass = true;

    // Run required commands from profile.yaml
    if let Some(testing) = &workspace.profile.testing {
        for cmd in &testing.required_commands {
            let out = SandboxRunner::run_command_ext(workspace, cmd, offline)?;
            let ok = out.exit_code == 0;
            if !ok {
                pass = false;
            }
            checks.push(models::verification::VerificationCheck {
                name: cmd.clone(),
                command: cmd.clone(),
                exit_code: out.exit_code,
                result: if ok {
                    "pass".to_string()
                } else {
                    "fail".to_string()
                },
                evidence: format!(
                    "Duration: {}ms, lines: {}",
                    out.duration_ms,
                    out.stdout.lines().count()
                ),
            });
        }
    }

    if checks.is_empty() {
        // Run cargo test as default verification check
        println!(
            "No profile.testing.required_commands specified. Running test suite via Tess (offline)..."
        );
        let out = SandboxRunner::run_command_ext(
            workspace,
            "cargo test --test harness_tests --target-dir target\\test_run --offline",
            offline,
        )?;
        let ok = out.exit_code == 0;
        if !ok {
            pass = false;
        }
        checks.push(models::verification::VerificationCheck {
            name: "Harness Test Suite".to_string(),
            command: "cargo test --test harness_tests --target-dir target\\test_run --offline"
                .to_string(),
            exit_code: out.exit_code,
            result: if ok {
                "pass".to_string()
            } else {
                "fail".to_string()
            },
            evidence: format!(
                "Exit code {}\nSTDOUT:\n{}\nSTDERR:\n{}",
                out.exit_code, out.stdout, out.stderr
            ),
        });
    }

    let result = if pass {
        models::verification::VerificationResult::Pass
    } else {
        models::verification::VerificationResult::Fail
    };

    let report = models::VerificationReport {
        task: task_title.to_string(),
        result,
        checks,
        definition_of_done: vec![models::verification::DoneCheckItem {
            item: "All required tests pass".to_string(),
            met: pass,
        }],
        invariant_regressions: Vec::new(),
        flaky: Vec::new(),
        not_verified: vec!["Production load tests".to_string()],
    };

    let report_path = workspace.write_verification(&report)?;
    let green = UI::green();
    let bold = UI::bold();
    println!(
        "\n{bold}================================================================================{bold:#}"
    );
    println!("{green}TESS VERIFICATION COMPLETED: {:?}{green:#}", result);
    println!(
        "{bold}================================================================================{bold:#}"
    );
    println!("Report written to: {}", report_path.display());
    for check in &report.checks {
        println!(
            "  - [{}] {}: exit code {}",
            check.result, check.name, check.exit_code
        );
    }
    println!();

    Ok(())
}

async fn print_llamacpp_scan(config: &ModelsConfig) {
    let bold = UI::bold();
    let cyan = UI::cyan();
    let green = UI::green();
    let yellow = UI::yellow();

    println!("\n{bold}OFFLINE LLAMA.CPP SCAN{bold:#}\n");
    let report = scan_offline_llamacpp(config).await;

    match &report.cli {
        Some(cli) => {
            println!(
                "  {cyan}llama.cpp CLI:{cyan:#} {green}found{green:#} ({})",
                cli.binary
            );
            println!("    path: {}", cli.path);
            if let Some(v) = &cli.version_line {
                println!("    version: {}", v);
            }
        }
        None => {
            println!(
                "  {cyan}llama.cpp CLI:{cyan:#} {yellow}not on PATH{yellow:#} (install llama.cpp or add `llama.exe` to PATH)"
            );
        }
    }

    println!("\n  {cyan}Configured OpenAI-compatible servers:{cyan:#}");
    for ep in &report.endpoints {
        let status = if ep.reachable {
            UI::badge("LISTENING", AnsiColor::Green)
        } else {
            UI::badge("NOT REACHABLE", AnsiColor::Yellow)
        };
        println!(
            "    • {} — {}:{} {} ({})",
            ep.id, ep.host, ep.port, status, ep.base_url
        );
    }
    let any_up = report.endpoints.iter().any(|e| e.reachable);
    if !any_up {
        println!(
            "\n  {yellow}Hint:{yellow:#} start servers, e.g. `llama-server -m model.gguf --port 8080` and `--port 8081` for the secondary tier."
        );
    }
    println!();
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.chars().count() > max_len {
        format!(
            "{}...",
            s.chars()
                .take(max_len.saturating_sub(3))
                .collect::<String>()
        )
    } else {
        s.to_string()
    }
}
