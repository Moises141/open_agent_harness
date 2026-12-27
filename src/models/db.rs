use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbConventions {
    pub schema_version: u32,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub naming: Option<Value>,
    #[serde(default)]
    pub conventions: Option<Value>,
    #[serde(default)]
    pub migrations: Option<Value>,
    #[serde(default)]
    pub data_governance: Option<Value>,
    #[serde(default)]
    pub status_codes: Vec<Value>,
    #[serde(default)]
    pub known_debt: Vec<Value>,
}
