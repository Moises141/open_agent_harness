use agent_harness::models::*;
use agent_harness::orchestrator::Orchestrator;
use agent_harness::policy::PolicyEngine;
use agent_harness::store::AgentWorkspace;
use agent_harness::yaml;

#[test]
fn test_yaml_parser_parses_complex_structures() {
    let raw = r#"
version: 1
protocol:
  ownership:
    profile.yaml: jessica
    db_conventions.yaml: amy
  evidence_standard:
    accepted: [commit hash, passing test]
    not_accepted: [claim without evidence]
agent:
  id: amy
  name: "Amy"
  skills:
    - "Schema clarity"
    - "Migration safety"
"#;
    let val = yaml::parse_yaml(raw).expect("YAML should parse");
    assert_eq!(val["version"], 1);
    assert_eq!(val["agent"]["name"], "Amy");
    assert_eq!(val["protocol"]["ownership"]["profile.yaml"], "jessica");
    assert_eq!(
        val["protocol"]["evidence_standard"]["accepted"][0],
        "commit hash"
    );
}

#[test]
fn test_workspace_loads_foundation_and_extra_agents() {
    let ws = AgentWorkspace::load(None).expect("Workspace should load");
    let foundation = ["amy", "edith", "jessica", "nora", "sofia", "tess"];

    for id in foundation {
        assert!(
            ws.agents.contains_key(id),
            "Missing foundation agent '{}'",
            id
        );
    }

    let mut extras: Vec<&str> = ws
        .agents
        .keys()
        .map(String::as_str)
        .filter(|id| !foundation.contains(id))
        .collect();
    extras.sort();

    assert!(ws.agents.len() >= foundation.len());
    println!(
        "Loaded {} foundation agents + {} additional agents: {:?}",
        foundation.len(),
        extras.len(),
        extras
    );
}

#[test]
fn test_ownership_enforcement() {
    let ws = AgentWorkspace::load(None).expect("Workspace should load");

    // Jessica owns profile.yaml
    assert!(PolicyEngine::check_file_write(&ws, "jessica", "profile.yaml").is_ok());
    // Amy cannot write profile.yaml
    assert!(PolicyEngine::check_file_write(&ws, "amy", "profile.yaml").is_err());

    // Amy owns db_conventions.yaml
    assert!(PolicyEngine::check_file_write(&ws, "amy", "db_conventions.yaml").is_ok());
    // Edith cannot write db_conventions.yaml
    assert!(PolicyEngine::check_file_write(&ws, "edith", "db_conventions.yaml").is_err());

    // Edith owns state.yaml
    assert!(PolicyEngine::check_file_write(&ws, "edith", "state.yaml").is_ok());
    // Jessica cannot write state.yaml
    assert!(PolicyEngine::check_file_write(&ws, "jessica", "state.yaml").is_err());

    // Sofia owns security.yaml
    assert!(PolicyEngine::check_file_write(&ws, "sofia", "security.yaml").is_ok());
    // Tess cannot write security.yaml
    assert!(PolicyEngine::check_file_write(&ws, "tess", "security.yaml").is_err());
}

#[test]
fn test_hard_stop_destructive_commands() {
    let ws = AgentWorkspace::load(None).expect("Workspace should load");

    assert!(PolicyEngine::check_command_safety(&ws, "cargo test").is_ok());
    assert!(PolicyEngine::check_command_safety(&ws, "DROP TABLE users;").is_err());
    assert!(PolicyEngine::check_command_safety(&ws, "git push --force origin main").is_err());
    assert!(PolicyEngine::check_command_safety(&ws, "psql -h production-cluster").is_err());
}

#[test]
fn test_loop_guard_halts_at_threshold() {
    let normal_task = Task {
        id: "T-100".to_string(),
        request: Some("Normal task".to_string()),
        size: Some(TaskSize::Small),
        status: Some(TaskStatus::InProgress),
        assigned: vec!["jessica".to_string()],
        blocked_on: None,
        loop_count: 1,
        current_agent_index: 0,
    };
    assert!(PolicyEngine::check_loop_guard(&normal_task).is_ok());

    let looping_task = Task {
        id: "T-101".to_string(),
        request: Some("Looping task".to_string()),
        size: Some(TaskSize::Small),
        status: Some(TaskStatus::InProgress),
        assigned: vec!["jessica".to_string()],
        blocked_on: None,
        loop_count: 2,
        current_agent_index: 0,
    };
    assert!(PolicyEngine::check_loop_guard(&looping_task).is_err());
}

