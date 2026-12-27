use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Protocol {
    pub version: u32,
    #[serde(default)]
    pub ownership: HashMap<String, String>,
    #[serde(default)]
    pub read_order: Vec<String>,
    #[serde(default)]
    pub task_sizes: HashMap<String, String>,
    #[serde(default)]
    pub question_protocol: Vec<String>,
    #[serde(default)]
    pub hard_stops: Vec<String>,
    #[serde(default)]
    pub severity: HashMap<String, String>,
    #[serde(default)]
    pub evidence_standard: EvidenceStandard,
    #[serde(default)]
    pub conflict_rule: Option<String>,
    #[serde(default)]
    pub handoff: Option<HandoffProtocol>,
    #[serde(default)]
    pub loop_guard: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EvidenceStandard {
    #[serde(default)]
    pub accepted: Vec<String>,
    #[serde(default)]
    pub not_accepted: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HandoffProtocol {
    #[serde(default)]
    pub required_fields: Vec<String>,
    #[serde(default)]
    pub rules: Vec<String>,
}
