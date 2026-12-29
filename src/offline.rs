use anyhow::{Result, anyhow};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum OfflineProvider {
    /// Deterministic rule-based simulation engine (no local server needed)
    Simulation,
    /// Local Ollama instance (default: http://127.0.0.1:11434)
    Ollama,
    /// Local OpenAI-compatible server (LM Studio, LocalAI, vLLM, llama.cpp: http://127.0.0.1:1234/v1)
    LocalAi,
    /// Interactive human-in-the-loop offline session
    Human,
    /// Replay prior verified steps and handoffs
    Replay,
    /// Online APIs from `.agents/models.yaml`, then two llama.cpp endpoints, then local Ollama/LM Studio
    Cascade,
    /// Online models only (see `.agents/models.yaml`)
    Online,
    /// Offline llama.cpp servers only (primary then secondary from config)
    LlamaCpp,
}

impl fmt::Display for OfflineProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OfflineProvider::Simulation => write!(f, "simulation"),
            OfflineProvider::Ollama => write!(f, "ollama"),
            OfflineProvider::LocalAi => write!(f, "local_ai"),
            OfflineProvider::Human => write!(f, "human"),
            OfflineProvider::Replay => write!(f, "replay"),
            OfflineProvider::Cascade => write!(f, "cascade"),
            OfflineProvider::Online => write!(f, "online"),
            OfflineProvider::LlamaCpp => write!(f, "llama-cpp"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineOptions {
    pub enabled: bool,
    pub provider: OfflineProvider,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    pub strict_cache: bool,
}

impl Default for OfflineOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: OfflineProvider::Simulation,
            endpoint: None,
            model: None,
            strict_cache: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OfflineStatus {
    pub is_offline_enforced: bool,
    pub profile_network_is_none: bool,
    pub local_cache_present: bool,
    pub cached_crates_count: usize,
    pub ollama_available: bool,
    pub lmstudio_available: bool,
    pub active_provider: OfflineProvider,
}

impl OfflineStatus {
    pub async fn check(root_dir: &Path, active_provider: OfflineProvider) -> Self {
        let cargo_cache_dir = root_dir.join(".cargo_home").join("registry").join("cache");
        let (local_cache_present, cached_crates_count) = if cargo_cache_dir.exists() {
            let count = std::fs::read_dir(&cargo_cache_dir)
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok())
                        .filter_map(|e| std::fs::read_dir(e.path()).ok())
                        .map(|sub| sub.count())
                        .sum::<usize>()
                })
                .unwrap_or(0);
            (count > 0, count)
        } else {
            (false, 0)
        };

        // Probe local Ollama (port 11434)
        let ollama_available = probe_port("127.0.0.1", 11434, Duration::from_millis(200)).await;

        // Probe local LM Studio / LocalAI (port 1234)
        let lmstudio_available = probe_port("127.0.0.1", 1234, Duration::from_millis(200)).await;

        Self {
            is_offline_enforced: true,
            profile_network_is_none: true,
            local_cache_present,
            cached_crates_count,
            ollama_available,
            lmstudio_available,
            active_provider,
        }
    }
}

pub async fn probe_port(host: &str, port: u16, dur: Duration) -> bool {
    let addr_str = format!("{}:{}", host, port);
    if let Ok(addr) = addr_str.parse::<SocketAddr>() {
        matches!(timeout(dur, TcpStream::connect(addr)).await, Ok(Ok(_)))
    } else {
        false
    }
}

/// Simple, zero-dependency async HTTP request for local offline LLMs
pub async fn call_local_endpoint(host: &str, port: u16, path: &str, body: &str) -> Result<String> {
    let addr_str = format!("{}:{}", host, port);
    let addr: SocketAddr = addr_str
        .parse()
        .map_err(|e| anyhow!("Invalid local address '{}': {}", addr_str, e))?;

    let mut stream = timeout(Duration::from_secs(5), TcpStream::connect(addr))
        .await
        .map_err(|_| anyhow!("Connection to local model at {} timed out", addr_str))??;

    let request = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        host,
        port,
        body.len(),
        body
    );

    stream.write_all(request.as_bytes()).await?;

    let mut response_buf = Vec::new();
    stream.read_to_end(&mut response_buf).await?;
    let response_str = String::from_utf8_lossy(&response_buf);

    if let Some(idx) = response_str.find("\r\n\r\n") {
        Ok(response_str[idx + 4..].to_string())
    } else {
        Ok(response_str.to_string())
    }
}
