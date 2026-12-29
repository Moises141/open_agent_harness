use std::fmt;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::yaml;

/// How to call a configured endpoint (`openai` = Chat Completions, `gemini` = Google Generative Language API).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApiKind {
    #[default]
    #[serde(alias = "openai")]
    OpenAi,
    Gemini,
    Anthropic,
}

impl fmt::Display for ApiKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiKind::OpenAi => write!(f, "openai"),
            ApiKind::Gemini => write!(f, "gemini"),
            ApiKind::Anthropic => write!(f, "anthropic"),
        }
    }
}

/// Online API or local llama.cpp OpenAI-compatible server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEndpoint {
    pub id: String,
    /// OpenAI: base URL with `/v1`. Gemini: API root, e.g. `https://generativelanguage.googleapis.com/v1beta`
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api: ApiKind,
    /// Environment variable holding the API key (online only). Omit for localhost llama.cpp.
    #[serde(default)]
    pub api_key_env: Option<String>,
}

impl ModelEndpoint {
    pub fn api_key_set(&self) -> bool {
        self.api_key_env
            .as_ref()
            .and_then(|v| std::env::var(v).ok())
            .is_some_and(|s| !s.is_empty())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelsConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub online: Vec<ModelEndpoint>,
    #[serde(default, rename = "offline_llamacpp")]
    pub offline_llamacpp: Vec<ModelEndpoint>,
}

fn default_schema_version() -> u32 {
    1
}

impl Default for ModelsConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            online: vec![],
            offline_llamacpp: vec![
                ModelEndpoint {
                    id: "llamacpp-primary".to_string(),
                    base_url: "http://127.0.0.1:8080/v1".to_string(),
                    model: "default".to_string(),
                    api: ApiKind::OpenAi,
                    api_key_env: None,
                },
                ModelEndpoint {
                    id: "llamacpp-secondary".to_string(),
                    base_url: "http://127.0.0.1:8081/v1".to_string(),
                    model: "default".to_string(),
                    api: ApiKind::OpenAi,
                    api_key_env: None,
                },
            ],
        }
    }
}

impl ModelsConfig {
    pub fn load(agents_dir: &Path) -> Self {
        let path = agents_dir.join("models.yaml");
        if !path.exists() {
            return Self::default();
        }
        match fs_read(&path) {
            Ok(content) => match yaml::parse_yaml(&content) {
                Ok(val) => serde_json::from_value(val).unwrap_or_else(|e| {
                    eprintln!(
                        "warning: could not load {} — using defaults ({})",
                        path.display(),
                        e
                    );
                    Self::default()
                }),
                Err(e) => {
                    eprintln!(
                        "warning: could not parse {} — using defaults ({})",
                        path.display(),
                        e
                    );
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn with_model_overrides(mut self, model: Option<&str>) -> Self {
        if let Some(m) = model {
            for ep in &mut self.online {
                ep.model = m.to_string();
            }
            for ep in &mut self.offline_llamacpp {
                ep.model = m.to_string();
            }
        }
        self
    }
}

fn fs_read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))
}