#[test]
fn test_evidence_standard_in_handoff() {
    let ws = AgentWorkspace::load(None).expect("Workspace should load");

    let valid_handoff = Handoff {
        id: 99,
        from: "jessica".to_string(),
        to: vec!["tess".to_string()],
        task: "Fix auth".to_string(),
        what_changed: vec![],
        what_is_now_true: vec![TruthClaim {
            claim: "Tests pass".to_string(),
            evidence: "cargo test: 12 passed".to_string(),
        }],
        what_remains: vec![],
        open_questions: vec![],
        evidence: vec!["commit 123".to_string()],
        invariants_to_protect: vec![InvariantToProtect {
            invariant: "No plain passwords".to_string(),
            why: "Security requirement".to_string(),
        }],
    };
    assert!(PolicyEngine::validate_handoff(&ws, &valid_handoff).is_ok());

    let invalid_handoff = Handoff {
        id: 100,
        from: "jessica".to_string(),
        to: vec!["tess".to_string()],
        task: "Fix auth".to_string(),
        what_changed: vec![],
        what_is_now_true: vec![TruthClaim {
            claim: "Tests pass".to_string(),
            evidence: "".to_string(), // Missing evidence!
        }],
        what_remains: vec![],
        open_questions: vec![],
        evidence: vec![],
        invariants_to_protect: vec![],
    };
    assert!(PolicyEngine::validate_handoff(&ws, &invalid_handoff).is_err());
}

#[test]
fn test_offline_command_policy() {
    // Local safe commands pass offline checks
    assert!(PolicyEngine::check_offline_command("cargo test --offline").is_ok());
    assert!(PolicyEngine::check_offline_command("cargo build --offline").is_ok());

    // Outbound remote commands are blocked in offline mode
    assert!(PolicyEngine::check_offline_command("git push origin main").is_err());
    assert!(PolicyEngine::check_offline_command("git pull").is_err());
    assert!(PolicyEngine::check_offline_command("curl http://example.com/api").is_err());
    assert!(PolicyEngine::check_offline_command("wget https://remote-server.com").is_err());
    assert!(PolicyEngine::check_offline_command("npm publish").is_err());
}

#[test]
fn test_offline_providers_and_options() {
    use agent_harness::offline::OfflineProvider;
    assert_eq!(OfflineProvider::Simulation.to_string(), "simulation");
    assert_eq!(OfflineProvider::Ollama.to_string(), "ollama");
    assert_eq!(OfflineProvider::LocalAi.to_string(), "local_ai");
    assert_eq!(OfflineProvider::Human.to_string(), "human");
    assert_eq!(OfflineProvider::Replay.to_string(), "replay");
    assert_eq!(OfflineProvider::Cascade.to_string(), "cascade");
    assert_eq!(OfflineProvider::LlamaCpp.to_string(), "llama-cpp");
}

#[test]
fn test_models_config_defaults_two_llamacpp_tiers() {
    use agent_harness::ModelsConfig;
    let cfg = ModelsConfig::default();
    assert_eq!(cfg.offline_llamacpp.len(), 2);
    assert_eq!(cfg.offline_llamacpp[0].id, "llamacpp-primary");
    assert_eq!(cfg.offline_llamacpp[1].id, "llamacpp-secondary");
}

#[test]
fn test_workspace_models_yaml_loads_online_tiers() {
    use agent_harness::ModelsConfig;
    use std::fs;
    let ws = AgentWorkspace::load(None).expect("workspace loads");
    let path = ws.agents_dir.join("models.yaml");
    let content = fs::read_to_string(&path).expect("read models.yaml");
    let val = yaml::parse_yaml(&content).expect("yaml should parse");
    let cfg: ModelsConfig = serde_json::from_value(val.clone())
        .unwrap_or_else(|e| panic!("deserialize models.yaml: {} — value: {}", e, val));
    assert!(cfg.online.iter().any(|e| e.id == "gemini"));
}

#[test]
fn test_nora_triage_routing_rules() {
    // When profile is confirmed
    let sec_triage = Orchestrator::triage_request("Fix leaked secret AWS_KEY in repo", true);
    assert_eq!(sec_triage.pipeline[0], "sofia");

    let db_triage = Orchestrator::triage_request("Create database migration for payments", true);
    assert_eq!(db_triage.pipeline[0], "amy");
    assert_eq!(db_triage.pipeline[1], "jessica");

    let dep_triage = Orchestrator::triage_request("Upgrade dependency tokio to 1.40", true);
    assert_eq!(dep_triage.pipeline[0], "jessica");
    assert_eq!(dep_triage.pipeline[1], "sofia");

    let notes_triage =
        Orchestrator::triage_request("Clean up stale notes and update roadmap", true);
    assert_eq!(dep_triage.size, TaskSize::Large);
    assert_eq!(notes_triage.pipeline, vec!["edith".to_string()]);
}
