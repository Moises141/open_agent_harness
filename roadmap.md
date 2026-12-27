# Open Agent Harness Roadmap

Current state of `Dev_build` and planned milestones for `agent-harness`.

> **Legend:** `- [x]` Completed · `- [ ]` In Progress / Planned

## Completed

- [x] **Core multi-agent harness (`v0.2.0`):** CLI (`open-agent` / `agent-harness`), queue/state/handoff store, custom zero-dependency YAML parser (`src/yaml.rs`), offline-first LLM router, and loop-guard escalation.
- [x] **Schema v2 modular registries:** Split inline agent skills and tools into `.agents/skills/<namespace>/<name>/skill.yaml` (39 skills) and `.agents/tools/core/*.yaml` (12 tools), supporting optional sibling `instructions.md` files.
- [x] **New `reader` & `thinker` agents:** Added `clara` (read-only context & conflict scout) and `iris` (read-only planner) alongside the 6 foundation agents (`amy`, `edith`, `jessica`, `nora`, `sofia`, `tess`).
- [x] **Fail-fast registry & least-privilege loading:** `src/store.rs` validates duplicate IDs, traversal segments, and missing skill/tool references, and blocks non-`read-only` tools on strictly read-only agents.
- [x] **Lazy prompt injection:** `src/context.rs` injects only the active agent's resolved skills and allowed tool contracts into `ContextBuilder::build_prompt`.
- [x] **Policy hardening:** Added `PolicyEngine::check_tool_access`, path-traversal checks, and moved `forbidden_paths`/`never_writes` checks ahead of `owner == "any"` early returns in `src/policy.rs`.
- [x] **Dynamic agent test & triage routing:** Updated `tests/harness_tests.rs` to assert the 6 foundation agents while listing additional/custom agents dynamically, and wired `clara`/`iris` into `Orchestrator::triage_request` with optional-agent filtering in `enqueue_task`.
- [x] **CI workflow:** Added `.github/workflows/ci.yml` running `cargo test` on pushes and PRs to `main` and `Dev_build`.

## In Development / Next Up

- [ ] **Reconcile `Dev_build` with `main`:** Merge `Dev_build` into `main` (handling the unrelated branch history cleanly) and standardize on `schema_version: 2` across all agent profiles.
- [ ] **Reproducible CI builds:** Commit `Cargo.lock` on `Dev_build` (ensuring `.gitignore` doesn't exclude it) and restore `cargo test --locked` in `.github/workflows/ci.yml`.
- [x] **Wire `PolicyEngine::check_file_write` into runtime writes:** Currently exercised in `tests/harness_tests.rs`; hook it into write-capable execution paths in `src/`.
- [x] **Tighten `PolicyEngine` command checks (`src/policy.rs`):**
  - [x] Treat an empty `shell_allowlist` in `allowlist` mode as deny-by-default (or require explicit configuration) instead of permitting all non-denylisted commands.
  - [x] Expand `check_offline_command` beyond narrow substrings (`curl http`, `wget http`, `pip install -i`) to catch flags/variants like `curl -sSL`, `wget -q`, `pip install`, `npm install`, and `cargo add`.
- [x] **Fix `is_local_base` host check (`src/llm/client.rs`):** Parse the URL host instead of matching `"127.0.0.1"` / `"localhost"` via substring `.contains()`.
- [x] **Clean up `.agents/` sample data:** Remove the empty `T-001` placeholder in `.agents/queue.yaml` and normalize mixed integer/quoted-string `source_handoff` values in `.agents/state.yaml`.

## Coming Soon (Mid- to Long-Term)

- [x] **Tool handler dispatch (`submit_brief`, `submit_plan`):** Backed by `src/runner/tools.rs` with policy-gated `dispatch_tool` and unit tests (CI #12).
- [ ] **Implement remaining tool handlers:** Back `builtin:scan_secrets` and other `tools/core/*.yaml` contracts with real Rust handlers in `src/runner/`.
- [ ] **Task-ID-based handoff matching:** Update Edith's invariant promotion in `src/orchestrator.rs` to match handoffs by task ID instead of exact request string equality.
- [ ] **Use LLM completions across all router paths:** Return actual completion text from `try_ollama` and `try_local_openai_compat` (currently discarded in `src/llm/router.rs`) so non-`--draft` modes can drive structured handoffs too.
- [ ] **Community skill & tool packs:**
  - [ ] Document the supported YAML subset (with line-number errors) in `src/yaml.rs`, or evaluate a maintained YAML crate once external contributions ramp up.
  - [ ] Support human-approved external/community tool handlers sandboxed behind `PolicyEngine`.
  - [ ] Add CLI commands (e.g., `open-agent skills list`, `open-agent tools list`, `open-agent validate`) to inspect installed community packs.
