use anyhow::Result;

use super::client::{ChatCompletion, chat_completion, is_local_base};
use super::config::{ModelEndpoint, ModelsConfig};
use crate::offline::{OfflineProvider, call_local_endpoint, probe_port};

#[derive(Debug, Clone)]
pub struct LlmRouterResult {
    /// Human-readable note appended to agent step output.
    pub provider_note: String,
    /// Model text when an LLM responded (not used to drive handoffs yet; reserved for interactive paths).
    #[allow(dead_code)]
    pub completion: Option<String>,
}

pub struct LlmRouter {
    config: ModelsConfig,
}

impl LlmRouter {
    pub fn new(config: ModelsConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &ModelsConfig {
        &self.config
    }

    /// Run cascade: optional online tier, then each offline llama.cpp endpoint, then legacy local providers.
    pub async fn resolve_step(
        &self,
        allow_online: bool,
        explicit: OfflineProvider,
        model_override: Option<&str>,
        endpoint_override: Option<&str>,
        agent_id: &str,
        prompt: &str,
    ) -> LlmRouterResult {
        if explicit == OfflineProvider::Simulation
            || explicit == OfflineProvider::Replay
            || explicit == OfflineProvider::Human
        {
            return LlmRouterResult {
                provider_note: String::new(),
                completion: None,
            };
        }

        let config = self.config.clone().with_model_overrides(model_override);

        if explicit == OfflineProvider::Online {
            if allow_online && let Ok(chat) = self.try_endpoints(&config.online, prompt).await {
                return note_from_chat(&chat, true);
            }
            return self.try_llamacpp_only(&config, prompt).await;
        }

        if explicit == OfflineProvider::LlamaCpp {
            return self.try_llamacpp_only(&config, prompt).await;
        }

        if explicit == OfflineProvider::Ollama {
            return self.try_ollama(model_override, agent_id, prompt).await;
        }

        if explicit == OfflineProvider::LocalAi {
            return self
                .try_local_openai_compat(endpoint_override, model_override, agent_id, prompt)
                .await;
        }

        // Cascade: default smart path when `explicit == OfflineProvider::Cascade`
        if allow_online
            && !config.online.is_empty()
            && let Ok(chat) = self.try_endpoints(&config.online, prompt).await
        {
            return note_from_chat(&chat, true);
        }

        if !config.offline_llamacpp.is_empty()
            && let Ok(chat) = self
                .try_offline_endpoints(&config.offline_llamacpp, prompt)
                .await
        {
            return note_from_chat(&chat, false);
        }

        // Legacy fallbacks: Ollama then LM Studio port 1234
        let ollama = self.try_ollama(model_override, agent_id, prompt).await;
        if ollama.provider_note.contains("processed via") {
            return ollama;
        }

        self.try_local_openai_compat(endpoint_override, model_override, agent_id, prompt)
            .await
    }

    /// Reply and backend label from the llama.cpp servers; an error if none answers.
    pub(crate) async fn draft(&self, prompt: &str, allow_online: bool) -> Result<(String, String)> {
        let chat = if allow_online {
            match self.try_endpoints(&self.config.online, prompt).await {
                Ok(chat) => chat,
                Err(online) => self
                    .try_offline_endpoints(&self.config.offline_llamacpp, prompt)
                    .await
                    .map_err(|local| anyhow::anyhow!("online: {}; local: {}", online, local))?,
            }
        } else {
            self.try_offline_endpoints(&self.config.offline_llamacpp, prompt)
                .await?
        };
        Ok((chat.content, chat.backend_label))
    }

    async fn try_llamacpp_only(&self, config: &ModelsConfig, prompt: &str) -> LlmRouterResult {
        match self
            .try_offline_endpoints(&config.offline_llamacpp, prompt)
            .await
        {
            Ok(chat) => note_from_chat(&chat, false),
            Err(e) => LlmRouterResult {
                provider_note: format!(
                    " (offline llama.cpp endpoints failed: {}; using rule-based simulation)",
                    e
                ),
                completion: None,
            },
        }
    }

    /// Like `try_endpoints`, but refuses any URL that is not on this machine.
    async fn try_offline_endpoints(
        &self,
        endpoints: &[ModelEndpoint],
        prompt: &str,
    ) -> Result<ChatCompletion> {
        let (local, remote): (Vec<_>, Vec<_>) = endpoints
            .iter()
            .cloned()
            .partition(|ep| is_local_base(&ep.base_url));
        for ep in &remote {
            eprintln!(
                "warning: skipping offline endpoint '{}': {} is not a loopback address",
                ep.id, ep.base_url
            );
        }
        self.try_endpoints(&local, prompt).await
    }

    async fn try_endpoints(
        &self,
        endpoints: &[ModelEndpoint],
        prompt: &str,
    ) -> Result<ChatCompletion> {
        let mut errors = Vec::new();
        for ep in endpoints {
            match chat_completion(ep, prompt).await {
                Ok(c) => return Ok(c),
                Err(e) => errors.push(format!("{}: {}", ep.id, e)),
            }
        }
        Err(anyhow::anyhow!("{}", errors.join("; ")))
    }

    async fn try_ollama(
        &self,
        model: Option<&str>,
        agent_id: &str,
        request_summary: &str,
    ) -> LlmRouterResult {
        let host = "127.0.0.1";
        let port = 11434;
        if probe_port(host, port, std::time::Duration::from_millis(300)).await {
            let m = model.unwrap_or("llama3.2");
            let body = serde_json::json!({
                "model": m,
                "prompt": format!("Agent: {}\nTask: {}", agent_id, request_summary),
                "stream": false
            })
            .to_string();
            if call_local_endpoint(host, port, "/api/generate", &body)
                .await
                .is_ok()
            {
                return LlmRouterResult {
                    provider_note: format!(" (processed via local Ollama model '{}')", m),
                    completion: None,
                };
            }
        }
        LlmRouterResult {
            provider_note: " (Ollama offline at 127.0.0.1:11434)".to_string(),
            completion: None,
        }
    }

    async fn try_local_openai_compat(
        &self,
        endpoint: Option<&str>,
        model: Option<&str>,
        agent_id: &str,
        request_summary: &str,
    ) -> LlmRouterResult {
        let (host, port, path_prefix) = parse_endpoint(endpoint);
        if !is_local_base(&format!("http://{}:{}", host, port)) {
            return LlmRouterResult {
                provider_note: format!(
                    " (refused local-ai endpoint {}:{}: not a loopback address)",
                    host, port
                ),
                completion: None,
            };
        }
        if probe_port(&host, port, std::time::Duration::from_millis(300)).await {
            let m = model.unwrap_or("local-model");
            let body = serde_json::json!({
                "model": m,
                "messages": [{"role": "user", "content": format!("Agent: {}\nTask: {}", agent_id, request_summary)}]
            })
            .to_string();
            let path = format!("{}/chat/completions", path_prefix.trim_end_matches('/'));
            if call_local_endpoint(&host, port, &path, &body).await.is_ok() {
                return LlmRouterResult {
                    provider_note: format!(
                        " (processed via local OpenAI-compatible server at {}:{})",
                        host, port
                    ),
                    completion: None,
                };
            }
        }
        LlmRouterResult {
            provider_note: format!(
                " (local LLM offline at {}:{}; rule-based simulation continues)",
                host, port
            ),
            completion: None,
        }
    }
}

fn note_from_chat(chat: &ChatCompletion, online: bool) -> LlmRouterResult {
    let tier = if online {
        "online"
    } else {
        "offline llama.cpp"
    };
    LlmRouterResult {
        provider_note: format!(" ({} via {})", tier, chat.backend_label),
        completion: Some(chat.content.clone()),
    }
}

fn parse_endpoint(endpoint: Option<&str>) -> (String, u16, String) {
    if let Some(url) = endpoint
        && let Some(rest) = url.strip_prefix("http://")
    {
        if let Some((host_port, path)) = rest.split_once('/') {
            if let Some((host, port_str)) = host_port.split_once(':')
                && let Ok(port) = port_str.parse::<u16>()
            {
                return (host.to_string(), port, format!("/{}", path));
            }
            return (host_port.to_string(), 80, format!("/{}", path));
        } else if let Some((host, port_str)) = rest.split_once(':')
            && let Ok(port) = port_str.parse::<u16>()
        {
            return (host.to_string(), port, "/v1".to_string());
        }
    }
    ("127.0.0.1".to_string(), 1234, "/v1".to_string())
}
