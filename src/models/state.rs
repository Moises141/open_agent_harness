use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub schema_version: u32,
    #[serde(default)]
    pub last_verified: Option<String>,
    #[serde(default)]
    pub head_commit: Option<String>,
    #[serde(default)]
    pub roadmap: Vec<RoadmapItem>,
    #[serde(default)]
    pub applied_patches: Vec<AppliedPatch>,
    #[serde(default)]
    pub invariants: Vec<Invariant>,
    #[serde(default)]
    pub known_drift: Vec<KnownDrift>,
    #[serde(default)]
    pub archived_notes: Vec<ArchivedNote>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoadmapItem {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppliedPatch {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Invariant {
    #[serde(default)]
    pub invariant: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string_or_num")]
    pub source_handoff: Option<String>,
    #[serde(default)]
    pub protected_files: Vec<String>,
}

fn deserialize_opt_string_or_num<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    match val {
        serde_json::Value::String(s) => Ok(Some(s)),
        serde_json::Value::Number(n) => Ok(Some(n.to_string())),
        serde_json::Value::Null => Ok(None),
        _ => Ok(None),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KnownDrift {
    #[serde(default)]
    pub claim: Option<String>,
    #[serde(default)]
    pub reality: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArchivedNote {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub recoverable_via: Option<String>,
}
