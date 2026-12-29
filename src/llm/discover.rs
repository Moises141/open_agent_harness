use std::path::PathBuf;
use std::time::Duration;

use crate::llm::config::ModelsConfig;
use crate::offline::probe_port;

#[derive(Debug, Clone)]
pub struct LlamaCliInfo {
    pub binary: String,
    pub path: String,
    pub version_line: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LlamacppEndpointProbe {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub base_url: String,
    pub reachable: bool,
}

#[derive(Debug, Clone)]
pub struct LlamacppScanReport {
    pub cli: Option<LlamaCliInfo>,
    pub endpoints: Vec<LlamacppEndpointProbe>,
}

/// Locate `llama` / `llama-server` on PATH and run `version` when available.
pub fn detect_llama_cli() -> Option<LlamaCliInfo> {
    for binary in ["llama.exe", "llama", "llama-server.exe", "llama-server"] {
        if let Some(path) = resolve_on_path(binary) {
            let version_line = run_llama_version(&path, binary);
            return Some(LlamaCliInfo {
                binary: binary.to_string(),
                path,
                version_line,
            });
        }
    }
    None
}

fn resolve_on_path(name: &str) -> Option<String> {
    #[cfg(windows)]
    let output = std::process::Command::new("where")
        .arg(name)
        .output()
        .ok()?;
    #[cfg(not(windows))]
    let output = std::process::Command::new("which")
        .arg(name)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.to_string())
}

fn run_llama_version(path: &str, _binary: &str) -> Option<String> {
    let output = std::process::Command::new(PathBuf::from(path))
        .arg("version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
}

pub fn parse_host_port_from_base_url(base_url: &str) -> Option<(String, u16)> {
    let url = base_url.trim_end_matches('/');
    let without_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let host_port = without_scheme.split('/').next()?;
    if let Some((host, port_str)) = host_port.split_once(':') {
        let port = port_str.parse().ok()?;
        Some((host.to_string(), port))
    } else {
        Some((host_port.to_string(), 80))
    }
}

pub async fn scan_offline_llamacpp(config: &ModelsConfig) -> LlamacppScanReport {
    let cli = detect_llama_cli();
    let mut endpoints = Vec::new();
    for ep in &config.offline_llamacpp {
        let (host, port) = parse_host_port_from_base_url(&ep.base_url)
            .unwrap_or_else(|| ("127.0.0.1".to_string(), 8080));
        let reachable = probe_port(&host, port, Duration::from_millis(400)).await;
        endpoints.push(LlamacppEndpointProbe {
            id: ep.id.clone(),
            host,
            port,
            base_url: ep.base_url.clone(),
            reachable,
        });
    }
    LlamacppScanReport { cli, endpoints }
}
