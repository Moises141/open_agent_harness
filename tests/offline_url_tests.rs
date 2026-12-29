//! Offline model endpoints must stay on this machine.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

use agent_harness::{LlmRouter, ModelEndpoint, ModelsConfig, OfflineProvider, yaml};

/// Answers one request with `response` and reports that it was contacted.
fn server(response: String) -> (u16, mpsc::Receiver<()>) {
    let listener = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let _ = s.read(&mut [0u8; 4096]);
            let _ = tx.send(());
            let _ = s.write_all(response.as_bytes());
        }
    });
    (port, rx)
}

fn ok_reply() -> String {
    let body = r#"{"choices":[{"message":{"content":"hi"}}]}"#;
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

async fn ask(base_url: String) -> Option<String> {
    let config = ModelsConfig {
        schema_version: 1,
        online: vec![],
        offline_llamacpp: vec![ModelEndpoint {
            id: "t".into(),
            base_url,
            model: "m".into(),
            api: Default::default(),
            api_key_env: None,
        }],
    };
    LlmRouter::new(config)
        .resolve_step(false, OfflineProvider::LlamaCpp, None, None, "nora", "ping")
        .await
        .completion
}

#[tokio::test]
async fn loopback_endpoint_still_works() {
    for host in ["127.0.0.1", "localhost"] {
        let (port, _rx) = server(ok_reply());
        assert_eq!(
            ask(format!("http://{host}:{port}/v1")).await.as_deref(),
            Some("hi"),
            "{host}"
        );
    }
}

#[tokio::test]
async fn non_loopback_hosts_are_never_contacted() {
    // 0.0.0.0 reaches the test server but is not a loopback address
    let (port, rx) = server(ok_reply());
    assert!(ask(format!("http://0.0.0.0:{port}/v1")).await.is_none());
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "prompt was sent"
    );
    // Look-alike names that only contain a local address
    for url in [
        "http://localhost.example.com/v1",
        "http://127.0.0.1@example.com/v1",
        "http://example.com/127.0.0.1",
    ] {
        assert!(ask(url.into()).await.is_none(), "{url}");
    }
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let (target, rx) = server(ok_reply());
    let (port, _first) = server(format!(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://0.0.0.0:{target}/v1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    ));
    assert!(ask(format!("http://127.0.0.1:{port}/v1")).await.is_none());
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "redirect was followed"
    );
}

#[tokio::test]
async fn local_ai_endpoint_flag_must_be_loopback() {
    let (port, rx) = server(ok_reply());
    let url = format!("http://0.0.0.0:{port}/v1");
    LlmRouter::new(ModelsConfig::default())
        .resolve_step(
            false,
            OfflineProvider::LocalAi,
            None,
            Some(&url),
            "nora",
            "ping",
        )
        .await;
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "prompt was sent"
    );
}

#[test]
fn protocol_lists_every_rejected_evidence_type() {
    let v = yaml::parse_yaml(include_str!("../.agents/protocol.yaml")).unwrap();
    assert_eq!(
        v["evidence_standard"]["not_accepted"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}
