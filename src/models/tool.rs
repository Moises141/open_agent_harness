use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolMode {
    ReadOnly,
    Write,
    Exec,
    Network,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub description: String,
    pub mode: ToolMode,
    pub handler: String,
    #[serde(default)]
    pub input_schema: Map<String, Value>,
}

fn default_schema_version() -> u32 {
    1
}
