use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMetadata {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub role: String,
    pub objective: String,
    #[serde(default)]
    pub style: Option<String>,
}

/// Supports both schema v2 skill ID references (`[core/planning]`)
/// and legacy v1 inline skill maps for backwards compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentSkills {
    Refs(Vec<String>),
    Inline(Value),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDefinition {
    #[serde(default = "default_agent_schema")]
    pub schema_version: u32,
    pub agent: AgentMetadata,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub owns: Vec<String>,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub never_writes: Vec<String>,
    #[serde(default)]
    pub boundary: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub safety_posture: Option<Value>,
    #[serde(default)]
    pub safety: Option<Value>,
    #[serde(default)]
    pub skills: Option<AgentSkills>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub workflow: Option<Value>,
    #[serde(default)]
    pub draft_prompt: Option<String>,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub output_format: Option<Value>,
    #[serde(default)]
    pub report_format: Option<Value>,
    #[serde(default)]
    pub intake_categories: Vec<String>,
}

fn default_agent_schema() -> u32 {
    1
}

impl AgentDefinition {
    pub fn id(&self) -> &str {
        &self.agent.id
    }

    pub fn name(&self) -> &str {
        &self.agent.name
    }

    pub fn role(&self) -> &str {
        &self.agent.role
    }

    pub fn objective(&self) -> &str {
        &self.agent.objective
    }

    /// Returns schema v2 skill ID references (empty slice for legacy inline skills).
    pub fn skill_refs(&self) -> &[String] {
        match &self.skills {
            Some(AgentSkills::Refs(refs)) => refs.as_slice(),
            _ => &[],
        }
    }

    /// True when the agent declares `safety_posture.default: read-only` and owns no files.
    pub fn is_strictly_read_only(&self) -> bool {
        let default_mode = self
            .safety_posture
            .as_ref()
            .and_then(|v| v.get("default"))
            .and_then(|v| v.as_str());
        default_mode == Some("read-only") && self.owns.is_empty()
    }

    #[allow(dead_code)]
    pub fn can_write(&self, path: &str) -> bool {
        for forbidden in &self.never_writes {
            if path == forbidden || path.starts_with(forbidden) {
                return false;
            }
        }
        for owned in &self.owns {
            if path == owned
                || path.starts_with(owned)
                || (owned.ends_with('/') && path.starts_with(owned))
            {
                return true;
            }
        }
        false
    }
}
