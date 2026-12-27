//! Offline llama.cpp routing tests using a localhost mock OpenAI-compatible server
//! (no real llama.cpp binary or network required).

use std::time::Duration;

use agent_harness::{
    parse_host_port_from_base_url, ApiKind, LlmRouter, ModelEndpoint, ModelsConfig, OfflineProvider,
};
use agent_harness::store::AgentWorkspace;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::net::TcpStream;

fn openai_body(content: &str) -> String {
    serde_json::json!({
        "choices": [{"message": {"content": content}}]
    })
    .to_string()
}

async fn drain_request_headers(socket: &mut TcpStream) {
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 1024];
    loop {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 64 * 1024 {
            break;
        }
    }
}

/// Binds `127.0.0.1:0` and serves OpenAI-style JSON for each connection (llama.cpp-compatible).
async fn spawn_mock_llamacpp_server(response_json: String) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock llama.cpp");
    let port = listener.local_addr().expect("local addr").port();

    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let body = response_json.clone();
            tokio::spawn(async move {
                drain_request_headers(&mut socket).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });

    tokio::time::sleep(Duration::from_millis(30)).await;
    port
}

fn llamacpp_endpoint(id: &str, port: u16, model: &str) -> ModelEndpoint {
    ModelEndpoint {
        id: id.to_string(),
        base_url: format!("http://127.0.0.1:{port}/v1"),
        model: model.to_string(),
        api: ApiKind::OpenAi,
        api_key_env: None,
    }
}

#[test]
fn parse_llamacpp_base_url_extracts_port() {
    let (host, port) =
        parse_host_port_from_base_url("http://127.0.0.1:8080/v1").expect("parse");
    assert_eq!(host, "127.0.0.1");
    assert_eq!(port, 8080);
}

#[tokio::test]
async fn llamacpp_provider_uses_offline_mock_server() {
    let port = spawn_mock_llamacpp_server(openai_body("offline-llama-ok")).await;
    let config = ModelsConfig {
        schema_version: 1,
        online: vec![],
        offline_llamacpp: vec![llamacpp_endpoint("mock-primary", port, "gguf-primary")],
    };

    let router = LlmRouter::new(config);
    let result = router
        .resolve_step(
            false,
            OfflineProvider::LlamaCpp,
            None,
            None,
            "jessica",
            "implement feature",
        )
        .await;

    assert!(
        result.provider_note.contains("offline llama.cpp"),
        "note was: {}",
        result.provider_note
    );
    assert!(
        result.provider_note.contains("mock-primary"),
        "note was: {}",
        result.provider_note
    );
    assert_eq!(
        result.completion.as_deref(),
        Some("offline-llama-ok")
    );
}

#[tokio::test]
async fn llamacpp_offline_falls_back_from_primary_to_secondary() {
    let secondary_port =
        spawn_mock_llamacpp_server(openai_body("secondary-tier-ok")).await;

    let config = ModelsConfig {
        schema_version: 1,
        online: vec![],
        offline_llamacpp: vec![
            llamacpp_endpoint("llamacpp-primary", 59999, "missing"),
            llamacpp_endpoint("llamacpp-secondary", secondary_port, "gguf-secondary"),
        ],
    };

    let router = LlmRouter::new(config);
    let result = router
        .resolve_step(
            false,
            OfflineProvider::LlamaCpp,
            None,
            None,
            "tess",
            "verify",
        )
        .await;

    assert!(
        result.provider_note.contains("llamacpp-secondary"),
        "expected secondary endpoint in note: {}",
        result.provider_note
    );
    assert_eq!(
        result.completion.as_deref(),
        Some("secondary-tier-ok")
    );
}

#[tokio::test]
async fn cascade_offline_skips_online_and_uses_llamacpp() {
    let port = spawn_mock_llamacpp_server(openai_body("cascade-offline")).await;
    let config = ModelsConfig {
        schema_version: 1,
        online: vec![ModelEndpoint {
            id: "would-call-cloud".to_string(),
            base_url: "https://api.example.invalid/v1".to_string(),
            model: "never-used".to_string(),
            api: ApiKind::OpenAi,
            api_key_env: Some("MISSING_TEST_API_KEY".to_string()),
        }],
        offline_llamacpp: vec![llamacpp_endpoint("llamacpp-primary", port, "local")],
    };

    let router = LlmRouter::new(config);
    let result = router
        .resolve_step(
            false,
            OfflineProvider::Cascade,
            None,
            None,
            "nora",
            "route task",
        )
        .await;

    assert!(
        result.provider_note.contains("offline llama.cpp"),
        "note: {}",
        result.provider_note
    );
    assert_eq!(
        result.completion.as_deref(),
        Some("cascade-offline")
    );
}

#[tokio::test]
async fn llamacpp_offline_all_endpoints_down_reports_simulation_fallback() {
    let config = ModelsConfig {
        schema_version: 1,
        online: vec![],
        offline_llamacpp: vec![
            llamacpp_endpoint("llamacpp-primary", 59998, "a"),
            llamacpp_endpoint("llamacpp-secondary", 59997, "b"),
        ],
    };

    let router = LlmRouter::new(config);
    let result = router
        .resolve_step(
            false,
            OfflineProvider::LlamaCpp,
            None,
            None,
            "jessica",
            "task",
        )
        .await;

    assert!(
        result.provider_note.contains("offline llama.cpp endpoints failed"),
        "note: {}",
        result.provider_note
    );
    assert!(
        result.provider_note.contains("rule-based simulation"),
        "note: {}",
        result.provider_note
    );
    assert!(result.completion.is_none());
}

#[test]
fn workspace_models_yaml_declares_two_offline_llamacpp_tiers() {
    let ws = AgentWorkspace::load(None).expect("workspace loads");
    let cfg = ModelsConfig::load(&ws.agents_dir);

    assert_eq!(cfg.offline_llamacpp.len(), 2);
    assert_eq!(cfg.offline_llamacpp[0].id, "llamacpp-primary");
    assert_eq!(cfg.offline_llamacpp[1].id, "llamacpp-secondary");
    assert!(cfg.offline_llamacpp[0].base_url.contains("8080"));
    assert!(cfg.offline_llamacpp[1].base_url.contains("8081"));
    assert!(cfg.offline_llamacpp[0].api_key_env.is_none());
}