# Open Agent Harness (`agent-harness`)

An offline-first Rust multi-agent orchestration harness featuring strict single-writer file ownership, policy enforcement, evidence-based handoffs, and modular `schema_version: 2` skill/tool registries.

## Overview

- **Package:** `agent-harness` v0.2.0 (Rust 2024 edition)
- **Binaries:** `open-agent` (short name: `oa`)
- **Minimal dependencies:** Zero `serde_yaml` dependency — uses a built-in YAML parser/serializer (`src/yaml.rs`)
- **Offline-first routing:** Defaults to `--offline true`, using only model servers on this machine (llama.cpp, Ollama or OpenAI-compatible). The command checks are best-effort, not a sandbox: allowed commands such as `cargo test` can still reach the network. With `--offline false`, `run --draft` can use an API key for Anthropic (`ANTHROPIC_API_KEY`), OpenAI (`OPENAI_API_KEY`), Gemini (`GEMINI_API_KEY`) or Grok (`XAI_API_KEY`), configured in `.agents/models.yaml`. A plain `run` is a simulation: it performs no work and leaves the task blocked.
- **CI:** GitHub Actions (`.github/workflows/ci.yml`) runs `cargo test` on pushes and PRs to `main` and `Dev_build`

## Agent Team (`.agents/agents/`)

| Agent | Role | Tags | Owns |
| :--- | :--- | :--- | :--- |
| **Nora** (`nora`) | Router & Orchestrator | `thinker`, `routing` | `queue.yaml` |
| **Clara** (`clara`) | Context Reader & Conflict Scout | `reader` | *(read-only)* |
| **Iris** (`iris`) | Planner | `thinker` | *(read-only)* |
| **Jessica** (`jessica`) | Coding Agent, Dependency-Strict Implementer | `writer`, `code` | `profile.yaml`, source code in scope |
| **Amy** (`amy`) | Database Readability & Maintainability Supervisor | `reader`, `database` | `db_conventions.yaml`, schema docs |
| **Sofia** (`sofia`) | Security & Dependency Auditor | `reader`, `security` | `security.yaml` |
| **Tess** (`tess`) | Verification & Test Supervisor | `verify` | `verification/` |
| **Edith** (`edith`) | Coding Workflow, Note Hygiene & Roadmap Supervisor | `writer`, `workflow` | `state.yaml`, roadmap/notes |

## Schema v2 Directory Layout

Agent profiles reference skills and tools by namespaced ID (`namespace/name`) so custom or community capabilities can be added without modifying core agent definitions:

```text
.agents/
  protocol.yaml                 # Shared ownership, hard stops, loop guard, evidence rules
  profile.yaml                  # Project permissions, env var metadata, dependency policy
  state.yaml                    # Verified patches, roadmap, promoted invariants
  queue.yaml                    # Active task queue and pipelines
  security.yaml                 # Findings and dependency audit log
  db_conventions.yaml           # Schema and migration conventions
  models.yaml                   # Online and two-tier offline llama.cpp endpoints
  agents/
    <id>.yaml                   # schema_version: 2 agent manifests
  skills/
    <namespace>/<name>/
      skill.yaml                # Metadata, tags, requires_tools, prompt
      instructions.md           # Optional extended prompt body
  tools/
    core/<name>.yaml            # mode (read-only | write | exec | network), handler, input_schema
  handoffs/                     # Append-only NNNN-<from>-to-<to>.yaml records
  verification/                 # Independent verification reports
  canvas/                       # Shared pool for text, images, and audio
```

At load time (`AgentWorkspace::load` in `src/store.rs`), Open Agent Harness:
- Recursively loads `tools/**/*.yaml` and `skills/**/skill.yaml` (plus optional sibling `instructions.md`)
- Rejects duplicate IDs and invalid/traversal-bearing IDs (`..`)
- Validates every agent `skills`/`tools` reference and every skill `requires_tools` reference
- Enforces least privilege: strictly read-only agents (`safety_posture.default: read-only` with `owns: []`, such as `clara` and `iris`) fail to load if assigned a non-`read-only` tool

## CLI Quick Reference

```bash
# Build and run the test suite
cargo test

# Inspect agents, queue, and compiled prompts
open-agent agents list
open-agent agents show iris
open-agent agents prompt clara --task-id T-001
open-agent queue list

# Triage a request using Nora's routing rules
open-agent triage "Design a new plugin architecture spec"
open-agent queue add "Investigate conflict between docs and code"

# Run a task (interactive, simulated, or local llama.cpp draft mode)
open-agent run T-001 --simulate
open-agent run T-001 --draft
open-agent run T-001 --step

# Share artifacts via .agents/canvas/ and inspect handoffs
open-agent canvas list
open-agent canvas put --from human --file notes.md --note "Context"
open-agent handoff list

# Offline status, model routing, audit, and verification
open-agent offline status
open-agent models scan
open-agent audit
open-agent verify --task T-001
```

## Workflows

Guided conversations that end in a file saved to the canvas. Each is a YAML file in `.agents/workflows/`.

```bash
oa workflow list
oa workflow run grammar --file essay.txt      # inside: /synonyms happy, /antonyms happy
oa --offline false workflow run storytelling  # use an API key provider
```

Type a change to revise, `/save` to keep the result or `/quit` to discard it. Your input file is never changed. With `--offline false`, your text is sent to the provider.

## Policy & Safety Guardrails

- **Ownership enforcement:** Single writer per core `.agents/` file; `handoffs/` and `canvas/` are append-only
- **Hard stops:** Blocks destructive shell commands, production database commands, and forbidden paths (`.env`, `secrets/`)
- **Loop guard:** Escalates any task to human review when `loop_count >= 2`
- **Tool access (`PolicyEngine::check_tool_access`):** Intersects declared agent tools, agent read-only posture, and `profile.yaml` (`network: none`, `shell_commands: denied`)
