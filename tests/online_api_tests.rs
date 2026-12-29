//! API key providers, against local stand-ins (no real provider is contacted).
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use agent_harness::{LlmRouter, ModelEndpoint, ModelsConfig, OfflineProvider};

/// Set by `cargo test`, so it can stand in for an API key without editing the environment.
const KEY_ENV: &str = "CARGO_PKG_NAME";

fn server(body: &'static str) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            let mut req = Vec::new();
            let mut chunk = [0u8; 4096];
            while !req.ends_with(b"}") {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&chunk[..n]);
            }
            let _ = tx.send(String::from_utf8_lossy(&req).into_owned());
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, rx)
}

async fn ask_anthropic(port: u16) -> Option<String> {
    let endpoint: ModelEndpoint = serde_json::from_value(serde_json::json!({
        "id": "anthropic", "api": "anthropic", "model": "m",
        "base_url": format!("http://127.0.0.1:{port}/v1"), "api_key_env": KEY_ENV
    }))
    .unwrap();
    let config = ModelsConfig {
        schema_version: 1,
        online: vec![endpoint],
        offline_llamacpp: vec![],
    };
    LlmRouter::new(config)
        .resolve_step(true, OfflineProvider::Online, None, None, "nora", "ping")
        .await
        .completion
}

#[tokio::test]
async fn anthropic_request_and_reply() {
    let (port, rx) = server(
        r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"hi"}],"stop_reason":"end_turn"}"#,
    );
    assert_eq!(ask_anthropic(port).await.as_deref(), Some("hi"));
    let req = rx.recv().unwrap().to_lowercase();
    for part in [
        "post /v1/messages ",
        "x-api-key: agent-harness",
        "anthropic-version: 2023-06-01",
        "\"max_tokens\"",
    ] {
        assert!(req.contains(part), "missing {part}: {req}");
    }
}

#[tokio::test]
async fn cut_off_reply_is_rejected() {
    let (port, _rx) =
        server(r#"{"content":[{"type":"text","text":"half"}],"stop_reason":"max_tokens"}"#);
    assert!(ask_anthropic(port).await.is_none());
}

/// Runs `open-agent run T-001 --draft` with only an online endpoint configured.
fn draft(name: &str, extra: &[&str]) -> (bool, usize) {
    let (port, rx) = server(r#"{"choices":[{"message":{"content":"a story"}}]}"#);
    let root: PathBuf = std::env::temp_dir().join(format!("vonline-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join(".agents");
    std::fs::create_dir_all(dir.join("agents")).unwrap();
    for (file, body) in [
        ("protocol.yaml", "version: 1\n".to_string()),
        ("profile.yaml", "schema_version: 1\n".to_string()),
        ("state.yaml", "schema_version: 1\n".to_string()),
        ("queue.yaml", "schema_version: 1\ntasks:\n  - id: T-001\n    request: Write a story\n    status: routed\n    assigned: [jessica]\n".to_string()),
        ("security.yaml", "schema_version: 1\n".to_string()),
        ("db_conventions.yaml", "schema_version: 1\n".to_string()),
        ("models.yaml", format!("online:\n  - id: mock\n    base_url: http://127.0.0.1:{port}/v1\n    model: m\n    api_key_env: {KEY_ENV}\n")),
    ] {
        std::fs::write(dir.join(file), body).unwrap();
    }
    if name == "stale" {
        std::fs::create_dir_all(dir.join("canvas")).unwrap();
        std::fs::write(dir.join("canvas/pool.yaml"),
            "schema_version: 1\nitems:\n  - id: C-0001\n    file: text/gone.md\n    from: jessica\n    note: T-001 draft\n").unwrap();
    }
    for id in ["nora", "jessica"] {
        std::fs::write(
            dir.join(format!("agents/{id}.yaml")),
            format!("agent:\n  id: {id}\n  name: {id}\n  version: 1\n  role: r\n  objective: o\n"),
        )
        .unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_open-agent"))
        .arg("--dir")
        .arg(&root)
        .args(["run", "T-001", "--draft"])
        .args(extra)
        .output()
        .unwrap();
    let mut calls = 0;
    while rx.recv_timeout(Duration::from_millis(200)).is_ok() {
        calls += 1;
    }
    (out.status.success(), calls)
}

#[test]
fn draft_uses_the_api_key_provider_only_when_offline_is_false() {
    assert_eq!(draft("online", &["--offline", "false"]), (true, 1));
    assert_eq!(draft("default", &[]), (false, 0));
}

#[test]
fn shipped_config_lists_the_four_providers() {
    let config = ModelsConfig::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/.agents"
    )));
    let ids: Vec<_> = config.online.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["anthropic", "openai", "gemini", "grok"]);
}

/// The index can name a draft that was never committed; a new task may reuse its ID.
#[test]
fn draft_ignores_a_listed_file_that_is_missing() {
    assert_eq!(draft("stale", &["--offline", "false"]), (true, 1));
}
