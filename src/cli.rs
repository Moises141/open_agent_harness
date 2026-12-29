use crate::offline::OfflineProvider;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "open-agent")]
#[command(author = "Open Agent Team")]
#[command(version = "0.2.0")]
#[command(
    about = "Open Agent Harness: Multi-Agent Orchestration, Policy Enforcement & Verification"
)]
pub struct Cli {
    /// Optional path to the directory containing .agents
    #[arg(short, long, global = true)]
    pub dir: Option<PathBuf>,

    /// Enforce offline mode (default: true; blocks remote network calls and enforces local execution)
    #[arg(long, global = true, default_value_t = true, action = clap::ArgAction::Set)]
    pub offline: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Agent inspection and prompt compilation
    Agents {
        #[command(subcommand)]
        cmd: AgentsCommand,
    },

    /// Task queue management
    Queue {
        #[command(subcommand)]
        cmd: QueueCommand,
    },

    /// Share files between agents through .agents/canvas/
    Canvas {
        #[command(subcommand)]
        cmd: CanvasCommand,
    },

    /// Guided conversations: study notes, summaries, grammar, stories, mockups
    Workflow {
        #[command(subcommand)]
        cmd: WorkflowCommand,
    },

    /// Triage a task using Nora's routing rules
    Triage {
        /// Task request or problem description
        request: String,
    },

    /// Manage and inspect handoffs
    Handoff {
        #[command(subcommand)]
        cmd: HandoffCommand,
    },

    /// Audit repository against protocol rules, loop guard, and security findings
    Audit,

    /// Offline mode options, inspection, cache check, and local LLMs
    Offline {
        #[command(subcommand)]
        cmd: OfflineCommand,
    },

    /// Run task execution (interactive or simulated)
    Run {
        /// Task ID (e.g. T-001)
        task_id: String,

        /// Advance only a single step instead of whole pipeline
        #[arg(short, long)]
        step: bool,

        /// Run in automated simulation mode without manual prompts
        #[arg(long)]
        simulate: bool,

        /// Have a local llama.cpp model write the work, passing drafts through the canvas
        #[arg(long, conflicts_with_all = ["simulate", "provider", "model", "endpoint"])]
        draft: bool,

        /// Select offline execution provider
        #[arg(long, value_enum, default_value_t = OfflineProvider::Simulation)]
        provider: OfflineProvider,

        /// Model name for local offline LLMs (e.g. llama3.2, mistral, qwen2.5-coder)
        #[arg(long)]
        model: Option<String>,

        /// Endpoint URL for local offline LLMs (e.g. http://127.0.0.1:11434)
        #[arg(long)]
        endpoint: Option<String>,
    },

    /// Configure and inspect online / llama.cpp model routing (`.agents/models.yaml`)
    Models {
        #[command(subcommand)]
        cmd: ModelsCommand,
    },

    /// Execute Tess independent verification suite
    Verify {
        /// Optional task name or ID being verified
        #[arg(short, long)]
        task: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum CanvasCommand {
    /// List shared items
    List,
    /// Add a file to the pool
    Put {
        /// Agent ID, or 'human'
        #[arg(long)]
        from: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Show one item (e.g. C-0001)
    Show { id: String },
}

#[derive(Subcommand, Debug)]
pub enum AgentsCommand {
    /// List all agents, their roles, and file ownership
    List,
    /// Inspect an agent's skills, workflow, and system prompt
    Show {
        /// Agent ID (amy, edith, jessica, nora, sofia, tess)
        agent_id: String,
    },
    /// Render compiled context and prompt for an agent per protocol.yaml read_order
    Prompt {
        /// Agent ID
        agent_id: String,
        /// Optional task ID to contextualize prompt
        #[arg(short, long)]
        task_id: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum QueueCommand {
    /// List all tasks in queue.yaml
    List,
    /// Enqueue a new task
    Add {
        /// Task request description
        request: String,
        /// Task size override (trivial, small, large)
        #[arg(short, long)]
        size: Option<String>,
        /// Comma-separated list of agents to assign (overrides Nora's triage)
        #[arg(short, long)]
        pipeline: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum HandoffCommand {
    /// List all handoffs
    List,
    /// View details of a specific handoff by numeric ID
    Show {
        /// Numeric ID of the handoff (e.g. 0, 1, 2)
        id: u32,
    },
}

#[derive(Subcommand, Debug)]
pub enum ModelsCommand {
    /// List configured online and offline llama.cpp endpoints
    List,
    /// Detect `llama.exe` / llama-server on PATH and probe offline server ports from models.yaml
    Scan,
    /// Probe cascade order (online when `--offline false`, then both llama.cpp servers)
    Test {
        #[arg(long, default_value = "ping")]
        prompt: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum OfflineCommand {
    /// Show offline mode readiness status, local LLMs, and cache stats
    Status,
    /// Verify that all dependencies and caches are 100% offline-ready
    VerifyCache,
    /// Test connection to a local offline LLM (Ollama or LM Studio/OpenAI-compatible)
    TestLlm {
        /// Provider type (ollama or local-ai)
        #[arg(short, long, value_enum, default_value_t = OfflineProvider::Ollama)]
        provider: OfflineProvider,
        /// Hostname (default: 127.0.0.1)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Port number (default: 11434 for Ollama, 1234 for LM Studio)
        #[arg(short, long)]
        port: Option<u16>,
        /// Model name to test
        #[arg(short, long, default_value = "llama3.2")]
        model: String,
    },
    /// List all available offline provider choices and features
    Providers,
    /// Detect local llama.cpp CLI and probe configured offline server ports
    ScanLlamacpp,
}

#[derive(Subcommand, Debug)]
pub enum WorkflowCommand {
    /// List the available workflows
    List,
    /// Start a conversation; uses your API keys only with --offline false
    Run {
        /// Workflow ID, e.g. grammar
        id: String,

        /// Text file to work from
        #[arg(short, long)]
        file: Option<std::path::PathBuf>,
    },
}
