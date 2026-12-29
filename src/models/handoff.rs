use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handoff {
    #[serde(deserialize_with = "deserialize_id")]
    pub id: u32,
    pub from: String,
    #[serde(deserialize_with = "deserialize_to")]
    pub to: Vec<String>,
    pub task: String,
    #[serde(default)]
    pub what_changed: Vec<ChangedItem>,
    #[serde(default)]
    pub what_is_now_true: Vec<TruthClaim>,
    #[serde(default)]
    pub what_remains: Vec<String>,
    #[serde(default)]
    pub open_questions: Vec<OpenQuestion>,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub invariants_to_protect: Vec<InvariantToProtect>,
}

fn deserialize_id<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Number(n) => n
            .as_u64()
            .map(|v| v as u32)
            .ok_or_else(|| serde::de::Error::custom("invalid id number")),
        Value::String(s) => s.trim().parse::<u32>().map_err(serde::de::Error::custom),
        _ => Err(serde::de::Error::custom("expected integer or string id")),
    }
}

fn deserialize_to<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Array(arr) => {
            let mut res = Vec::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    res.push(s.to_string());
                }
            }
            Ok(res)
        }
        Value::String(s) => Ok(vec![s]),
        _ => Ok(Vec::new()),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChangedItem {
    pub file: String,
    pub summary: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TruthClaim {
    pub claim: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OpenQuestion {
    pub question: String,
    #[serde(default)]
    pub blocking: bool,
    #[serde(default)]
    pub default_if_unanswered: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InvariantToProtect {
    pub invariant: String,
    pub why: String,
}
